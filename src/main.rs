#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod auth;
pub mod autostart;
pub mod cli;
pub mod clipboard;
pub mod config;
pub mod i18n;
pub mod mdns;
pub mod notification;
pub mod qr;
pub mod server;
pub mod tray;
pub mod ui;
pub mod updater;

use autostart::AutostartManager;
use clipboard::ClipboardManager;
use config::{AppConfig, read_config, write_config};
use mdns::MdnsResponder;
use notification::NotificationManager;
use qr::QrManager;
use server::{AppState, HttpServerManager, ServerEvent, create_router};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::sync::{broadcast, mpsc};
use tracing::{error, info, warn};
use tray::{TrayCommand, TrayManager};
use ui::win_ui;
use updater::AutoUpdater;

static LOG_FILE: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

#[derive(Clone, Copy)]
struct FileLogWriter;

impl io::Write for FileLogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(mutex) = LOG_FILE.get()
            && let Ok(mut f) = mutex.lock()
        {
            let _ = f.write_all(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(mutex) = LOG_FILE.get()
            && let Ok(mut f) = mutex.lock()
        {
            let _ = f.flush();
        }
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for FileLogWriter {
    type Writer = FileLogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        FileLogWriter
    }
}

fn init_file_logging_and_panic_hook() {
    if let Some(cfg_path) = AppConfig::config_file_path()
        && let Some(dir) = cfg_path.parent()
    {
        let _ = std::fs::create_dir_all(dir);
        let log_path = dir.join("dropbridge.log");
        if let Ok(meta) = std::fs::metadata(&log_path)
            && meta.len() > 256 * 1024
        {
            let _ = std::fs::write(&log_path, b"");
        }
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = LOG_FILE.set(Mutex::new(file));
        }
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let msg = format!("PANIC at {}: {}\n", location, payload);
        if let Some(mutex) = LOG_FILE.get()
            && let Ok(mut f) = mutex.lock()
        {
            let _ = f.write_all(msg.as_bytes());
            let _ = f.flush();
        }
        error!("{}", msg.trim_end());
        default_hook(info);
    }));
}

#[cfg(windows)]
static SINGLE_INSTANCE_MUTEX: Mutex<Option<isize>> = Mutex::new(None);

#[cfg(windows)]
fn acquire_single_instance_lock(wait_briefly: bool) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = OsStr::new("Local\\DropBridge_SingleInstance_Mutex")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let attempts = if wait_briefly { 20 } else { 1 };
    for i in 0..attempts {
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() {
                return true;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                if i + 1 < attempts {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                return false;
            }
            if let Ok(mut guard) = SINGLE_INSTANCE_MUTEX.lock() {
                *guard = Some(handle as isize);
            }
            return true;
        }
    }
    false
}

