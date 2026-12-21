pub mod middleware;
pub mod routes_clipboard;
pub mod routes_ping;
pub mod routes_setup;
pub mod routes_share;
pub mod routes_upload;

use crate::auth::{AuthRateLimiter, PairingManager};
use crate::config::{AppConfig, SharedConfig};
use crate::mdns::{MdnsResponder, PeerList};
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{HeaderValue, Request, header},
    middleware::{Next, from_fn, from_fn_with_state},
    response::Response,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};

#[derive(Clone, Debug)]
pub enum ServerEvent {
    FileReceived {
        filename: String,
        path: PathBuf,
        size_bytes: u64,
    },
    ClipboardReceived {
        content_type: String,
        summary: String,
    },
    PairingTokenConsumed,
}

#[derive(Clone)]
pub struct AppState {
    pub config: SharedConfig,
    pub pairing: Arc<PairingManager>,
    pub pair_rate_limiter: Arc<AuthRateLimiter>,
    pub api_rate_limiter: Arc<AuthRateLimiter>,
    pub shared_files: Arc<routes_share::ShareStore>,
    pub peers: PeerList,
    pub event_tx: broadcast::Sender<ServerEvent>,
}

impl AppState {
    pub fn new(config: AppConfig) -> (Self, broadcast::Receiver<ServerEvent>) {
        Self::with_pairing(config, PairingManager::new())
    }

    pub fn with_pairing(
        config: AppConfig,
        pairing: PairingManager,
    ) -> (Self, broadcast::Receiver<ServerEvent>) {
        Self::with_pairing_and_peers(config, pairing, MdnsResponder::empty_peers())
    }

    pub fn with_pairing_and_peers(
        config: AppConfig,
        pairing: PairingManager,
        peers: PeerList,
    ) -> (Self, broadcast::Receiver<ServerEvent>) {
        let (tx, rx) = broadcast::channel(100);
        let state = Self {
            config: Arc::new(RwLock::new(config)),
            pairing: Arc::new(pairing),
            pair_rate_limiter: Arc::new(AuthRateLimiter::new()),
            api_rate_limiter: Arc::new(AuthRateLimiter::with_limits(
                30,
                std::time::Duration::from_secs(60),
            )),
            shared_files: Arc::new(routes_share::ShareStore::new()),
            peers,
            event_tx: tx,
        };
        (state, rx)
    }
}

async fn list_peers_handler(State(state): State<AppState>) -> Json<Value> {
    let peers = state
        .peers
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Json(json!({
        "status": "success",
        "peers": peers
    }))
}

async fn auth_verify_handler() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "authenticated": true
    }))
}

async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

