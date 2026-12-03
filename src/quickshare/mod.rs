use crate::config::{AppConfig, DEFAULT_QUICKSHARE_PORT, QuickShareVisibility};
use crate::server::ServerEvent;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{RwLock, broadcast, mpsc};
use tracing::info;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSharePeer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub port: String,
}

#[cfg(feature = "quickshare")]
mod native {
    use super::*;
    use crate::clipboard::ClipboardManager;
    use rqs_lib::channel::{ChannelAction, ChannelDirection, ChannelMessage, TransferType};
    use rqs_lib::{EndpointInfo, OutboundPayload, RQS, SendInfo, State, Visibility};
    use std::sync::Mutex;
    use tokio::sync::watch;
    use tracing::{debug, error, warn};

    enum QuickShareControl {
        StartDiscovery(broadcast::Sender<EndpointInfo>),
        StopDiscovery,
        Shutdown,
    }

    pub struct NativeQuickShare {
        visibility_sender: Arc<Mutex<watch::Sender<Visibility>>>,
        send_tx: mpsc::Sender<SendInfo>,
        control_tx: mpsc::Sender<QuickShareControl>,
    }

    impl NativeQuickShare {
        pub async fn start(
            config: Arc<RwLock<AppConfig>>,
            event_tx: broadcast::Sender<ServerEvent>,
        ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
            let (download_dir, initial_vis, preferred_port) = {
                let conf = config.read().await;
                (
                    conf.download_dir.clone(),
                    map_visibility(conf.quickshare_visibility),
                    conf.quickshare_port.unwrap_or(DEFAULT_QUICKSHARE_PORT),
                )
            };

            debug!(
                ?download_dir,
                ?initial_vis,
                preferred_port,
                "Initializing RQS instance"
            );
            let mut rqs = RQS::new(
                initial_vis,
                Some(preferred_port as u32),
                Some(download_dir.clone()),
            );
            let (send_tx, mut ble_rx) = match rqs.run().await {
                Ok(channels) => channels,
                Err(err) => {
                    warn!(
                        preferred_port,
                        error = %err,
                        "Failed to start Quick Share on preferred port; falling back to ephemeral port"
                    );
                    rqs = RQS::new(initial_vis, None, Some(download_dir.clone()));
                    rqs.run()
                        .await
                        .map_err(|e| format!("Failed to start Quick Share core: {}", e))?
                }
            };

            let visibility_sender = rqs.visibility_sender.clone();
            let message_sender = rqs.message_sender.clone();

            info!("Quick Share (Nearby Share) listener started");

            let mut msg_rx = message_sender.subscribe();
            let (control_tx, mut control_rx) = mpsc::channel::<QuickShareControl>(16);

            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        ctrl = control_rx.recv() => {
                            match ctrl {
                                Some(QuickShareControl::StartDiscovery(tx)) => {
                                    if let Err(e) = rqs.discovery(tx) {
                                        warn!("Failed to start Quick Share discovery: {}", e);
                                    }
                                }
                                Some(QuickShareControl::StopDiscovery) => {
                                    rqs.stop_discovery();
                                }
                                Some(QuickShareControl::Shutdown) | None => {
                                    info!("Stopping Quick Share listener...");
                                    rqs.stop().await;
                                    break;
                                }
                            }
                        }
                        ble = ble_rx.recv() => {
                            match ble {
                                Ok(()) => {
                                    debug!("Quick Share BLE nearby sharing advertisement detected");
                                }
                                Err(broadcast::error::RecvError::Lagged(n)) => {
                                    debug!("Quick Share BLE channel lagged by {} events", n);
                                }
                                Err(broadcast::error::RecvError::Closed) => {}
                            }
                        }
                        recv = msg_rx.recv() => {
                            match recv {
                                Ok(msg) => {
                                    handle_channel_message(
                                        msg,
                                        &message_sender,
                                        &config,
                                        &event_tx,
                                    ).await;
                                }
                                Err(broadcast::error::RecvError::Lagged(n)) => {
                                    warn!("Quick Share channel lagged by {} messages", n);
                                }
                                Err(broadcast::error::RecvError::Closed) => {
                                    break;
                                }
                            }
                        }
                    }
                }
            });

            Ok(Self {
                visibility_sender,
                send_tx,
                control_tx,
            })
        }

        pub fn set_visibility(&self, visibility: QuickShareVisibility) {
            let mapped = map_visibility(visibility);
            if let Ok(guard) = self.visibility_sender.lock() {
                guard.send_modify(|v| *v = mapped);
            }
        }

        pub async fn discover_peers(&self, duration: Duration) -> Result<Vec<QuickSharePeer>, String> {
            let (tx, mut rx) = broadcast::channel::<EndpointInfo>(32);
            self.control_tx
                .send(QuickShareControl::StartDiscovery(tx))
                .await
                .map_err(|_| "Quick Share listener is not running".to_string())?;

            let mut peers: HashMap<String, QuickSharePeer> = HashMap::new();
            let deadline = tokio::time::sleep(duration);
            tokio::pin!(deadline);

            loop {
                tokio::select! {
                    _ = &mut deadline => break,
                    evt = rx.recv() => {
                        match evt {
                            Ok(info) => {
                                if info.present == Some(true) {
                                    if let Some(peer) = peer_from_endpoint_info(&info) {
                                        peers.insert(peer.id.clone(), peer);
                                    }
                                } else {
                                    peers.remove(&info.id);
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }

            let _ = self.control_tx.send(QuickShareControl::StopDiscovery).await;

            let mut result: Vec<QuickSharePeer> = peers.into_values().collect();
            result.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
            Ok(result)
        }

        pub async fn send_files(
            &self,
            peer: &QuickSharePeer,
            files: Vec<PathBuf>,
        ) -> Result<(), String> {
            let file_strs: Vec<String> = files
                .into_iter()
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().to_string())
                .collect();

            if file_strs.is_empty() {
                return Err("No valid files selected to send".to_string());
            }

            let info = SendInfo {
                id: peer.id.clone(),
                name: peer.name.clone(),
                addr: format!("{}:{}", peer.ip, peer.port),
                ob: OutboundPayload::Files(file_strs),
            };

            self.send_tx
                .send(info)
                .await
                .map_err(|_| "Quick Share outbound channel is closed".to_string())
        }
    }

    pub(super) fn peer_from_endpoint_info(info: &EndpointInfo) -> Option<QuickSharePeer> {
        if info.present != Some(true) {
            return None;
        }
        let ip = info.ip.as_deref()?.trim();
        let port = info.port.as_deref()?.trim();
        if ip.is_empty() || port.is_empty() {
            return None;
        }
        let name = info
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Android device")
            .to_string();
        Some(QuickSharePeer {
            id: info.id.clone(),
            name,
            ip: ip.to_string(),
            port: port.to_string(),
        })
    }

    impl Drop for NativeQuickShare {
        fn drop(&mut self) {
            let _ = self.control_tx.try_send(QuickShareControl::Shutdown);
        }
    }

    fn map_visibility(vis: QuickShareVisibility) -> Visibility {
        match vis {
            QuickShareVisibility::Visible => Visibility::Visible,
            QuickShareVisibility::Invisible => Visibility::Invisible,
        }
    }

    async fn handle_channel_message(
        msg: ChannelMessage,
        message_sender: &broadcast::Sender<ChannelMessage>,
        config: &Arc<RwLock<AppConfig>>,
        event_tx: &broadcast::Sender<ServerEvent>,
    ) {
        debug!(
            id = %msg.id,
            direction = ?msg.direction,
            rtype = ?msg.rtype,
            state = ?msg.state,
            "Quick Share channel message"
        );

        if msg.direction != ChannelDirection::LibToFront {
            return;
        }

        let Some(state) = msg.state else {
            return;
        };

        if msg.rtype == Some(TransferType::Outbound) {
            match state {
                State::WaitingForUserConsent => {
                    info!(id = %msg.id, "Quick Share outbound transfer waiting for remote acceptance");
                }
                State::Finished => {
                    info!(id = %msg.id, "Quick Share outbound transfer finished");
                }
                State::Rejected | State::Cancelled | State::Disconnected => {
                    info!(id = %msg.id, state = ?state, "Quick Share outbound transfer ended");
                }
                _ => {
                    debug!(id = %msg.id, state = ?state, "Quick Share outbound state transition");
                }
            }
            return;
        }

        if msg.rtype != Some(TransferType::Inbound) {
            return;
        }

        match state {
            State::WaitingForUserConsent => {
                let auto_accept = {
                    let conf = config.read().await;
                    conf.quickshare_auto_accept
                };

                let sender_name = msg
                    .meta
                    .as_ref()
                    .and_then(|m| m.source.as_ref())
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Android device".to_string());
                let pin = msg
                    .meta
                    .as_ref()
                    .and_then(|m| m.pin_code.clone())
                    .unwrap_or_else(|| "----".to_string());

                debug!(
                    id = %msg.id,
                    sender = %sender_name,
                    auto_accept,
                    meta = ?msg.meta,
                    "Quick Share waiting for user consent"
                );

                let accepted = if auto_accept {
                    true
                } else {
                    prompt_user_consent(sender_name, pin).await
                };

                debug!(id = %msg.id, accepted, "Quick Share consent decision");

                let action = if accepted {
                    ChannelAction::AcceptTransfer
                } else {
                    ChannelAction::RejectTransfer
                };

                if let Err(e) = message_sender.send(ChannelMessage {
                    id: msg.id.clone(),
                    direction: ChannelDirection::FrontToLib,
                    action: Some(action),
                    rtype: None,
                    state: None,
                    meta: None,
                }) {
                    warn!(id = %msg.id, error = %e, "Failed to send Quick Share consent response");
                }
            }
            State::Finished => {
                let Some(meta) = msg.meta else {
                    return;
                };

                let (download_dir, clipboard_sync) = {
                    let conf = config.read().await;
                    (conf.download_dir.clone(), conf.clipboard_sync)
                };

                if let Some(files) = meta.files {
                    for raw_name in files {
                        let path = resolve_received_file_path(&download_dir, &raw_name);
                        let filename = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| raw_name.clone());
                        let size_bytes = tokio::fs::metadata(&path)
                            .await
                            .map(|m| m.len())
                            .unwrap_or(meta.total_bytes);

                        info!("Quick Share file received: {} ({} bytes)", filename, size_bytes);
                        let _ = event_tx.send(ServerEvent::FileReceived {
                            filename,
                            path,
                            size_bytes,
                        });
                    }
                }

                if let Some(text) = meta.text_payload {
                    if clipboard_sync {
                        if let Err(e) = ClipboardManager::set_text(&text) {
                            error!("Failed to copy Quick Share text to clipboard: {}", e);
                        } else {
                            let summary = build_clipboard_summary(&text);
                            let _ = event_tx.send(ServerEvent::ClipboardReceived {
                                content_type: "text".to_string(),
                                summary,
                            });
                        }
                    }
                }
            }
            State::Rejected | State::Cancelled | State::Disconnected => {
                info!("Quick Share transfer {} ended with state: {:?}", msg.id, state);
                debug!(id = %msg.id, meta = ?msg.meta, "Quick Share ended transfer metadata");
            }
            _ => {
                debug!(id = %msg.id, state = ?state, meta = ?msg.meta, "Quick Share state transition");
            }
        }
    }

    async fn prompt_user_consent(sender_name: String, pin: String) -> bool {
        tokio::task::spawn_blocking(move || {
            let prompt = format!(
                "Accept Quick Share transfer from '{}'?\nPIN: {}",
                sender_name, pin
            );

            #[cfg(windows)]
            {
                use std::ffi::OsStr;
                use std::os::windows::ffi::OsStrExt;
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    IDYES, MB_ICONQUESTION, MB_SYSTEMMODAL, MB_YESNO, MessageBoxW,
                };

                let title_wide: Vec<u16> = OsStr::new("DropBridge Quick Share")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let text_wide: Vec<u16> = OsStr::new(&prompt)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();

                let res = unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        text_wide.as_ptr(),
                        title_wide.as_ptr(),
                        MB_YESNO | MB_ICONQUESTION | MB_SYSTEMMODAL,
                    )
                };
                return res == IDYES;
            }

            #[cfg(not(windows))]
            {
                match std::process::Command::new("zenity")
                    .args(["--question", "--title=DropBridge Quick Share", "--text", &prompt])
                    .status()
                {
                    Ok(status) => {
                        debug!("zenity consent prompt exited with: {}", status);
                        return status.success();
                    }
                    Err(e) => {
                        debug!("zenity unavailable or failed to launch: {}", e);
                    }
                }
                match std::process::Command::new("kdialog")
                    .args(["--title", "DropBridge Quick Share", "--yesno", &prompt])
                    .status()
                {
                    Ok(status) => {
                        debug!("kdialog consent prompt exited with: {}", status);
                        return status.success();
                    }
                    Err(e) => {
                        debug!("kdialog unavailable or failed to launch: {}", e);
                    }
                }
                warn!("Neither zenity nor kdialog found for Quick Share consent prompt; rejecting transfer");
                false
            }
        })
        .await
        .unwrap_or(false)
    }
}

