#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod autostart;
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
use server::{AppState, ServerEvent, create_router};
use std::net::SocketAddr;
use tokio::sync::mpsc;
use tracing::{error, info};
use tray::{TrayCommand, TrayManager};
use ui::win_ui;
use updater::AutoUpdater;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Initialize tracing subscriber for logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "drop_bridge=info,tower_http=info".into()),
        )
        .init();

    info!("Starting DropBridge v{}...", env!("CARGO_PKG_VERSION"));

    // Clean up residual binaries from previous hot-swap updates
    AutoUpdater::cleanup_old_binaries();
    AutoUpdater::record_activity();

    // Load or initialize persistent configuration
    let config = AppConfig::load_or_create()?;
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
    let router = create_router(state.clone());

    // Spawn server background task (retry briefly on AddrInUse during auto-update restart)
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let mut attempts = 0;
    let listener = loop {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => break l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempts < 10 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            Err(e) => return Err(e.into()),
        }
    };
    info!("HTTP Server listening on http://0.0.0.0:{}", port);

    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, router).await {
            error!("Server error: {}", e);
        }
    });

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
            }
        }
    });

    // Start auto-updater background checker
    AutoUpdater::spawn_background_checker(state.config.clone());

    // Start Android Quick Share (Nearby Share) backend if enabled and supported
    let mut quickshare_mgr = if config.quickshare_enabled && QuickShareManager::is_supported() {
        match QuickShareManager::start(state.config.clone(), state.event_tx.clone()).await {
            Ok(mgr) => Some(mgr),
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

    let start_minimized = should_start_in_tray(std::env::args());

    // Start Native UI Window thread (starts visible unless launched with --minimized)
    win_ui::start_ui_thread(config_arc.clone(), start_minimized);

    // Set up System Tray & command channel
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<TrayCommand>(32);
    let _tray_thread = TrayManager::spawn_tray(config_arc.clone(), cmd_tx);

    info!("DropBridge is active in system tray. Zero-config ready!");

    // Main event loop handling system tray commands
    while let Some(cmd) = cmd_rx.recv().await {
        if !matches!(cmd, TrayCommand::Exit) {
            AutoUpdater::record_activity();
        }
        match cmd {
            TrayCommand::PairDevice => {
                let conf = config_arc.read().await;
                let pair_url = QrManager::pairing_url("localhost", conf.port, &conf.token);
                info!("Opening pairing portal: {}", pair_url);
                NotificationManager::open_directory(&std::path::PathBuf::from(&pair_url));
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
                            Ok(mgr) => quickshare_mgr = Some(mgr),
                            Err(e) => error!("Failed to start Quick Share backend: {}", e),
                        }
                    }
                } else if let Some(mgr) = &quickshare_mgr {
                    mgr.set_visibility(QuickShareVisibility::Invisible);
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
                win_ui::close_window();
                break;
            }
        }
    }

    info!("DropBridge stopped.");
    Ok(())
}

fn should_start_in_tray<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .skip(1)
        .any(|arg| matches!(arg.as_ref(), "--tray" | "--minimized"))
}

#[cfg(test)]
mod tests {
    use super::should_start_in_tray;

    #[test]
    fn test_should_start_in_tray_flags() {
        assert!(!should_start_in_tray(["drop-bridge"]));
        assert!(should_start_in_tray(["drop-bridge", "--tray"]));
        assert!(should_start_in_tray(["drop-bridge", "--minimized"]));
    }
}
