use crate::config::AppConfig;
use local_ip_address::local_ip;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub fullname: String,
    pub device_name: String,
    pub ip: String,
    pub port: u16,
    pub version: String,
}

pub type PeerList = Arc<RwLock<Vec<DiscoveredPeer>>>;

pub struct MdnsResponder {
    daemon: ServiceDaemon,
    service_fullname: String,
    shared_self_fullname: Arc<RwLock<String>>,
    peers: PeerList,
}

impl MdnsResponder {
    pub const SERVICE_TYPE: &'static str = "_dropbridge._tcp.local.";

    pub fn empty_peers() -> PeerList {
        Arc::new(RwLock::new(Vec::new()))
    }

    pub fn peers(&self) -> PeerList {
        self.peers.clone()
    }

    pub fn service_fullname(&self) -> &str {
        &self.service_fullname
    }

    fn sanitize_device_name(device_name: &str) -> String {
        let clean_name = sanitize_filename::sanitize(device_name);
        if clean_name.is_empty() {
            "PC".to_string()
        } else {
            clean_name
        }
    }

    fn build_service_info(
        device_name: &str,
        port: u16,
        ip: IpAddr,
    ) -> Result<ServiceInfo, Box<dyn std::error::Error + Send + Sync>> {
        let clean_name = Self::sanitize_device_name(device_name);
        let instance_name = format!("DropBridge-{}", clean_name);
        let host_name = format!("{}.local.", clean_name.to_lowercase().replace(' ', "-"));

        let mut properties = HashMap::new();
        properties.insert("version".to_string(), env!("CARGO_PKG_VERSION").to_string());
        properties.insert("device_name".to_string(), device_name.to_string());
        properties.insert("port".to_string(), port.to_string());

        let service_info = ServiceInfo::new(
            Self::SERVICE_TYPE,
            &instance_name,
            &host_name,
            ip,
            port,
            properties,
        )?;
        Ok(service_info)
    }

    fn select_advertised_ip(lan_ips: &[IpAddr], fallback: Option<IpAddr>) -> Option<IpAddr> {
        lan_ips
            .iter()
            .copied()
            .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
            .or_else(|| fallback.filter(|ip| !ip.is_loopback() && !ip.is_unspecified()))
    }

    fn resolve_advertised_ip() -> Result<IpAddr, Box<dyn std::error::Error + Send + Sync>> {
        let lan_ips = AppConfig::resolve_lan_ips();
        let fallback = local_ip().ok();
        Self::select_advertised_ip(&lan_ips, fallback)
            .ok_or_else(|| "Unable to determine a non-loopback IP address for mDNS".into())
    }

    pub fn upsert_peer(peers: &PeerList, peer: DiscoveredPeer) {
        let mut guard = peers.write().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.iter_mut().find(|p| p.fullname == peer.fullname) {
            *existing = peer;
        } else {
            guard.push(peer);
        }
        guard.sort_by(|a, b| a.device_name.cmp(&b.device_name).then_with(|| a.ip.cmp(&b.ip)));
    }

    pub fn remove_peer(peers: &PeerList, fullname: &str) {
        let mut guard = peers.write().unwrap_or_else(|e| e.into_inner());
        guard.retain(|p| p.fullname != fullname);
    }

    /// Starts advertising the DropBridge service using the best detected LAN IP (falling back to `local_ip()`).
    pub fn start(
        device_name: &str,
        port: u16,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let my_ip = Self::resolve_advertised_ip()?;
        Self::start_with_ip(device_name, port, my_ip)
    }