pub struct QuickShareManager {
    #[cfg(feature = "quickshare")]
    inner: native::NativeQuickShare,
}

impl QuickShareManager {
    pub async fn start(
        config: Arc<RwLock<AppConfig>>,
        event_tx: broadcast::Sender<ServerEvent>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        #[cfg(feature = "quickshare")]
        {
            let inner = native::NativeQuickShare::start(config, event_tx).await?;
            Ok(Self { inner })
        }

        #[cfg(not(feature = "quickshare"))]
        {
            let _ = (config, event_tx);
            info!("Quick Share native backend is disabled (feature 'quickshare' not enabled)");
            Ok(Self {})
        }
    }

    pub fn set_visibility(&self, visibility: QuickShareVisibility) {
        #[cfg(feature = "quickshare")]
        {
            self.inner.set_visibility(visibility);
        }

        #[cfg(not(feature = "quickshare"))]
        {
            let _ = visibility;
        }
    }

    pub async fn discover_peers(&self, duration: Duration) -> Result<Vec<QuickSharePeer>, String> {
        #[cfg(feature = "quickshare")]
        {
            self.inner.discover_peers(duration).await
        }

        #[cfg(not(feature = "quickshare"))]
        {
            let _ = duration;
            Err("Quick Share is not enabled in this build".to_string())
        }
    }