pub fn release_single_instance_lock() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        if let Ok(mut guard) = SINGLE_INSTANCE_MUTEX.lock()
            && let Some(raw) = guard.take()
        {
            unsafe {
                CloseHandle(raw as HANDLE);
            }
        }
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let cli_args = match cli::parse_args(std::env::args()) {
        Ok(cli::CliAction::Run(args)) => args,
        Ok(cli::CliAction::PrintHelp) => {
            println!("{}", cli::help_text());
            return Ok(());
        }
        Ok(cli::CliAction::PrintVersion) => {
            println!("{}", cli::version_text());
            return Ok(());
        }
        Err(msg) => {
            eprintln!("{}", msg);
            std::process::exit(2);
        }
    };

    // Initialize file-backed tracing subscriber and panic hook
    init_file_logging_and_panic_hook();
    tracing_subscriber::fmt()
        .with_writer(FileLogWriter)
        .with_ansi(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "drop_bridge=info,tower_http=info".into()),
        )
        .init();

    #[cfg(windows)]
    if !acquire_single_instance_lock(cli_args.start_in_tray) {
        info!("Another DropBridge instance is already running.");
        if !cli_args.start_in_tray {
            win_ui::focus_existing_instance();
        }
        return Ok(());
    }

    info!("Starting DropBridge v{}...", env!("CARGO_PKG_VERSION"));

    // Clean up residual binaries from previous hot-swap updates
    AutoUpdater::cleanup_old_binaries();
    AutoUpdater::record_activity();

    // Load or initialize persistent configuration
    let mut config = AppConfig::load_or_create()?;
    if !cli_args.bind_addresses.is_empty() {
        config.runtime_bind_override = Some(cli_args.bind_addresses.clone());
    }
    let port = config.port;
    let device_name = config.device_name.clone();

    // Start mDNS advertisement
    let mut mdns = match MdnsResponder::start(&device_name, port) {
        Ok(m) => {
            info!("mDNS responder started for {}", device_name);
            Some(m)
        }
        Err(e) => {
            error!("Failed to start mDNS responder: {}", e);
            None
        }
    };

    // Initialize server state & broadcast channel
    let peers = mdns
        .as_ref()
        .map(|m| m.peers())
        .unwrap_or_else(MdnsResponder::empty_peers);
    let (state, mut event_rx) =
        AppState::with_pairing_and_peers(config.clone(), auth::PairingManager::new(), peers);
    if !cli_args.send_files.is_empty() {
        let added = state.shared_files.add_files(cli_args.send_files.clone());
        info!(
            "Shared {} file(s) from --send CLI flag for phone download",
            added.len()
        );
    }
    let router = create_router(state.clone());

    // Bind selectively to configured or detected LAN addresses
    let bind_addrs = config.resolve_bind_addrs();
    let mut server_mgr = HttpServerManager::start(&bind_addrs, router.clone()).await?;

    // Spawn ServerEvent consumer (Notifications & Automation)
    let config_events = state.config.clone();
    tokio::spawn(async move {
        loop {
            let event = match event_rx.recv().await {
                Ok(ev) => ev,
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    warn!("ServerEvent consumer lagged by {} events", n);
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            };
            AutoUpdater::record_activity();
            let (
                play_sound,
                notifications_enabled,
                open_folder_on_receive,
                language,
                download_dir,
            ) = {
                let conf = read_config(&config_events);
                (
                    conf.play_sound,
                    conf.notifications_enabled,
                    conf.open_folder_on_receive,
                    conf.language,
                    conf.download_dir.clone(),
                )
            };
            match event {
                ServerEvent::FileReceived {
                    filename,
                    path,
                    size_bytes,
                } => {
                    if play_sound {
                        NotificationManager::play_chime();
                    }
                    if notifications_enabled {
                        NotificationManager::notify_file_received(
                            &filename,
                            &path,
                            size_bytes,
                            language,
                        );
                    }
                    if open_folder_on_receive {
                        NotificationManager::open_directory(&download_dir);
                    }
                }
                ServerEvent::ClipboardReceived {
                    content_type,
                    summary,
                } => {
                    if play_sound {
                        NotificationManager::play_chime();
                    }
                    if notifications_enabled {
                        NotificationManager::notify_clipboard(
                            &content_type,
                            &summary,
                            language,
                        );
                    }
                }
                ServerEvent::PairingTokenConsumed => {
                    win_ui::refresh_pairing_state();
                }
            }
        }
    });

    // Start auto-updater background checker
    AutoUpdater::spawn_background_checker(state.config.clone());

    let config_arc = state.config.clone();

    // Sync autostart command if enabled (ensures --minimized flag and current path are registered)
    if config.autostart
        && let Err(e) = AutostartManager::set_enabled(true)
    {
        warn!("Failed to sync autostart entry: {}", e);
    }

    // Set up System Tray command channel before starting UI thread
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TrayCommand>();

    // Start Native UI Window thread (starts visible unless launched with --tray / --minimized)
    win_ui::start_ui_thread(
        config_arc.clone(),
        state.pairing.clone(),
        state.shared_files.clone(),
        cmd_tx.clone(),
        cli_args.start_in_tray,
    );

    // Set up System Tray
    let _tray_thread = TrayManager::spawn_tray(config_arc.clone(), cmd_tx);

    // Periodically refresh pairing state when the active pairing token expires
    let pairing_refresh = state.pairing.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
        interval.tick().await;
        loop {
            interval.tick().await;
            if pairing_refresh.is_expired_or_empty() {
                win_ui::refresh_pairing_state();
            }
        }
    });

    info!("DropBridge is active in system tray. Zero-config ready!");

    // Periodically reconcile bound network interfaces (handles Tailscale / Wi-Fi connecting or disconnecting)
    let mut net_sync_interval = tokio::time::interval(std::time::Duration::from_secs(15));
    net_sync_interval.tick().await;

    // Main event loop handling system tray commands and live network changes
    loop {
        let cmd = tokio::select! {
            maybe_cmd = cmd_rx.recv() => match maybe_cmd {
                Some(c) => c,
                None => break,
            },
            _ = net_sync_interval.tick() => {
                let desired = read_config(&config_arc).resolve_bind_addrs();
                if server_mgr.reconcile(&desired, router.clone()).await {
                    win_ui::refresh_pairing_state();
                    if let (Some(m), Some(ip)) = (mdns.as_mut(), pick_mdns_ip(&desired))
                        && let Err(e) = m.refresh(&device_name, port, ip)
                    {
                        warn!("Failed to refresh mDNS responder: {}", e);
                    }
                }
                continue;
            }
        };
        if !matches!(cmd, TrayCommand::Exit) {
            AutoUpdater::record_activity();
        }
        match cmd {
            TrayCommand::PairDevice => {
                let (primary_host, port) = {
                    let conf = read_config(&config_arc);
                    (conf.resolve_primary_host(), conf.port)
                };
                let pair_token = state.pairing.current_token();
                let pair_url = QrManager::pairing_url(&primary_host, port, &pair_token);
                win_ui::refresh_pairing_state();
                info!(
                    "Opening pairing portal: http://{}:{}/setup",
                    primary_host, port
                );
                NotificationManager::open_url(&pair_url);
            }
            TrayCommand::ShareFiles => {
                let state_clone = state.clone();
                let config_clone = config_arc.clone();
                tokio::spawn(async move {
                    let lang = read_config(&config_clone).language;
                    let strings = crate::i18n::t(lang);
                    let title = strings.tray_send_files.to_string();
                    let picked = tokio::task::spawn_blocking(move || pick_files_native(&title))
                        .await
                        .unwrap_or_default();
                    if picked.is_empty() {
                        return;
                    }
                    let added = state_clone.shared_files.add_files(picked);
                    if !added.is_empty() {
                        let msg = strings
                            .notif_files_shared_fmt
                            .replacen("{}", &added.len().to_string(), 1);
                        NotificationManager::notify_message(strings.ui_title, &msg);
                        win_ui::repaint();
                        win_ui::show_window();
                    }
                });
            }
            TrayCommand::ClearSharedFiles => {
                state.shared_files.clear();
                win_ui::repaint();
                info!("Cleared shared files list");
            }
            TrayCommand::OpenDownloads => {
                let dir = read_config(&config_arc).download_dir.clone();
                NotificationManager::open_directory(&dir);
            }
            TrayCommand::CopyToken => {
                let (token, lang) = {
                    let conf = read_config(&config_arc);
                    (conf.token.clone(), conf.language)
                };
                if let Err(e) = ClipboardManager::set_text(&token) {
                    error!("Failed to copy token: {}", e);
                } else {
                    let strings = crate::i18n::t(lang);
                    NotificationManager::notify_message(strings.ui_title, strings.token_copied);
                }
            }
            TrayCommand::RegenerateToken => {
                let lang = {
                    let mut conf = write_config(&config_arc);
                    conf.revoke_all_tokens();
                    let _ = conf.save();
                    conf.language
                };
                state.pairing.rotate();
                win_ui::refresh_pairing_state();
                let strings = crate::i18n::t(lang);
                NotificationManager::notify_message(strings.ui_title, strings.token_regenerated);
            }
            TrayCommand::ToggleAutostart => {
                let is_enabled = AutostartManager::is_enabled();
                if let Err(e) = AutostartManager::set_enabled(!is_enabled) {
                    error!("Failed to toggle autostart: {}", e);
                } else {
                    {
                        let mut conf = write_config(&config_arc);
                        conf.autostart = !is_enabled;
                        let _ = conf.save();
                    }
                    win_ui::update_language();
                }
            }
            TrayCommand::ReloadNetwork => {
                let addrs = read_config(&config_arc).resolve_bind_addrs();
                if let Err(e) = server_mgr.rebind(&addrs, router.clone()).await {
                    error!("Failed to reload network listeners: {}", e);
                }
                if let (Some(m), Some(ip)) = (mdns.as_mut(), pick_mdns_ip(&addrs))
                    && let Err(e) = m.refresh(&device_name, port, ip)
                {
                    warn!("Failed to refresh mDNS responder: {}", e);
                }
            }
            TrayCommand::CheckUpdate => {
                let config_for_update = config_arc.clone();
                tokio::spawn(async move {
                    let lang = read_config(&config_for_update).language;
                    AutoUpdater::check_and_update(true, lang).await;
                });
            }
            TrayCommand::Exit => {
                info!("Shutdown requested from tray. Exiting cleanly...");
                if let Some(m) = mdns.as_ref() {
                    m.stop();
                }
                server_mgr.shutdown().await;
                win_ui::close_window();
                release_single_instance_lock();
                break;
            }
        }
    }

    info!("DropBridge stopped.");
    Ok(())
}