    /// Starts advertising the DropBridge service on the specified IP address and discovering peers.
    pub fn start_with_ip(
        device_name: &str,
        port: u16,
        ip: IpAddr,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let daemon = ServiceDaemon::new()?;
        let service_info = Self::build_service_info(device_name, port, ip)?;

        let fullname = service_info.get_fullname().to_string();
        let host_name = service_info.get_hostname().to_string();
        daemon.register(service_info)?;

        info!(
            "mDNS Service registered: {} at {}:{} ({})",
            fullname, ip, port, host_name
        );

        let peers = Self::empty_peers();
        let shared_self_fullname = Arc::new(RwLock::new(fullname.clone()));
        if let Ok(browse_rx) = daemon.browse(Self::SERVICE_TYPE) {
            let peers_bg = peers.clone();
            let self_fullname_bg = shared_self_fullname.clone();
            std::thread::spawn(move || {
                while let Ok(event) = browse_rx.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(resolved) => {
                            let resolved_fullname = resolved.get_fullname().to_string();
                            let is_self = {
                                let guard = self_fullname_bg
                                    .read()
                                    .unwrap_or_else(|e| e.into_inner());
                                resolved_fullname == *guard
                            };
                            if is_self {
                                continue;
                            }
                            let ip_opt = resolved
                                .get_addresses_v4()
                                .into_iter()
                                .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
                                .map(|ip| ip.to_string());
                            let Some(ip) = ip_opt else {
                                continue;
                            };
                            let fallback_name = resolved_fullname
                                .split('.')
                                .next()
                                .unwrap_or("Drop Bridge")
                                .strip_prefix("DropBridge-")
                                .unwrap_or("Drop Bridge")
                                .to_string();
                            let dev_name = resolved
                                .get_property_val_str("device_name")
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToString::to_string)
                                .unwrap_or(fallback_name);
                            let version = resolved
                                .get_property_val_str("version")
                                .unwrap_or("")
                                .to_string();
                            Self::upsert_peer(
                                &peers_bg,
                                DiscoveredPeer {
                                    fullname: resolved_fullname,
                                    device_name: dev_name,
                                    ip,
                                    port: resolved.get_port(),
                                    version,
                                },
                            );
                        }
                        ServiceEvent::ServiceRemoved(_, removed_fullname) => {
                            Self::remove_peer(&peers_bg, &removed_fullname);
                        }
                        _ => {}
                    }
                }
            });
        }

        Ok(Self {
            daemon,
            service_fullname: fullname,
            shared_self_fullname,
            peers,
        })
    }

    /// Unregisters the previous mDNS record and registers a new one with the updated IP/device/port.
    pub fn refresh(
        &mut self,
        device_name: &str,
        port: u16,
        ip: IpAddr,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let service_info = Self::build_service_info(device_name, port, ip)?;
        let new_fullname = service_info.get_fullname().to_string();
        let host_name = service_info.get_hostname().to_string();

        if let Err(e) = self.daemon.unregister(&self.service_fullname) {
            warn!(
                "Failed to unregister previous mDNS service {} during refresh: {}",
                self.service_fullname, e
            );
        }

        self.daemon.register(service_info)?;
        self.service_fullname = new_fullname.clone();
        {
            let mut guard = self
                .shared_self_fullname
                .write()
                .unwrap_or_else(|e| e.into_inner());
            *guard = new_fullname.clone();
        }

        info!(
            "mDNS Service refreshed: {} at {}:{} ({})",
            new_fullname, ip, port, host_name
        );
        Ok(())
    }

    /// Stops advertising the service and shuts down the mDNS daemon cleanly.
    pub fn stop(&self) {
        if let Err(e) = self.daemon.unregister(&self.service_fullname) {
            error!("Failed to unregister mDNS service: {}", e);
        } else {
            info!("mDNS Service unregistered successfully");
        }
        if let Err(e) = self.daemon.shutdown() {
            warn!("Failed to shut down mDNS daemon cleanly: {}", e);
        } else {
            info!("mDNS daemon shut down cleanly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discovered_peer_upsert_and_removal() {
        let peers = MdnsResponder::empty_peers();
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Laptop._dropbridge._tcp.local.".to_string(),
                device_name: "Laptop".to_string(),
                ip: "192.168.1.20".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Desktop._dropbridge._tcp.local.".to_string(),
                device_name: "Desktop".to_string(),
                ip: "192.168.1.10".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );

        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 2);
            assert_eq!(guard[0].device_name, "Desktop");
            assert_eq!(guard[1].device_name, "Laptop");
        }

        // Update existing peer IP
        MdnsResponder::upsert_peer(
            &peers,
            DiscoveredPeer {
                fullname: "DropBridge-Laptop._dropbridge._tcp.local.".to_string(),
                device_name: "Laptop".to_string(),
                ip: "192.168.1.25".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );
        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 2);
            assert_eq!(guard[1].ip, "192.168.1.25");
        }

        MdnsResponder::remove_peer(&peers, "DropBridge-Desktop._dropbridge._tcp.local.");
        {
            let guard = peers.read().unwrap();
            assert_eq!(guard.len(), 1);
            assert_eq!(guard[0].device_name, "Laptop");
        }
    }

    #[test]
    fn test_select_advertised_ip_prefers_lan_and_filters_loopback() {
        let lan: IpAddr = "192.168.1.42".parse().unwrap();
        let fallback: IpAddr = "10.0.0.5".parse().unwrap();
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let unspecified: IpAddr = "0.0.0.0".parse().unwrap();

        assert_eq!(
            MdnsResponder::select_advertised_ip(&[loopback, unspecified, lan], Some(fallback)),
            Some(lan)
        );
        assert_eq!(
            MdnsResponder::select_advertised_ip(&[loopback], Some(fallback)),
            Some(fallback)
        );
        assert_eq!(
            MdnsResponder::select_advertised_ip(&[loopback, unspecified], Some(loopback)),
            None
        );
        assert_eq!(MdnsResponder::select_advertised_ip(&[], None), None);
    }

    #[test]
    fn test_build_service_info_sanitizes_name_and_sets_properties() {
        let ip: IpAddr = "192.168.1.42".parse().unwrap();
        let info = MdnsResponder::build_service_info("My PC", 53317, ip).unwrap();
        assert_eq!(info.get_fullname(), "DropBridge-My PC._dropbridge._tcp.local.");
        assert_eq!(info.get_hostname(), "my-pc.local.");
        assert_eq!(info.get_port(), 53317);
        assert_eq!(info.get_property_val_str("device_name"), Some("My PC"));
        assert_eq!(info.get_property_val_str("port"), Some("53317"));
        assert!(info.get_addresses().contains(&ip));

        let fallback_info = MdnsResponder::build_service_info("   ", 53318, ip).unwrap();
        assert_eq!(
            fallback_info.get_fullname(),
            "DropBridge-PC._dropbridge._tcp.local."
        );
        assert_eq!(fallback_info.get_hostname(), "pc.local.");
    }
}
