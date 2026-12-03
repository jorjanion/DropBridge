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
pub mod quickshare;
pub mod server;
pub mod tray;
pub mod ui;
pub mod updater;

use autostart::AutostartManager;
use clipboard::ClipboardManager;
use config::{AppConfig, QuickShareVisibility};
use mdns::MdnsResponder;
use notification::NotificationManager;
use qr::QrManager;
use quickshare::QuickShareManager;
use server::{AppState, HttpServerManager, ServerEvent, create_router};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{error, info, warn};
use tray::{TrayCommand, TrayManager};
use ui::win_ui;
use updater::AutoUpdater;

#[tokio::main]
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

    // Initialize tracing subscriber for logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "drop_bridge=info,tower_http=info,rqs_lib=info".into()),
        )
        .init();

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
    let _mdns = match MdnsResponder::start(&device_name, port) {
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
    let (state, mut event_rx) = AppState::new(config.clone());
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
        while let Ok(event) = event_rx.recv().await {
            AutoUpdater::record_activity();
            let conf = config_events.read().await;
            match event {
                ServerEvent::FileReceived {
                    filename,
                    path,
                    size_bytes,
                } => {
                    if conf.play_sound {
                        NotificationManager::play_chime();
                    }
                    if conf.notifications_enabled {
                        NotificationManager::notify_file_received(
                            &filename,
                            &path,
                            size_bytes,
                            conf.language,
                        );
                    }
                    if conf.open_folder_on_receive {
                        NotificationManager::open_directory(&conf.download_dir);
                    }
                }
                ServerEvent::ClipboardReceived {
                    content_type,
                    summary,
                } => {
                    if conf.play_sound {
                        NotificationManager::play_chime();
                    }
                    if conf.notifications_enabled {
                        NotificationManager::notify_clipboard(
                            &content_type,
                            &summary,
                            conf.language,
                        );
                    }
                }
                ServerEvent::PairingTokenConsumed => {
                    drop(conf);
                    win_ui::refresh_pairing_state();
                }
            }
        }
    });

    // Start auto-updater background checker
    AutoUpdater::spawn_background_checker(state.config.clone());

    // Start Android Quick Share (Nearby Share) backend if enabled and supported
    let mut quickshare_mgr: Option<Arc<QuickShareManager>> =
        if config.quickshare_enabled && QuickShareManager::is_supported() {
            match QuickShareManager::start(state.config.clone(), state.event_tx.clone()).await {
                Ok(mgr) => Some(Arc::new(mgr)),
                Err(e) => {
                    error!("Failed to start Quick Share backend: {}", e);
                    None
                }
            }
        } else {
            None
        };

    let config_arc = state.config.clone();

    // Sync autostart command if enabled (ensures --minimized flag is present)
    if AutostartManager::is_enabled() {
        let _ = AutostartManager::set_enabled(true);
    }

    // Start Native UI Window thread (starts visible unless launched with --tray / --minimized)
    win_ui::start_ui_thread(
        config_arc.clone(),
        state.pairing.clone(),
        cli_args.start_in_tray,
    );

    // Set up System Tray & command channel
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<TrayCommand>(32);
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

    // Main event loop handling system tray commands
    while let Some(cmd) = cmd_rx.recv().await {
        if !matches!(cmd, TrayCommand::Exit) {
            AutoUpdater::record_activity();
        }
        match cmd {
            TrayCommand::PairDevice => {
                let (primary_host, port) = {
                    let conf = config_arc.read().await;
                    (conf.resolve_primary_host(), conf.port)
                };
                let pair_token = state.pairing.current_token();
                let pair_url = QrManager::pairing_url(&primary_host, port, &pair_token);
                win_ui::refresh_pairing_state();
                info!(
                    "Opening pairing portal: http://{}:{}/setup",
                    primary_host, port
                );
                NotificationManager::open_directory(&std::path::PathBuf::from(&pair_url));
            }
            TrayCommand::ShareFiles => {
                let state_clone = state.clone();
                let config_clone = config_arc.clone();
                tokio::spawn(async move {
                    let lang = config_clone.read().await.language;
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
                        win_ui::show_window();
                    }
                });
            }
            TrayCommand::SendViaQuickShare => {
                let state_clone = state.clone();
                let config_clone = config_arc.clone();
                let qs_opt = quickshare_mgr.clone();
                tokio::spawn(async move {
                    let lang = config_clone.read().await.language;
                    let strings = crate::i18n::t(lang);
                    let title = strings.tray_send_quickshare.to_string();
                    let picked = tokio::task::spawn_blocking(move || pick_files_native(&title))
                        .await
                        .unwrap_or_default();
                    if picked.is_empty() {
                        return;
                    }
                    // Also expose in web share store as a zero-friction fallback
                    let added = state_clone.shared_files.add_files(picked.clone());
                    if added.is_empty() {
                        return;
                    }

                    let Some(qs) = qs_opt else {
                        NotificationManager::notify_message(
                            strings.ui_title,
                            strings.notif_quickshare_none_found,
                        );
                        win_ui::show_window();
                        return;
                    };

                    NotificationManager::notify_message(
                        strings.ui_title,
                        strings.notif_quickshare_searching,
                    );
                    match qs.discover_peers(std::time::Duration::from_secs(6)).await {
                        Ok(peers) if !peers.is_empty() => {
                            let peer = &peers[0];
                            match qs.send_files(peer, picked).await {
                                Ok(()) => {
                                    let msg = strings
                                        .notif_quickshare_sent_fmt
                                        .replacen("{}", &added.len().to_string(), 1)
                                        .replacen("{}", &peer.name, 1);
                                    NotificationManager::notify_message(strings.ui_title, &msg);
                                }
                                Err(e) => {
                                    warn!("Failed to send files via Quick Share: {}", e);
                                    NotificationManager::notify_message(
                                        strings.ui_title,
                                        strings.notif_quickshare_none_found,
                                    );
                                }
                            }
                        }
                        Ok(_) => {
                            NotificationManager::notify_message(
                                strings.ui_title,
                                strings.notif_quickshare_none_found,
                            );
                            win_ui::show_window();
                        }
                        Err(e) => {
                            warn!("Quick Share discovery failed: {}", e);
                            NotificationManager::notify_message(
                                strings.ui_title,
                                strings.notif_quickshare_none_found,
                            );
                        }
                    }
                });
            }
            TrayCommand::ClearSharedFiles => {
                state.shared_files.clear();
                info!("Cleared shared files list");
            }
            TrayCommand::OpenDownloads => {
                let conf = config_arc.read().await;
                NotificationManager::open_directory(&conf.download_dir);
            }
            TrayCommand::CopyToken => {
                let conf = config_arc.read().await;
                if let Err(e) = ClipboardManager::set_text(&conf.token) {
                    error!("Failed to copy token: {}", e);
                } else {
                    let strings = crate::i18n::t(conf.language);
                    NotificationManager::notify_message(strings.ui_title, strings.token_copied);
                }
            }
            TrayCommand::RegenerateToken => {
                let lang = {
                    let mut conf = config_arc.write().await;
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
                    let mut conf = config_arc.write().await;
                    conf.autostart = !is_enabled;
                    let _ = conf.save();
                }
            }
            TrayCommand::ToggleQuickShare(enabled) => {
                if enabled {
                    if let Some(mgr) = &quickshare_mgr {
                        mgr.set_visibility(QuickShareVisibility::Visible);
                    } else if QuickShareManager::is_supported() {
                        match QuickShareManager::start(config_arc.clone(), state.event_tx.clone()).await {
                            Ok(mgr) => quickshare_mgr = Some(Arc::new(mgr)),
                            Err(e) => error!("Failed to start Quick Share backend: {}", e),
                        }
                    }
                } else if let Some(mgr) = &quickshare_mgr {
                    mgr.set_visibility(QuickShareVisibility::Invisible);
                }
            }
            TrayCommand::ReloadNetwork => {
                let addrs = {
                    let conf = config_arc.read().await;
                    conf.resolve_bind_addrs()
                };
                if let Err(e) = server_mgr.rebind(&addrs, router.clone()).await {
                    error!("Failed to reload network listeners: {}", e);
                }
            }
            TrayCommand::CheckUpdate => {
                let config_for_update = config_arc.clone();
                tokio::spawn(async move {
                    let conf = config_for_update.read().await;
                    let lang = conf.language;
                    drop(conf);
                    AutoUpdater::check_and_update(true, lang).await;
                });
            }
            TrayCommand::Exit => {
                info!("Shutdown requested from tray. Exiting cleanly...");
                server_mgr.shutdown().await;
                win_ui::close_window();
                break;
            }
        }
    }

    info!("DropBridge stopped.");
    Ok(())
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