    pub async fn send_files(
        &self,
        peer: &QuickSharePeer,
        files: Vec<PathBuf>,
    ) -> Result<(), String> {
        #[cfg(feature = "quickshare")]
        {
            self.inner.send_files(peer, files).await
        }

        #[cfg(not(feature = "quickshare"))]
        {
            let _ = (peer, files);
            Err("Quick Share is not enabled in this build".to_string())
        }
    }

    pub fn is_supported() -> bool {
        cfg!(feature = "quickshare")
    }
}

/// Resolves the path of a received Quick Share file inside `download_dir`
pub fn resolve_received_file_path(download_dir: &Path, raw_name: &str) -> PathBuf {
    let candidate = Path::new(raw_name);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        let safe = sanitize_filename::sanitize(raw_name);
        if safe.is_empty() {
            download_dir.join("received_file")
        } else {
            download_dir.join(safe)
        }
    }
}

/// Builds a short single-line summary for clipboard notifications
pub fn build_clipboard_summary(text: &str) -> String {
    let trimmed = text.trim().replace('\n', " ");
    if trimmed.chars().count() > 60 {
        let truncated: String = trimmed.chars().take(57).collect();
        format!("{}...", truncated)
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_received_file_path_sanitizes_relative() {
        let dir = Path::new("/tmp/downloads");
        let resolved = resolve_received_file_path(dir, "../evil/photo.jpg");
        assert_eq!(resolved.parent(), Some(dir));
        let fname = resolved.file_name().unwrap().to_string_lossy();
        assert!(!fname.contains('/'));
        assert!(fname.ends_with("photo.jpg"));
    }

    #[test]
    fn test_build_clipboard_summary_truncates_long_text() {
        let long = "a".repeat(100);
        let summary = build_clipboard_summary(&long);
        assert_eq!(summary.chars().count(), 60);
        assert!(summary.ends_with("..."));
    }

    #[cfg(feature = "quickshare")]
    #[test]
    fn test_peer_from_endpoint_info_filters_incomplete_and_absent() {
        use rqs_lib::{DeviceType, EndpointInfo};

        let valid = EndpointInfo {
            fullname: "abc._FC9F5ED42C8A._tcp.local.".to_string(),
            id: "192.168.1.42:40123".to_string(),
            name: Some("  Xiaomi 11 Lite  ".to_string()),
            ip: Some("192.168.1.42".to_string()),
            port: Some("40123".to_string()),
            rtype: Some(DeviceType::Phone),
            present: Some(true),
        };
        let peer = native::peer_from_endpoint_info(&valid).unwrap();
        assert_eq!(
            peer,
            QuickSharePeer {
                id: "192.168.1.42:40123".to_string(),
                name: "Xiaomi 11 Lite".to_string(),
                ip: "192.168.1.42".to_string(),
                port: "40123".to_string(),
            }
        );

        let absent = EndpointInfo {
            present: Some(false),
            ..valid.clone()
        };
        assert!(native::peer_from_endpoint_info(&absent).is_none());

        let missing_port = EndpointInfo {
            port: Some("   ".to_string()),
            ..valid
        };
        assert!(native::peer_from_endpoint_info(&missing_port).is_none());
    }
}