pub fn create_router(state: AppState) -> Router {
    // Public routes (no auth required)
    let public_routes = Router::new()
        .route("/", get(routes_setup::root_redirect_handler))
        .route("/api/v1/ping", get(routes_ping::ping_handler))
        .route("/setup", get(routes_setup::setup_page_handler))
        .route("/setup.css", get(routes_setup::setup_css_handler))
        .route("/setup.js", get(routes_setup::setup_js_handler))
        .route("/api/v1/pair/redeem", post(routes_setup::redeem_pairing_handler))
        .route(
            "/api/v1/shared/download/{ticket}",
            get(routes_share::download_by_ticket_handler),
        );

    // Protected API routes (Bearer token required)
    let protected_routes = Router::new()
        .route("/api/v1/auth/verify", get(auth_verify_handler))
        .route(
            "/api/v1/upload",
            post(routes_upload::upload_handler).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/v1/clipboard",
            post(routes_clipboard::set_clipboard_handler)
                .get(routes_clipboard::get_clipboard_handler),
        )
        .route("/api/v1/shared", get(routes_share::list_shared_files_handler))
        .route(
            "/api/v1/shared/{id}",
            axum::routing::delete(routes_share::remove_shared_file_handler),
        )
        .route(
            "/api/v1/shared/{id}/ticket",
            post(routes_share::create_download_ticket_handler),
        )
        .route("/api/v1/peers", get(list_peers_handler))
        .route_layer(from_fn(
            |req: Request<Body>, next: Next| async move {
                crate::updater::AutoUpdater::record_activity();
                next.run(req).await
            },
        ))
        .route_layer(from_fn_with_state(
            state.clone(),
            middleware::auth_middleware,
        ));

    Router::new()
        .merge(public_routes)
        .merge(protected_routes)
        .layer(from_fn(security_headers_middleware))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

struct ActiveListener {
    addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
    handle: JoinHandle<()>,
}

/// Manages one or more HTTP server listeners and supports clean shutdown, rebinding, and live reconciliation.
pub struct HttpServerManager {
    listeners: Vec<ActiveListener>,
}

impl HttpServerManager {
    fn normalize_addrs(addrs: &[SocketAddr]) -> Vec<SocketAddr> {
        let mut normalized = Vec::new();
        for &addr in addrs {
            if addr.ip().is_unspecified() {
                normalized.clear();
                normalized.push(addr);
                break;
            }
            if !normalized.contains(&addr) {
                normalized.push(addr);
            }
        }
        normalized
    }

    async fn bind_single_listener(
        addr: SocketAddr,
        router: Router,
    ) -> Result<ActiveListener, std::io::Error> {
        let mut attempts = 0;
        let listener = loop {
            match tokio::net::TcpListener::bind(addr).await {
                Ok(l) => break l,
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempts < 10 => {
                    attempts += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                Err(e) => return Err(e),
            }
        };

        let local_addr = listener.local_addr()?;
        info!("HTTP Server listening on http://{}", local_addr);

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let handle = tokio::spawn(async move {
            let serve_fut = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                while !*shutdown_rx.borrow_and_update() {
                    if shutdown_rx.changed().await.is_err() {
                        break;
                    }
                }
            });
            if let Err(e) = serve_fut.await {
                error!("Server error on {}: {}", local_addr, e);
            }
        });

        Ok(ActiveListener {
            addr: local_addr,
            shutdown_tx,
            handle,
        })
    }

    async fn stop_listener(listener: ActiveListener) {
        let _ = listener.shutdown_tx.send(true);
        let abort_handle = listener.handle.abort_handle();
        if tokio::time::timeout(std::time::Duration::from_secs(2), listener.handle)
            .await
            .is_err()
        {
            abort_handle.abort();
        }
    }

    /// Binds one TCP listener per unique socket address and serves the router across all of them.
    pub async fn start(
        addrs: &[SocketAddr],
        router: Router,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let normalized = Self::normalize_addrs(addrs);
        let mut listeners = Vec::new();
        let mut last_err: Option<Box<dyn std::error::Error + Send + Sync>> = None;

        for addr in normalized {
            match Self::bind_single_listener(addr, router.clone()).await {
                Ok(active) => listeners.push(active),
                Err(e) => {
                    warn!("Failed to bind HTTP server on {}: {}", addr, e);
                    last_err = Some(e.into());
                }
            }
        }

        if listeners.is_empty() {
            let port = addrs.first().map(|a| a.port()).unwrap_or(crate::config::DEFAULT_PORT);
            for fallback_ip in AppConfig::resolve_lan_ips() {
                let fallback_addr = SocketAddr::new(fallback_ip, port);
                if let Ok(active) = Self::bind_single_listener(fallback_addr, router.clone()).await {
                    listeners.push(active);
                    break;
                }
            }
        }

        if listeners.is_empty() {
            let port = addrs.first().map(|a| a.port()).unwrap_or(crate::config::DEFAULT_PORT);
            let localhost = SocketAddr::from(([127, 0, 0, 1], port));
            match Self::bind_single_listener(localhost, router).await {
                Ok(active) => listeners.push(active),
                Err(e) => {
                    return Err(last_err.unwrap_or_else(|| e.into()));
                }
            }
        }

        Ok(Self { listeners })
    }

    pub fn bound_addrs(&self) -> Vec<SocketAddr> {
        self.listeners.iter().map(|l| l.addr).collect()
    }

    /// Reconciles active listeners against `desired_addrs` without dropping unchanged sockets.
    /// Returns `true` if the set of bound addresses changed.
    pub async fn reconcile(&mut self, desired_addrs: &[SocketAddr], router: Router) -> bool {
        let desired = Self::normalize_addrs(desired_addrs);
        let current = self.bound_addrs();

        if current.len() == desired.len() && desired.iter().all(|a| current.contains(a)) {
            return false;
        }

        let mut changed = false;

        // 1. Bind any newly added addresses first
        for &addr in &desired {
            if !self.listeners.iter().any(|l| l.addr == addr) {
                match Self::bind_single_listener(addr, router.clone()).await {
                    Ok(active) => {
                        self.listeners.push(active);
                        changed = true;
                    }
                    Err(e) => {
                        warn!("Skipping unavailable bind address {}: {}", addr, e);
                    }
                }
            }
        }

        // 2. Remove listeners no longer in `desired`, keeping at least one active listener
        let mut to_stop = Vec::new();
        let mut kept = Vec::with_capacity(self.listeners.len());
        let existing = std::mem::take(&mut self.listeners);
        for listener in existing {
            if desired.contains(&listener.addr) {
                kept.push(listener);
            } else {
                to_stop.push(listener);
            }
        }

        if kept.is_empty() && !to_stop.is_empty() {
            // Do not leave the server with zero listeners
            self.listeners = to_stop;
        } else {
            self.listeners = kept;
            if !to_stop.is_empty() {
                changed = true;
                for listener in to_stop {
                    info!("Stopping listener on http://{}", listener.addr);
                    Self::stop_listener(listener).await;
                }
            }
        }

        changed
    }

    /// Gracefully stops all active HTTP listeners.
    pub async fn shutdown(&mut self) {
        let listeners = std::mem::take(&mut self.listeners);
        for listener in listeners {
            Self::stop_listener(listener).await;
        }
    }

    /// Stops current listeners and binds a new set of socket addresses.
    pub async fn rebind(
        &mut self,
        addrs: &[SocketAddr],
        router: Router,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.shutdown().await;
        let next = Self::start(addrs, router).await?;
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn test_config() -> AppConfig {
        AppConfig {
            device_name: "TestPC".to_string(),
            port: 0,
            token: "secret123".to_string(),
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
        }
    }

    async fn send_ping(addr: SocketAddr) -> String {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(b"GET /api/v1/ping HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).await.unwrap();
        buf
    }

    #[tokio::test]
    async fn test_http_server_manager_start_and_rebind() {
        let (state, _rx) = AppState::new(test_config());
        let router = create_router(state);

        let initial_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let mut mgr = HttpServerManager::start(&[initial_addr], router.clone())
            .await
            .unwrap();
        assert_eq!(mgr.bound_addrs().len(), 1);
        let first_bound = mgr.bound_addrs()[0];

        let resp = send_ping(first_bound).await;
        assert!(resp.starts_with("HTTP/1.1 200 OK"));

        mgr.rebind(&[SocketAddr::from(([127, 0, 0, 1], 0))], router)
            .await
            .unwrap();
        assert_eq!(mgr.bound_addrs().len(), 1);
        let second_bound = mgr.bound_addrs()[0];

        let resp2 = send_ping(second_bound).await;
        assert!(resp2.starts_with("HTTP/1.1 200 OK"));
        assert!(tokio::net::TcpStream::connect(first_bound).await.is_err());

        mgr.shutdown().await;
        assert!(mgr.bound_addrs().is_empty());
        assert!(tokio::net::TcpStream::connect(second_bound).await.is_err());
    }

    #[tokio::test]
    async fn test_http_server_manager_multiple_sockets_simultaneously() {
        let (state, _rx) = AppState::new(test_config());
        let router = create_router(state);

        let addrs = [
            SocketAddr::from(([127, 0, 0, 1], 0)),
            SocketAddr::from(([127, 0, 0, 2], 0)),
        ];
        let mut mgr = HttpServerManager::start(&addrs, router).await.unwrap();
        assert_eq!(mgr.bound_addrs().len(), 2);

        let addr1 = mgr.bound_addrs()[0];
        let addr2 = mgr.bound_addrs()[1];
        assert_ne!(addr1, addr2);

        let (resp1, resp2) = tokio::join!(send_ping(addr1), send_ping(addr2));
        assert!(resp1.starts_with("HTTP/1.1 200 OK"));
        assert!(resp2.starts_with("HTTP/1.1 200 OK"));

        mgr.shutdown().await;
        assert!(mgr.bound_addrs().is_empty());
        assert!(tokio::net::TcpStream::connect(addr1).await.is_err());
        assert!(tokio::net::TcpStream::connect(addr2).await.is_err());
    }

    #[tokio::test]
    async fn test_http_server_manager_reconcile_adds_and_removes_without_dropping_unchanged() {
        let (state, _rx) = AppState::new(test_config());
        let router = create_router(state);

        let mut mgr = HttpServerManager::start(&[SocketAddr::from(([127, 0, 0, 1], 0))], router.clone())
            .await
            .unwrap();
        let addr1 = mgr.bound_addrs()[0];

        // No-op reconcile returns false
        assert!(!mgr.reconcile(&[addr1], router.clone()).await);

        // Bind a second ephemeral address to find a free port on 127.0.0.2, then release it
        let temp_listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 2], 0)))
            .await
            .unwrap();
        let addr2 = temp_listener.local_addr().unwrap();
        drop(temp_listener);

        assert!(mgr.reconcile(&[addr1, addr2], router.clone()).await);
        assert_eq!(mgr.bound_addrs().len(), 2);
        assert!(send_ping(addr1).await.starts_with("HTTP/1.1 200 OK"));
        assert!(send_ping(addr2).await.starts_with("HTTP/1.1 200 OK"));

        // Remove addr1 while keeping addr2
        assert!(mgr.reconcile(&[addr2], router).await);
        assert_eq!(mgr.bound_addrs(), vec![addr2]);
        assert!(tokio::net::TcpStream::connect(addr1).await.is_err());
        assert!(send_ping(addr2).await.starts_with("HTTP/1.1 200 OK"));

        mgr.shutdown().await;
    }

    #[tokio::test]
    async fn test_unauthenticated_token_endpoints_are_removed_and_security_headers_present() {
        use axum::http::StatusCode;
        use tower::ServiceExt;

        let (state, _rx) = AppState::new(test_config());
        let app = create_router(state);

        for removed in ["/setup/pair-url", "/setup/qr.png"] {
            let resp = app
                .clone()
                .oneshot(Request::builder().uri(removed).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{removed} should be removed");
        }

        let setup_resp = app
            .clone()
            .oneshot(Request::builder().uri("/setup").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(setup_resp.status(), StatusCode::OK);
        let headers = setup_resp.headers();
        assert!(headers.get("access-control-allow-origin").is_none());
        assert_eq!(headers.get(header::REFERRER_POLICY).unwrap(), "no-referrer");
        assert_eq!(headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
        assert!(headers.get(header::CONTENT_SECURITY_POLICY).is_some());

        let unauth_verify = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/verify")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_verify.status(), StatusCode::UNAUTHORIZED);

        let auth_verify = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/verify")
                    .header(header::AUTHORIZATION, "Bearer secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_verify.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_peers_endpoint_requires_auth_and_lists_discovered_peers() {
        use axum::body::to_bytes;
        use axum::http::StatusCode;
        use tower::ServiceExt;

        let peers = MdnsResponder::empty_peers();
        MdnsResponder::upsert_peer(
            &peers,
            crate::mdns::DiscoveredPeer {
                fullname: "DropBridge-Portatil._dropbridge._tcp.local.".to_string(),
                device_name: "Portatil".to_string(),
                ip: "192.168.1.33".to_string(),
                port: 53317,
                version: "1.5.0".to_string(),
            },
        );

        let (state, _rx) = AppState::with_pairing_and_peers(
            test_config(),
            PairingManager::new(),
            peers,
        );
        let app = create_router(state);

        let unauth = app
            .clone()
            .oneshot(Request::builder().uri("/api/v1/peers").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let authed = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/peers")
                    .header(header::AUTHORIZATION, "Bearer secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(authed.status(), StatusCode::OK);
        let body = to_bytes(authed.into_body(), usize::MAX).await.unwrap();
        let json_val: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json_val["peers"][0]["device_name"], "Portatil");
        assert_eq!(json_val["peers"][0]["ip"], "192.168.1.33");
    }
}