fn pick_mdns_ip(addrs: &[std::net::SocketAddr]) -> Option<std::net::IpAddr> {
    addrs
        .iter()
        .map(|a| a.ip())
        .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .or_else(|| {
            AppConfig::resolve_lan_ips()
                .into_iter()
                .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
        })
}

/// Parses a NUL-separated UTF-16 buffer returned by Win32 `GetOpenFileNameW`.
pub fn parse_win32_file_buffer(buf: &[u16]) -> Vec<PathBuf> {
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0;
    for (idx, &ch) in buf.iter().enumerate() {
        if ch == 0 {
            if idx == start {
                break;
            }
            parts.push(String::from_utf16_lossy(&buf[start..idx]));
            start = idx + 1;
        }
    }

    match parts.len() {
        0 => Vec::new(),
        1 => vec![PathBuf::from(&parts[0])],
        _ => {
            let dir = PathBuf::from(&parts[0]);
            parts[1..].iter().map(|name| dir.join(name)).collect()
        }
    }
}

fn pick_files_native(title: &str) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
            OFN_NOCHANGEDIR, OPENFILENAMEW,
        };

        let mut file_buf = vec![0u16; 65536];
        let filter: Vec<u16> = "All Files (*.*)\0*.*\0\0".encode_utf16().collect();
        let title_wide: Vec<u16> = OsStr::new(title)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title_wide.as_ptr();
        ofn.Flags = OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok != 0 {
            parse_win32_file_buffer(&file_buf)
        } else {
            Vec::new()
        }
    }

    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--multiple",
                "--separator=\n",
                "--title",
                title,
            ])
            .output()
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(PathBuf::from)
                .collect();
        }

        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--getopenfilename", "--multiple", "--separate-output", "--title", title])
            .output()
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(PathBuf::from)
                .collect();
        }

        warn!("No native file picker available (zenity/kdialog not found)");
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::parse_win32_file_buffer;
    use std::path::PathBuf;

    #[test]
    fn test_parse_win32_file_buffer_single_and_multi() {
        let single: Vec<u16> = "C:\\Users\\test\\photo.jpg\0\0".encode_utf16().collect();
        assert_eq!(
            parse_win32_file_buffer(&single),
            vec![PathBuf::from("C:\\Users\\test\\photo.jpg")]
        );

        let multi: Vec<u16> = "C:\\Users\\test\0a.txt\0b.png\0\0".encode_utf16().collect();
        assert_eq!(
            parse_win32_file_buffer(&multi),
            vec![
                PathBuf::from("C:\\Users\\test\\a.txt"),
                PathBuf::from("C:\\Users\\test\\b.png"),
            ]
        );

        let empty: Vec<u16> = vec![0, 0];
        assert!(parse_win32_file_buffer(&empty).is_empty());
    }
}
