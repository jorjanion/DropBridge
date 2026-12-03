pub mod middleware;
pub mod routes_clipboard;
pub mod routes_ping;
pub mod routes_setup;
pub mod routes_share;
pub mod routes_upload;

use crate::auth::{AuthRateLimiter, PairingManager};
use crate::config::AppConfig;
use axum::{
    Json, Router,
    body::Body,
    extract::DefaultBodyLimit,
    http::{HeaderValue, Request, header},
    middleware::{Next, from_fn, from_fn_with_state},
    response::Response,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast, watch};
use tokio::task::JoinHandle;
use tower_http::trace::TraceLayer;
use tracing::{error, info};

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
    pub config: Arc<RwLock<AppConfig>>,
    pub pairing: Arc<PairingManager>,
    pub pair_rate_limiter: Arc<AuthRateLimiter>,
    pub shared_files: Arc<routes_share::ShareStore>,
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
        let (tx, rx) = broadcast::channel(100);
        let state = Self {
            config: Arc::new(RwLock::new(config)),
            pairing: Arc::new(pairing),
            pair_rate_limiter: Arc::new(AuthRateLimiter::new()),
            shared_files: Arc::new(routes_share::ShareStore::new()),
            event_tx: tx,
        };
        (state, rx)
    }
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
        .route("/api/v1/pair/redeem", post(routes_setup::redeem_pairing_handler))
        .route(
            "/api/v1/shared/download/{ticket}",
            get(routes_share::download_by_ticket_handler),
        )
        .route(
            "/shortcut/Drop_Bridge.shortcut",
            get(routes_setup::shortcut_download_handler),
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

/// Manages one or more HTTP server listeners and supports clean shutdown and rebinding.
pub struct HttpServerManager {
    shutdown_tx: Option<watch::Sender<bool>>,
    handles: Vec<JoinHandle<()>>,
    bound_addrs: Vec<SocketAddr>,
}

impl HttpServerManager {
    /// Binds one TCP listener per unique socket address and serves the router across all of them.
    pub async fn start(
        addrs: &[SocketAddr],
        router: Router,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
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

        let mut listeners = Vec::new();
        let mut last_err: Option<Box<dyn std::error::Error + Send + Sync>> = None;
        let total = normalized.len();

        for addr in normalized {
            let mut attempts = 0;
            let bind_result = loop {
                match tokio::net::TcpListener::bind(addr).await {
                    Ok(l) => break Ok(l),
                    Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempts < 10 => {
                        attempts += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    }
                    Err(e) => break Err(e),
                }
            };

            match bind_result {
                Ok(listener) => {
                    let local_addr = listener.local_addr()?;
                    listeners.push((listener, local_addr));
                }
                Err(e) => {
                    if total > 1 {
                        error!("Failed to bind HTTP server on {}: {}", addr, e);
                        last_err = Some(e.into());
                    } else {
                        return Err(e.into());
                    }
                }
            }
        }

        if listeners.is_empty() {
            return Err(last_err.unwrap_or_else(|| "No listen addresses available".into()));
        }

        let (shutdown_tx, _) = watch::channel(false);
        let mut handles = Vec::with_capacity(listeners.len());
        let mut bound_addrs = Vec::with_capacity(listeners.len());

        for (listener, local_addr) in listeners {
            info!("HTTP Server listening on http://{}", local_addr);
            bound_addrs.push(local_addr);

            let router_clone = router.clone();
            let mut shutdown_rx = shutdown_tx.subscribe();
            let handle = tokio::spawn(async move {
                let serve_fut = axum::serve(listener, router_clone).with_graceful_shutdown(
                    async move {
                        while !*shutdown_rx.borrow_and_update() {
                            if shutdown_rx.changed().await.is_err() {
                                break;
                            }
                        }
                    },
                );
                if let Err(e) = serve_fut.await {
                    error!("Server error on {}: {}", local_addr, e);
                }
            });
            handles.push(handle);
        }

        Ok(Self {
            shutdown_tx: Some(shutdown_tx),
            handles,
            bound_addrs,
        })
    }

    pub fn bound_addrs(&self) -> &[SocketAddr] {
        &self.bound_addrs
    }

    /// Gracefully stops all active HTTP listeners.
    pub async fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        let handles = std::mem::take(&mut self.handles);
        for handle in handles {
            let abort_handle = handle.abort_handle();
            if tokio::time::timeout(std::time::Duration::from_secs(2), handle)
                .await
                .is_err()
            {
                abort_handle.abort();
            }
        }
        self.bound_addrs.clear();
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
    use crate::config::QuickShareVisibility;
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
            quickshare_enabled: true,
            quickshare_visibility: QuickShareVisibility::Visible,
            quickshare_auto_accept: false,
            quickshare_port: None,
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
}
