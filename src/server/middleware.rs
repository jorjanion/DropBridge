use crate::server::AppState;
use axum::{
    body::Body,
    extract::State,
    http::{Request, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[allow(clippy::result_large_err)]
pub async fn auth_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, Response> {
    let auth_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let token = match auth_header {
        Some(header_val) if header_val.starts_with("Bearer ") => {
            header_val.trim_start_matches("Bearer ").trim()
        }
        _ => {
            return Err((
                StatusCode::UNAUTHORIZED,
                axum::Json(json!({
                    "error": "Unauthorized",
                    "message": "Missing or malformed Authorization header. Expected: Bearer <token>"
                })),
            )
                .into_response());
        }
    };

    let is_valid = {
        let conf = state.config.read().await;
        conf.is_valid_api_token(token)
    };

    if !is_valid {
        return Err((
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({
                "error": "Unauthorized",
                "message": "Invalid token"
            })),
        )
            .into_response());
    }

    Ok(next.run(req).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::i18n::Language;
    use crate::server::create_router;
    use axum::body::to_bytes;
    use axum::http::Request;
    use std::path::PathBuf;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_auth_middleware_rejects_missing_token() {
        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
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
            quickshare_visibility: crate::config::QuickShareVisibility::Visible,
            quickshare_auto_accept: false,
            quickshare_port: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };
        let (state, _rx) = AppState::new(config);
        let router = create_router(state);

        let req = Request::builder()
            .method("GET")
            .uri("/api/v1/clipboard")
            .body(Body::empty())
            .unwrap();

        let resp = router.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_ping_endpoint_is_public() {
        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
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
            quickshare_visibility: crate::config::QuickShareVisibility::Visible,
            quickshare_auto_accept: false,
            quickshare_port: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };
        let (state, _rx) = AppState::new(config);
        let router = create_router(state);

        let req = Request::builder()
            .method("GET")
            .uri("/api/v1/ping")
            .body(Body::empty())
            .unwrap();

        let resp = router.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let body_bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let json_val: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(json_val["status"], "ok");
        assert_eq!(json_val["device_name"], "TestPC");
    }

    #[tokio::test]
    async fn test_auth_middleware_accepts_device_token_and_rejects_after_revocation() {
        let mut config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: false,
            language: Language::En,
            custom_host: None,
            quickshare_enabled: false,
            quickshare_visibility: crate::config::QuickShareVisibility::Invisible,
            quickshare_auto_accept: false,
            quickshare_port: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };
        let device = config.issue_device_token("Test Phone");
        let (state, _rx) = AppState::new(config);
        let router = create_router(state.clone());

        // Empty bearer token is rejected with 401
        let empty_req = Request::builder()
            .method("GET")
            .uri("/api/v1/clipboard")
            .header(header::AUTHORIZATION, "Bearer ")
            .body(Body::empty())
            .unwrap();
        let empty_resp = router.clone().oneshot(empty_req).await.unwrap();
        assert_eq!(empty_resp.status(), StatusCode::UNAUTHORIZED);

        // Device token authenticates (reaches handler, which returns 403 because clipboard_sync is false)
        let device_req = Request::builder()
            .method("GET")
            .uri("/api/v1/clipboard")
            .header(header::AUTHORIZATION, format!("Bearer {}", device.token))
            .body(Body::empty())
            .unwrap();
        let device_resp = router.clone().oneshot(device_req).await.unwrap();
        assert_eq!(device_resp.status(), StatusCode::FORBIDDEN);

        // Revoking all tokens invalidates both master and device tokens immediately
        let new_master = {
            let mut conf = state.config.write().await;
            conf.revoke_all_tokens()
        };

        for old_tok in ["secret123", device.token.as_str()] {
            let req = Request::builder()
                .method("GET")
                .uri("/api/v1/clipboard")
                .header(header::AUTHORIZATION, format!("Bearer {old_tok}"))
                .body(Body::empty())
                .unwrap();
            let resp = router.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        }

        let fresh_req = Request::builder()
            .method("GET")
            .uri("/api/v1/clipboard")
            .header(header::AUTHORIZATION, format!("Bearer {new_master}"))
            .body(Body::empty())
            .unwrap();
        let fresh_resp = router.oneshot(fresh_req).await.unwrap();
        assert_eq!(fresh_resp.status(), StatusCode::FORBIDDEN);
    }
}
