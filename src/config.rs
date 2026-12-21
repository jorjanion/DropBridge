use crate::i18n::Language;
use directories::ProjectDirs;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub type SharedConfig = Arc<RwLock<AppConfig>>;

pub fn read_config(lock: &SharedConfig) -> RwLockReadGuard<'_, AppConfig> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

pub fn write_config(lock: &SharedConfig) -> RwLockWriteGuard<'_, AppConfig> {
    lock.write().unwrap_or_else(|e| e.into_inner())
}

const QUALIFIER: &str = "com";
const ORGANIZATION: &str = "jorjanion";
const APPLICATION: &str = "DropBridge";
pub const DEFAULT_PORT: u16 = 53317;
pub const MAX_DEVICE_TOKENS: usize = 50;

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceToken {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token_hash: String,
    pub created_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub device_name: String,
    pub port: u16,
    pub token: String,
    #[serde(default)]
    pub device_tokens: Vec<DeviceToken>,
    pub download_dir: PathBuf,
    pub auto_update: bool,
    pub autostart: bool,
    #[serde(default)]
    pub shortcut_url: Option<String>,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub play_sound: bool,
    #[serde(default = "default_false")]
    pub open_folder_on_receive: bool,
    #[serde(default = "default_true")]
    pub clipboard_sync: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub custom_host: Option<String>,
    #[serde(default)]
    pub bind_addresses: Vec<String>,
    #[serde(skip)]
    pub runtime_bind_override: Option<Vec<String>>,
    #[serde(skip)]
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkEndpoint {
    pub name: String,
    pub ip: String,
    pub is_tailscale: bool,
    pub is_lan: bool,
}

impl AppConfig {
    /// Generates a cryptographically secure 256-bit random hex token
    pub fn generate_token() -> String {
        let mut bytes = [0u8; 32];
        let mut rng = rand::rng();
        rng.fill_bytes(&mut bytes);
        hex::encode(bytes)
    }

    /// Computes a lowercase hex-encoded SHA-256 digest of a raw token
    pub fn hash_token(raw_token: &str) -> String {
        let digest = Sha256::digest(raw_token.as_bytes());
        hex::encode(digest)
    }

    /// Determines the default download directory: ~/Downloads/DropBridge
    pub fn default_download_dir() -> PathBuf {
        if let Some(user_dirs) = directories::UserDirs::new() {
            if let Some(downloads) = user_dirs.download_dir() {
                return downloads.join("DropBridge");
            }
            return user_dirs.home_dir().join("Downloads").join("DropBridge");
        }
        PathBuf::from("./downloads")
    }

    /// Resolves the default device hostname
    pub fn default_device_name() -> String {
        if let Ok(hostname) = std::env::var("COMPUTERNAME")
            && !hostname.trim().is_empty()
        {
            return hostname;
        }
        if let Ok(hostname) = std::env::var("HOSTNAME")
            && !hostname.trim().is_empty()
        {
            return hostname;
        }
        "DropBridge-PC".to_string()
    }

    /// Path to the config file in %APPDATA%/DropBridge/config.json
    pub fn config_file_path() -> Option<PathBuf> {
        ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION)
            .map(|proj| proj.config_dir().join("config.json"))
    }

    /// Loads the configuration from disk, or generates and saves a new default configuration
    pub fn load_or_create() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        if let Some(path) = Self::config_file_path() {
            return Self::load_or_create_at(&path, Self::default_download_dir());
        }

        // Fallback in-memory/local
        let fallback = AppConfig {
            device_name: Self::default_device_name(),
            port: DEFAULT_PORT,
            token: Self::generate_token(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: true,
            autostart: true,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::detect_system(),
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };
        fallback.ensure_directories()?;
        Ok(fallback)
    }

    fn backup_corrupt_config(path: &Path) -> Option<PathBuf> {
        let file_name = path.file_name()?;
        let backup_path = path.with_file_name(format!("{}.bak", file_name.to_string_lossy()));
        match fs::copy(path, &backup_path) {
            Ok(_) => Some(backup_path),
            Err(copy_err) => {
                tracing::error!(
                    "Failed to copy corrupt config {:?} to {:?}: {}",
                    path,
                    backup_path,
                    copy_err
                );
                match fs::rename(path, &backup_path) {
                    Ok(_) => Some(backup_path),
                    Err(rename_err) => {
                        tracing::error!(
                            "Failed to rename corrupt config {:?} to {:?}: {}",
                            path,
                            backup_path,
                            rename_err
                        );
                        None
                    }
                }
            }
        }
    }

    fn load_or_create_at(
        path: &Path,
        download_dir: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        if path.exists() {
            match fs::read_to_string(path) {
                Ok(content) => match serde_json::from_str::<AppConfig>(&content) {
                    Ok(mut config) => {
                        config.config_path = Some(path.to_path_buf());
                        config.ensure_directories()?;
                        return Ok(config);
                    }
                    Err(err) => {
                        let backup_path = Self::backup_corrupt_config(path);
                        tracing::error!(
                            "Failed to parse config at {:?}: {}. Backed up to {:?} before regenerating defaults.",
                            path,
                            err,
                            backup_path
                        );
                    }
                },
                Err(err) => {
                    let backup_path = Self::backup_corrupt_config(path);
                    tracing::error!(
                        "Failed to read config at {:?}: {}. Backed up to {:?} before regenerating defaults.",
                        path,
                        err,
                        backup_path
                    );
                }
            }
        }

        // Create new configuration
        let config = AppConfig {
            device_name: Self::default_device_name(),
            port: DEFAULT_PORT,
            token: Self::generate_token(),
            device_tokens: Vec::new(),
            download_dir,
            auto_update: true,
            autostart: true,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::detect_system(),
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: Some(path.to_path_buf()),
        };

        config.save_to_path(path)?;
        config.ensure_directories()?;
        Ok(config)
    }

    /// Saves the current configuration to disk when a config path is attached
    pub fn save(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if let Some(ref path) = self.config_path {
            self.save_to_path(path)?;
        }
        Ok(())
    }

    fn save_to_path(&self, path: &Path) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        use std::io::Write;

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }

        let json = serde_json::to_string_pretty(self)?;
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "config.json".to_string());
        let tmp_path = path.with_file_name(format!("{}.tmp.{}", file_name, std::process::id()));

        let write_result = (|| -> std::io::Result<()> {
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp_path)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            drop(file);

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
            }

            fs::rename(&tmp_path, path)?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(Box::new(err));
        }

        Ok(())
    }

    /// Validates an API Bearer token in constant time against the master or issued device tokens
    pub fn is_valid_api_token(&self, candidate: &str) -> bool {
        if candidate.is_empty() {
            return false;
        }
        if !self.token.is_empty() && crate::auth::constant_time_eq(candidate, &self.token) {
            return true;
        }
        let candidate_hash = Self::hash_token(candidate);
        self.device_tokens.iter().any(|dt| {
            if !dt.token_hash.is_empty() {
                crate::auth::constant_time_eq(&candidate_hash, &dt.token_hash)
            } else if !dt.token.is_empty() {
                crate::auth::constant_time_eq(candidate, &dt.token)
            } else {
                false
            }
        })
    }

    /// Issues and stores a new persistent API token for a paired device, capping total stored devices
    pub fn issue_device_token(&mut self, label: impl Into<String>) -> DeviceToken {
        let raw_label = label.into();
        let trimmed = raw_label.trim();
        let safe_label = if trimmed.is_empty() {
            "Paired Device".to_string()
        } else {
            trimmed.chars().take(64).collect()
        };

        let mut id_bytes = [0u8; 8];
        let mut rng = rand::rng();
        rng.fill_bytes(&mut id_bytes);

        let created_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        if self.device_tokens.len() >= MAX_DEVICE_TOKENS {
            let remove_count = self.device_tokens.len() - MAX_DEVICE_TOKENS + 1;
            self.device_tokens.drain(0..remove_count);
        }

        let raw_token = Self::generate_token();
        let token_hash = Self::hash_token(&raw_token);
        let stored_entry = DeviceToken {
            id: hex::encode(id_bytes),
            label: safe_label,
            token: String::new(),
            token_hash,
            created_at_unix,
        };
        self.device_tokens.push(stored_entry.clone());

        let mut returned_entry = stored_entry;
        returned_entry.token = raw_token;
        returned_entry
    }

    /// Rotates the master API token and revokes all previously paired device tokens
    pub fn revoke_all_tokens(&mut self) -> String {
        self.token = Self::generate_token();
        self.device_tokens.clear();
        self.token.clone()
    }

    /// Ensures download directory exists
    pub fn ensure_directories(&self) -> Result<(), std::io::Error> {
        if !self.download_dir.exists() {
            fs::create_dir_all(&self.download_dir)?;
        }
        Ok(())
    }

    /// Returns true when an interface name matches known VPN, tunnel, bridge, or virtual adapters.
    pub fn is_virtual_or_vpn_interface_name(name: &str) -> bool {
        let lower = name.to_lowercase();
        if lower == "lo" {
            return true;
        }
        const PREFIXES: &[&str] = &["zt", "wg", "tun", "tap", "utun", "br-", "ppp"];
        if PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return true;
        }
        const SUBSTRINGS: &[&str] = &[
            "tailscale",
            "zerotier",
            "wireguard",
            "openvpn",
            "nordlynx",
            "mullvad",
            "warp",
            "wintun",
            "docker",
            "podman",
            "veth",
            "virbr",
            "vboxnet",
            "virtualbox",
            "vmware",
            "vmnet",
            "vethernet",
            "wsl",
            "hyper-v",
            "flannel",
            "cni",
            "kube",
            "lxc",
            "lxd",
            "incus",
            "loopback",
        ];
        SUBSTRINGS.iter().any(|s| lower.contains(s))
    }

    /// Heuristic check to determine whether an IPv4 endpoint looks like a LAN interface.
    pub fn is_lan_interface_heuristic(name: &str, ip: Ipv4Addr) -> bool {
        if ip.is_loopback()
            || ip.is_unspecified()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_broadcast()
        {
            return false;
        }
        let octets = ip.octets();
        let is_tailscale_cgnat = octets[0] == 100 && (64..=127).contains(&octets[1]);
        if is_tailscale_cgnat {
            return false;
        }
        !Self::is_virtual_or_vpn_interface_name(name)
    }

    #[cfg(target_os = "linux")]
    fn is_physical_linux_lan_interface(name: &str) -> Option<bool> {
        let net_dir = Path::new("/sys/class/net").join(name);
        if !net_dir.exists() {
            return None;
        }
        let has_device = net_dir.join("device").exists();
        let is_ethernet_arp = fs::read_to_string(net_dir.join("type"))
            .map(|s| s.trim() == "1")
            .unwrap_or(false);
        Some(has_device && is_ethernet_arp)
    }

    /// Determines whether an interface should be treated as a physical/LAN endpoint.
    pub fn is_lan_interface(name: &str, ip: Ipv4Addr) -> bool {
        if !Self::is_lan_interface_heuristic(name, ip) {
            return false;
        }
        #[cfg(target_os = "linux")]
        if let Some(is_physical) = Self::is_physical_linux_lan_interface(name) {
            return is_physical;
        }
        true
    }

    /// Discovers all available network IPv4 endpoints (LAN, Tailscale, VPNs)
    pub fn get_available_endpoints() -> Vec<NetworkEndpoint> {
        let mut endpoints = Vec::new();
        if let Ok(ifaces) = local_ip_address::list_afinet_netifas() {
            for (name, ip) in ifaces {
                if let IpAddr::V4(ipv4) = ip {
                    if ipv4.is_loopback() || ipv4.is_unspecified() || ipv4.is_link_local() {
                        continue;
                    }
                    let octets = ipv4.octets();
                    // Tailscale CGNAT range is 100.64.0.0/10 (100.64.0.0 - 100.127.255.255)
                    let is_tailscale = (octets[0] == 100 && (64..=127).contains(&octets[1]))
                        || name.to_lowercase().contains("tailscale");
                    let is_lan = Self::is_lan_interface(&name, ipv4);
                    endpoints.push(NetworkEndpoint {
                        name,
                        ip: ipv4.to_string(),
                        is_tailscale,
                        is_lan,
                    });
                }
            }
        }
        endpoints
    }

    fn resolve_auto_ips_from_endpoints(endpoints: &[NetworkEndpoint]) -> Vec<IpAddr> {
        let mut ips = Vec::new();
        for ep in endpoints {
            if (ep.is_lan || ep.is_tailscale)
                && let Ok(ip) = ep.ip.parse::<IpAddr>()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !ips.contains(&ip)
            {
                ips.push(ip);
            }
        }
        if ips.is_empty()
            && let Ok(ip) = local_ip_address::local_ip()
            && !ip.is_loopback()
            && !ip.is_unspecified()
        {
            ips.push(ip);
        }
        if ips.is_empty() {
            ips.push(IpAddr::V4(Ipv4Addr::LOCALHOST));
        }
        ips
    }

    fn resolve_lan_ips_from_endpoints(endpoints: &[NetworkEndpoint]) -> Vec<IpAddr> {
        let mut ips = Vec::new();
        for ep in endpoints {
            if ep.is_lan
                && let Ok(ip) = ep.ip.parse::<IpAddr>()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !ips.contains(&ip)
            {
                ips.push(ip);
            }
        }
        if ips.is_empty() {
            for ep in endpoints {
                if ep.is_tailscale
                    && let Ok(ip) = ep.ip.parse::<IpAddr>()
                    && !ip.is_loopback()
                    && !ip.is_unspecified()
                    && !ips.contains(&ip)
                {
                    ips.push(ip);
                }
            }
        }
        if ips.is_empty()
            && let Ok(ip) = local_ip_address::local_ip()
            && !ip.is_loopback()
            && !ip.is_unspecified()
        {
            ips.push(ip);
        }
        if ips.is_empty() {
            ips.push(IpAddr::V4(Ipv4Addr::LOCALHOST));
        }
        ips
    }

    /// Returns the detected LAN IPv4 addresses (falling back to local_ip or 127.0.0.1, never 0.0.0.0).
    pub fn resolve_lan_ips() -> Vec<IpAddr> {
        let endpoints = Self::get_available_endpoints();
        Self::resolve_lan_ips_from_endpoints(&endpoints)
    }

    /// Returns the active bind entries (CLI override takes precedence over persisted config).
    pub fn effective_bind_entries(&self) -> &[String] {
        self.runtime_bind_override
            .as_deref()
            .unwrap_or(&self.bind_addresses)
    }

    fn resolve_entry_ips(
        entry: &str,
        port: u16,
        endpoints: &[NetworkEndpoint],
    ) -> Vec<IpAddr> {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        if let Ok(ip) = trimmed.parse::<IpAddr>() {
            return vec![ip];
        }
        let mut by_iface = Vec::new();
        for ep in endpoints {
            if ep.name.eq_ignore_ascii_case(trimmed)
                && let Ok(ip) = ep.ip.parse::<IpAddr>()
                && !by_iface.contains(&ip)
            {
                by_iface.push(ip);
            }
        }
        if !by_iface.is_empty() {
            return by_iface;
        }
        if let Ok(resolved) = (trimmed, port).to_socket_addrs() {
            let mut matched_local = Vec::new();
            let mut fallback_v4 = Vec::new();
            for sock in resolved {
                let ip = sock.ip();
                if ip.is_unspecified() {
                    continue;
                }
                if let IpAddr::V4(v4) = ip {
                    let ip_str = v4.to_string();
                    let addr = IpAddr::V4(v4);
                    if endpoints.iter().any(|ep| ep.ip == ip_str) {
                        if !matched_local.contains(&addr) {
                            matched_local.push(addr);
                        }
                    } else if !v4.is_loopback() && !fallback_v4.contains(&addr) {
                        fallback_v4.push(addr);
                    }
                }
            }
            if !matched_local.is_empty() {
                return matched_local;
            }
            if !fallback_v4.is_empty() {
                return fallback_v4;
            }
        }
        Vec::new()
    }

    fn resolve_entries_to_ips(
        entries: &[String],
        port: u16,
        endpoints: &[NetworkEndpoint],
    ) -> Vec<IpAddr> {
        let mut ips = Vec::new();
        for entry in entries {
            for ip in Self::resolve_entry_ips(entry, port, endpoints) {
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
        ips
    }

    /// Resolves the primary host or IP to advertise for pairing
    pub fn resolve_primary_host(&self) -> String {
        let endpoints = Self::get_available_endpoints();
        self.resolve_primary_host_with_endpoints(&endpoints)
    }

    /// Resolves the primary host or IP using the supplied interface list.
    pub fn resolve_primary_host_with_endpoints(&self, endpoints: &[NetworkEndpoint]) -> String {
        if let Some(ref override_entries) = self.runtime_bind_override {
            let ips = Self::resolve_entries_to_ips(override_entries, self.port, endpoints);
            if let Some(ip) = ips.into_iter().find(|ip| !ip.is_unspecified()) {
                return ip.to_string();
            }
        }
        if let Some(ref custom) = self.custom_host {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if !self.bind_addresses.is_empty() {
            let ips = Self::resolve_entries_to_ips(&self.bind_addresses, self.port, endpoints);
            if let Some(ip) = ips.into_iter().find(|ip| !ip.is_unspecified()) {
                return ip.to_string();
            }
        }
        Self::resolve_lan_ips_from_endpoints(endpoints)
            .into_iter()
            .next()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string())
    }

    /// Resolves the socket addresses the HTTP server should bind to.
    pub fn resolve_bind_addrs(&self) -> Vec<SocketAddr> {
        let endpoints = Self::get_available_endpoints();
        self.resolve_bind_addrs_with_endpoints(&endpoints)
    }

    /// Resolves socket bind addresses using the provided interface list.
    pub fn resolve_bind_addrs_with_endpoints(
        &self,
        endpoints: &[NetworkEndpoint],
    ) -> Vec<SocketAddr> {
        let entries = self.effective_bind_entries();
        if !entries.is_empty() {
            let ips = Self::resolve_entries_to_ips(entries, self.port, endpoints);
            if let Some(wildcard) = ips.iter().copied().find(|ip| ip.is_unspecified()) {
                return vec![SocketAddr::new(wildcard, self.port)];
            }
            if !ips.is_empty() {
                return ips
                    .into_iter()
                    .map(|ip| SocketAddr::new(ip, self.port))
                    .collect();
            }
            tracing::warn!(
                "Configured bind addresses {:?} did not resolve to any active IP; falling back to Auto (LAN)",
                entries
            );
        }

        if let Some(ref custom) = self.custom_host {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                let ips = Self::resolve_entry_ips(trimmed, self.port, endpoints);
                if !ips.is_empty() {
                    return ips
                        .into_iter()
                        .map(|ip| SocketAddr::new(ip, self.port))
                        .collect();
                }
            }
        }

        Self::resolve_auto_ips_from_endpoints(endpoints)
            .into_iter()
            .map(|ip| SocketAddr::new(ip, self.port))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_generation() {
        let token1 = AppConfig::generate_token();
        let token2 = AppConfig::generate_token();
        assert_eq!(token1.len(), 64);
        assert_eq!(token2.len(), 64);
        assert_ne!(token1, token2);
    }

    #[test]
    fn test_config_serialization() {
        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "abcdef123456".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("C:/test_downloads"),
            auto_update: true,
            autostart: false,
            shortcut_url: Some("https://www.icloud.com/shortcuts/fec06d32321c4284b96f76457f296206".to_string()),
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::Es,
            custom_host: Some("100.115.92.10".to_string()),
            bind_addresses: vec!["100.115.92.10".to_string()],
            runtime_bind_override: Some(vec!["127.0.0.1".to_string()]),
            config_path: None,
        };

        let serialized = serde_json::to_string(&config).unwrap();
        assert!(!serialized.contains("runtime_bind_override"));
        assert!(!serialized.contains("config_path"));
        let deserialized: AppConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(config.device_name, deserialized.device_name);
        assert_eq!(config.port, deserialized.port);
        assert_eq!(config.token, deserialized.token);
        assert_eq!(config.device_tokens, deserialized.device_tokens);
        assert_eq!(config.shortcut_url, deserialized.shortcut_url);
        assert_eq!(config.notifications_enabled, deserialized.notifications_enabled);
        assert_eq!(config.play_sound, deserialized.play_sound);
        assert_eq!(config.open_folder_on_receive, deserialized.open_folder_on_receive);
        assert_eq!(config.clipboard_sync, deserialized.clipboard_sync);
        assert_eq!(config.language, deserialized.language);
        assert_eq!(config.custom_host, deserialized.custom_host);
        assert_eq!(config.bind_addresses, deserialized.bind_addresses);
        assert!(deserialized.runtime_bind_override.is_none());
        assert!(deserialized.config_path.is_none());
    }

    #[test]
    fn test_config_backwards_compatibility() {
        let legacy_json = r#"{
            "device_name": "LegacyPC",
            "port": 53317,
            "token": "abc",
            "download_dir": "./downloads",
            "auto_update": true,
            "autostart": false,
            "quickshare_enabled": true,
            "quickshare_visibility": "visible",
            "quickshare_auto_accept": false,
            "quickshare_port": 53318
        }"#;
        let deserialized: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(deserialized.device_name, "LegacyPC");
        assert!(deserialized.bind_addresses.is_empty());
        assert!(deserialized.device_tokens.is_empty());
        assert!(deserialized.runtime_bind_override.is_none());
        assert!(deserialized.config_path.is_none());
    }

    #[test]
    fn test_resolve_primary_host_prefers_custom() {
        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "token".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: Some("my-pc.tailnet-xyz.ts.net".to_string()),
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        assert_eq!(config.resolve_primary_host(), "my-pc.tailnet-xyz.ts.net");

        config.custom_host = None;
        assert!(!config.resolve_primary_host().is_empty());
    }

    #[test]
    fn test_available_endpoints_detection() {
        let endpoints = AppConfig::get_available_endpoints();
        for ep in &endpoints {
            assert!(!ep.ip.is_empty());
            assert!(!ep.name.is_empty());
            if ep.is_tailscale {
                let parts: Vec<&str> = ep.ip.split('.').collect();
                assert_eq!(parts[0], "100");
            }
        }
    }

    #[test]
    fn test_lan_interface_heuristics() {
        assert!(AppConfig::is_lan_interface_heuristic(
            "eth0",
            Ipv4Addr::new(192, 168, 1, 10)
        ));
        assert!(AppConfig::is_lan_interface_heuristic(
            "enp3s0",
            Ipv4Addr::new(192, 168, 1, 11)
        ));
        assert!(AppConfig::is_lan_interface_heuristic(
            "wlp2s0",
            Ipv4Addr::new(192, 168, 1, 12)
        ));
        assert!(AppConfig::is_lan_interface_heuristic(
            "Wi-Fi",
            Ipv4Addr::new(192, 168, 1, 13)
        ));
        assert!(AppConfig::is_lan_interface_heuristic(
            "Ethernet",
            Ipv4Addr::new(10, 0, 0, 5)
        ));

        assert!(!AppConfig::is_lan_interface_heuristic(
            "tailscale0",
            Ipv4Addr::new(100, 80, 1, 5)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "zt3jn21a",
            Ipv4Addr::new(10, 147, 20, 12)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "wg0",
            Ipv4Addr::new(10, 8, 0, 2)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "docker0",
            Ipv4Addr::new(172, 17, 0, 1)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "br-1234abcd",
            Ipv4Addr::new(172, 18, 0, 1)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "veth1a2b",
            Ipv4Addr::new(172, 19, 0, 1)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "virbr0",
            Ipv4Addr::new(192, 168, 122, 1)
        ));
        assert!(!AppConfig::is_lan_interface_heuristic(
            "vEthernet (WSL)",
            Ipv4Addr::new(172, 24, 0, 1)
        ));
    }

    #[test]
    fn test_resolve_bind_addrs_auto_lan_and_custom_host() {
        let endpoints = vec![
            NetworkEndpoint {
                name: "wlp2s0".to_string(),
                ip: "192.168.1.50".to_string(),
                is_tailscale: false,
                is_lan: true,
            },
            NetworkEndpoint {
                name: "tailscale0".to_string(),
                ip: "100.80.1.5".to_string(),
                is_tailscale: true,
                is_lan: false,
            },
            NetworkEndpoint {
                name: "docker0".to_string(),
                ip: "172.17.0.1".to_string(),
                is_tailscale: false,
                is_lan: false,
            },
        ];

        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "token".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        let auto_addrs = config.resolve_bind_addrs_with_endpoints(&endpoints);
        assert_eq!(
            auto_addrs,
            vec![
                SocketAddr::from(([192, 168, 1, 50], 53317)),
                SocketAddr::from(([100, 80, 1, 5], 53317)),
            ]
        );
        assert!(!auto_addrs.iter().any(|a| a.ip().is_unspecified()));

        config.custom_host = Some("100.80.1.5".to_string());
        let custom_addrs = config.resolve_bind_addrs_with_endpoints(&endpoints);
        assert_eq!(
            custom_addrs,
            vec![SocketAddr::from(([100, 80, 1, 5], 53317))]
        );
    }

    #[test]
    fn test_resolve_multiple_bind_addresses_and_interface_names() {
        let endpoints = vec![
            NetworkEndpoint {
                name: "eth0".to_string(),
                ip: "192.168.1.50".to_string(),
                is_tailscale: false,
                is_lan: true,
            },
            NetworkEndpoint {
                name: "tailscale0".to_string(),
                ip: "100.80.1.5".to_string(),
                is_tailscale: true,
                is_lan: false,
            },
            NetworkEndpoint {
                name: "zt0".to_string(),
                ip: "10.147.20.12".to_string(),
                is_tailscale: false,
                is_lan: false,
            },
        ];

        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "token".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: vec!["100.80.1.5".to_string(), "10.147.20.12".to_string()],
            runtime_bind_override: None,
            config_path: None,
        };

        let multi_ips = config.resolve_bind_addrs_with_endpoints(&endpoints);
        assert_eq!(
            multi_ips,
            vec![
                SocketAddr::from(([100, 80, 1, 5], 53317)),
                SocketAddr::from(([10, 147, 20, 12], 53317)),
            ]
        );
        assert_eq!(
            config.resolve_primary_host_with_endpoints(&endpoints),
            "100.80.1.5"
        );

        config.bind_addresses = vec!["tailscale0".to_string(), "zt0".to_string()];
        let iface_addrs = config.resolve_bind_addrs_with_endpoints(&endpoints);
        assert_eq!(
            iface_addrs,
            vec![
                SocketAddr::from(([100, 80, 1, 5], 53317)),
                SocketAddr::from(([10, 147, 20, 12], 53317)),
            ]
        );

        config.custom_host = Some("192.168.1.50".to_string());
        config.runtime_bind_override = Some(vec!["zt0".to_string()]);
        assert_eq!(
            config.resolve_bind_addrs_with_endpoints(&endpoints),
            vec![SocketAddr::from(([10, 147, 20, 12], 53317))]
        );
        assert_eq!(
            config.resolve_primary_host_with_endpoints(&endpoints),
            "10.147.20.12"
        );
    }

    #[test]
    fn test_device_token_issuance_validation_cap_and_revocation() {
        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "master-token-abc".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        assert!(config.is_valid_api_token("master-token-abc"));
        assert!(!config.is_valid_api_token(""));
        assert!(!config.is_valid_api_token("wrong-token"));

        let issued = config.issue_device_token("  iPhone 16  ");
        assert_eq!(issued.label, "iPhone 16");
        assert_eq!(issued.id.len(), 16);
        assert_eq!(issued.token.len(), 64);
        assert!(config.is_valid_api_token(&issued.token));
        assert!(config.is_valid_api_token("master-token-abc"));

        let blank_label = config.issue_device_token("   ");
        assert_eq!(blank_label.label, "Paired Device");

        // Cap enforcement at MAX_DEVICE_TOKENS
        for idx in 0..(MAX_DEVICE_TOKENS + 5) {
            config.issue_device_token(format!("Device {}", idx));
        }
        assert_eq!(config.device_tokens.len(), MAX_DEVICE_TOKENS);

        // Revoking rotates master token and wipes all issued device tokens
        let new_master = config.revoke_all_tokens();
        assert_ne!(new_master, "master-token-abc");
        assert!(config.device_tokens.is_empty());
        assert!(config.is_valid_api_token(&new_master));
        assert!(!config.is_valid_api_token("master-token-abc"));
        assert!(!config.is_valid_api_token(&issued.token));
    }

    #[test]
    fn test_device_token_stored_hashed_and_not_serialized_in_plaintext() {
        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "master-token".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        let issued = config.issue_device_token("iPad Pro");
        let expected_hash = AppConfig::hash_token(&issued.token);
        assert_eq!(issued.token_hash, expected_hash);
        assert_eq!(config.device_tokens[0].token, "");
        assert_eq!(config.device_tokens[0].token_hash, expected_hash);

        let json = serde_json::to_string(&config).unwrap();
        assert!(!json.contains(&issued.token));
        assert!(json.contains(&expected_hash));

        let reloaded: AppConfig = serde_json::from_str(&json).unwrap();
        assert!(reloaded.is_valid_api_token(&issued.token));
        assert!(!reloaded.is_valid_api_token(&expected_hash));
        assert!(!reloaded.is_valid_api_token("wrong-device-token"));
    }

    #[test]
    fn test_legacy_plaintext_device_token_backwards_compatibility() {
        let legacy_json = r#"{
            "device_name": "LegacyPC",
            "port": 53317,
            "token": "master-token",
            "device_tokens": [
                {
                    "id": "0123456789abcdef",
                    "label": "Old Phone",
                    "token": "legacy-plaintext-device-token",
                    "created_at_unix": 1700000000
                }
            ],
            "download_dir": "./downloads",
            "auto_update": true,
            "autostart": false
        }"#;

        let config: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(config.device_tokens.len(), 1);
        assert!(config.device_tokens[0].token_hash.is_empty());
        assert!(config.is_valid_api_token("legacy-plaintext-device-token"));
        assert!(!config.is_valid_api_token("other-token"));
    }

    fn make_temp_test_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "dropbridge-config-test-{}-{}-{}",
            label,
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_save_to_path_is_atomic_and_cleans_temp_file() {
        let dir = make_temp_test_dir("atomic-save");
        let config_path = dir.join("config.json");
        let tmp_path = dir.join(format!("config.json.tmp.{}", std::process::id()));

        let mut config = AppConfig {
            device_name: "AtomicPC".to_string(),
            port: 53317,
            token: "initial-token".to_string(),
            device_tokens: Vec::new(),
            download_dir: dir.join("downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: Some(config_path.clone()),
        };

        config.save_to_path(&config_path).unwrap();
        assert!(config_path.exists());
        assert!(!tmp_path.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&config_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        config.token = "updated-token".to_string();
        config.save_to_path(&config_path).unwrap();
        assert!(!tmp_path.exists());

        let reloaded: AppConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(reloaded.token, "updated-token");
        assert_eq!(reloaded.device_name, "AtomicPC");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_or_create_backs_up_corrupt_config() {
        let dir = make_temp_test_dir("corrupt-backup");
        let config_path = dir.join("config.json");
        let backup_path = dir.join("config.json.bak");
        let downloads_dir = dir.join("downloads");
        let corrupt_payload = "{ not valid json ::: \"token\": \"keep-me\"";

        fs::write(&config_path, corrupt_payload).unwrap();

        let loaded = AppConfig::load_or_create_at(&config_path, downloads_dir.clone()).unwrap();
        assert_eq!(loaded.token.len(), 64);
        assert!(backup_path.exists());
        assert_eq!(fs::read_to_string(&backup_path).unwrap(), corrupt_payload);

        let persisted: AppConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(persisted.token, loaded.token);
        assert!(downloads_dir.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_or_create_backs_up_unreadable_utf8_config() {
        let dir = make_temp_test_dir("invalid-utf8-backup");
        let config_path = dir.join("config.json");
        let backup_path = dir.join("config.json.bak");
        let downloads_dir = dir.join("downloads");
        let invalid_bytes = [0xffu8, 0xfe, 0xfd, 0x00, 0x80];

        fs::write(&config_path, invalid_bytes).unwrap();

        let loaded = AppConfig::load_or_create_at(&config_path, downloads_dir).unwrap();
        assert_eq!(loaded.token.len(), 64);
        assert!(backup_path.exists());
        assert_eq!(fs::read(&backup_path).unwrap(), invalid_bytes);

        let _ = fs::remove_dir_all(&dir);
    }
}
