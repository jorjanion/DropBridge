use crate::server::{AppState, ServerEvent};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub const DEFAULT_SHORTCUT_ICLOUD_URL: &str =
    "https://www.icloud.com/shortcuts/fec06d32321c4284b96f76457f296206";

const SETUP_HTML_TEMPLATE: &str = include_str!("../../assets/web/setup.html");
const SETUP_CSS: &str = include_str!("../../assets/web/setup.css");
const SETUP_JS: &str = include_str!("../../assets/web/setup.js");

const SETUP_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'";

pub async fn setup_css_handler() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        SETUP_CSS,
    )
}

pub async fn setup_js_handler() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        SETUP_JS,
    )
}

fn is_ios_user_agent(ua: &str) -> bool {
    let lower = ua.to_ascii_lowercase();
    (lower.contains("iphone") || lower.contains("ipad") || lower.contains("ipod"))
        && !lower.contains("android")
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_template(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        if let Some(end) = after_start.find("}}") {
            let key = &after_start[..end];
            if let Some((_, val)) = vars.iter().find(|(k, _)| *k == key) {
                out.push_str(val);
            } else {
                out.push_str("{{");
                out.push_str(key);
                out.push_str("}}");
            }
            rest = &after_start[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

#[derive(Deserialize)]
pub struct SetupQuery {
    pub pair: Option<String>,
    pub lang: Option<String>,
    pub host: Option<String>,
}

#[derive(Deserialize)]
pub struct RedeemPairingRequest {
    pub pair_token: String,
    #[serde(default)]
    pub device_label: Option<String>,
}

fn derive_device_label_from_ua(ua: &str) -> &'static str {
    let lower = ua.to_ascii_lowercase();
    if lower.contains("iphone") {
        "iPhone"
    } else if lower.contains("ipad") {
        "iPad"
    } else if lower.contains("android") {
        "Android"
    } else {
        "Web Client"
    }
}

/// Exchanges a single-use pairing token for a persistent per-device API token.
pub async fn redeem_pairing_handler(
    State(state): State<AppState>,
    extensions: axum::http::Extensions,
    headers: HeaderMap,
    Json(payload): Json<RedeemPairingRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ip = extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|ci| ci.0.ip())
        .unwrap_or_else(|| std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));

    if !state.pair_rate_limiter.check_allowed_ip(ip) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": "TooManyRequests",
                "message": "Too many failed pairing attempts. Please wait a moment and try again."
            })),
        ));
    }

    let candidate = payload.pair_token.trim();
    if !state.pairing.redeem(candidate) {
        state.pair_rate_limiter.record_failure_ip(ip);
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "InvalidPairingToken",
                "message": "Pairing token is invalid, expired, or has already been used."
            })),
        ));
    }

    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let label = payload
        .device_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| derive_device_label_from_ua(ua))
        .to_string();

    let (device, device_name) = {
        let mut conf = crate::config::write_config(&state.config);
        let device = conf.issue_device_token(label);
        if let Err(e) = conf.save() {
            tracing::warn!("Failed to persist device token: {}", e);
        }
        (device, conf.device_name.clone())
    };

    let _ = state.event_tx.send(ServerEvent::PairingTokenConsumed);

    Ok(Json(json!({
        "status": "paired",
        "token": device.token,
        "device_id": device.id,
        "device_name": device_name
    })))
}

pub async fn setup_page_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<SetupQuery>,
) -> impl IntoResponse {
    let conf = crate::config::read_config(&state.config);

    let lang = query
        .lang
        .as_deref()
        .map(crate::i18n::Language::from_code)
        .unwrap_or(conf.language);
    let strings = crate::i18n::t(lang);

    let (pair_status, valid_pair_token) = match query.pair.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => {
            if state.pairing.is_valid(p) {
                ("valid", p.to_string())
            } else {
                ("expired", String::new())
            }
        }
        _ => ("none", String::new()),
    };

    let pair_param = if pair_status == "valid" {
        format!("&pair={}", urlencoding::encode(&valid_pair_token))
    } else {
        String::new()
    };

    let all_endpoints = crate::config::AppConfig::get_available_endpoints();
    let custom_host_trimmed = conf
        .custom_host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_allowed_host = |candidate: &str| -> bool {
        all_endpoints.iter().any(|ep| ep.ip == candidate) || custom_host_trimmed == Some(candidate)
    };

    let validated_query_host = query
        .host
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty() && is_allowed_host(h));

    let host_param = match validated_query_host {
        Some(h) => format!("&host={}", urlencoding::encode(h)),
        None => String::new(),
    };

    let lang_links = crate::i18n::Language::ALL
        .iter()
        .map(|&l| {
            let is_sel = l == lang;
            let color = if is_sel { "var(--primary)" } else { "var(--text-muted)" };
            let weight = if is_sel { "700" } else { "400" };
            format!(
                r#"<a href="?lang={code}{pair_param}{host_param}" class="lang-link" style="color: {color}; font-weight: {weight};">{name}</a>"#,
                code = l.code(),
                pair_param = pair_param,
                host_param = host_param,
                color = color,
                weight = weight,
                name = l.display_name(),
            )
        })
        .collect::<Vec<_>>()
        .join(r#"<span class="lang-sep">|</span>"#);

    let header_host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(|h| {
            if let Some((host_part, _)) = h.split_once(':') {
                host_part.trim()
            } else {
                h.trim()
            }
        })
        .filter(|h| *h != "localhost" && *h != "127.0.0.1" && is_allowed_host(h));

    let effective_host = if let Some(q_host) = validated_query_host {
        q_host.to_string()
    } else if let Some(c_host) = custom_host_trimmed {
        c_host.to_string()
    } else if let Some(h) = header_host {
        h.to_string()
    } else {
        conf.resolve_primary_host()
    };

    let mdns_host = format!(
        "{}.local",
        conf.device_name.to_lowercase().replace(' ', "-")
    );

    let is_hostname = effective_host.contains('.') && !effective_host.chars().all(|c| c.is_ascii_digit() || c == '.');
    let target_host = if is_hostname {
        effective_host.clone()
    } else {
        mdns_host.clone()
    };

    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let default_ios = is_ios_user_agent(user_agent);

    let shortcut_config_base = json!({
        "host": target_host,
        "ip": effective_host,
        "port": conf.port.to_string(),
        "device_name": conf.device_name
    });

    let shortcut_install_url = conf
        .shortcut_url
        .as_deref()
        .map(str::trim)
        .filter(|u| u.starts_with("https://"))
        .unwrap_or(DEFAULT_SHORTCUT_ICLOUD_URL);

    let bound_ips: Vec<String> = conf
        .resolve_bind_addrs_with_endpoints(&all_endpoints)
        .into_iter()
        .map(|a| a.ip().to_string())
        .collect();
    let binds_wildcard = bound_ips.iter().any(|ip| ip == "0.0.0.0" || ip == "::");
    let available_endpoints: Vec<_> =
        if !conf.effective_bind_entries().is_empty() && !binds_wildcard {
            all_endpoints
                .into_iter()
                .filter(|ep| bound_ips.iter().any(|ip| ip == &ep.ip))
                .collect()
        } else {
            all_endpoints
        };
    let mut endpoint_selector = String::new();
    if available_endpoints.len() > 1 || conf.custom_host.is_some() {
        endpoint_selector.push_str(r#"<div id="endpoint-selector" style="margin:14px 0;background:var(--surface);padding:10px 14px;border-radius:12px;border:1px solid var(--border);text-align:left;">"#);
        endpoint_selector.push_str(r#"<div style="font-size:11px;font-weight:600;margin-bottom:8px;color:var(--text-muted);text-transform:uppercase;letter-spacing:0.5px;">Network Endpoint (Tailscale / LAN):</div><div style="display:flex;flex-wrap:wrap;gap:6px;">"#);

        for ep in &available_endpoints {
            let is_active = ep.ip == effective_host;
            let bg = if is_active { "var(--primary)" } else { "rgba(255,255,255,0.06)" };
            let fg = if is_active { "#ffffff" } else { "var(--text)" };
            let border = if is_active { "var(--primary)" } else { "var(--border)" };
            let badge = if ep.is_tailscale { " 🔒 Tailscale" } else { "" };
            let href = format!("?host={}{pair_param}&lang={lang_code}", urlencoding::encode(&ep.ip), lang_code = lang.code());
            endpoint_selector.push_str(&format!(
                r#"<a href="{href}" style="padding:5px 9px;border-radius:7px;background:{bg};color:{fg};border:1px solid {border};text-decoration:none;font-size:12px;font-weight:500;">{ip}{badge}</a>"#,
                href = href,
                bg = bg,
                fg = fg,
                border = border,
                ip = html_escape(&ep.ip),
                badge = badge
            ));
        }

        if let Some(ref custom) = conf.custom_host {
            let is_active = custom == &effective_host;
            let bg = if is_active { "var(--primary)" } else { "rgba(255,255,255,0.06)" };
            let fg = if is_active { "#ffffff" } else { "var(--text)" };
            let border = if is_active { "var(--primary)" } else { "var(--border)" };
            let href = format!("?host={}{pair_param}&lang={lang_code}", urlencoding::encode(custom), lang_code = lang.code());
            endpoint_selector.push_str(&format!(
                r#"<a href="{href}" style="padding:5px 9px;border-radius:7px;background:{bg};color:{fg};border:1px solid {border};text-decoration:none;font-size:12px;font-weight:500;">{custom} (Custom)</a>"#,
                href = href,
                bg = bg,
                fg = fg,
                border = border,
                custom = html_escape(custom)
            ));
        }

        endpoint_selector.push_str(r#"</div></div>"#);
    }

    let tab_web_class = if !default_ios { "tab-btn active" } else { "tab-btn" };
    let tab_ios_class = if default_ios { "tab-btn active" } else { "tab-btn" };
    let tab_web_selected = if !default_ios { "true" } else { "false" };
    let tab_ios_selected = if default_ios { "true" } else { "false" };
    let panel_web_display = if !default_ios { "display:block;" } else { "display:none;" };
    let panel_ios_display = if default_ios { "display:block;" } else { "display:none;" };
    let token_box_display = "display:block;";

    let setup_data_json = json!({
        "defaultTab": if default_ios { "ios" } else { "web" },
        "pairStatus": pair_status,
        "pairToken": valid_pair_token,
        "shortcutConfigBase": shortcut_config_base,
        "clipboardSync": conf.clipboard_sync,
        "strings": {
            "authenticated": strings.setup_authenticated,
            "pending": strings.setup_pending,
            "pairingExpired": strings.setup_pairing_expired,
            "iosAuthRequired": strings.setup_ios_auth_required,
            "sendFiles": strings.setup_web_send_files,
            "sending": strings.setup_web_sending,
            "sentOk": strings.setup_web_sent_ok,
            "errorPrefix": strings.setup_web_error_prefix,
            "emptyText": strings.setup_web_empty_text,
            "noFiles": strings.setup_web_no_files,
            "invalidToken": strings.setup_web_invalid_token,
            "clipboardDisabled": strings.setup_web_clipboard_disabled,
            "clipboardEmpty": strings.setup_web_clipboard_empty,
            "clipboardCopied": strings.setup_web_clipboard_copied,
            "downloadBtn": strings.setup_web_download_btn,
            "downloadEmpty": strings.setup_web_download_empty,
            "refreshBtn": strings.setup_web_refresh_btn,
            "peersOpen": strings.setup_web_peers_open
        }
    })
    .to_string()
    .replace("</", "<\\/");

    let escaped_device_name = html_escape(&conf.device_name);
    let escaped_target_host = html_escape(&target_host);
    let escaped_effective_host = html_escape(&effective_host);
    let escaped_install_url = html_escape(shortcut_install_url);
    let port_str = conf.port.to_string();

    let html = render_template(
        SETUP_HTML_TEMPLATE,
        &[
            ("lang_code", lang.code()),
            ("lang_links", &lang_links),
            ("badge_text", strings.setup_online_badge),
            ("app_version", env!("CARGO_PKG_VERSION")),
            ("label_version", strings.setup_version),
            ("connection_prefix", strings.setup_connection_with),
            ("device_name", &escaped_device_name),
            ("label_mdns", strings.setup_host_mdns),
            ("target_host", &escaped_target_host),
            ("label_lan", strings.setup_lan_ip),
            ("effective_host", &escaped_effective_host),
            ("port", &port_str),
            ("label_security", strings.setup_security),
            ("auth_status", strings.setup_pending),
            ("endpoint_selector", &endpoint_selector),
            ("tab_web_class", tab_web_class),
            ("tab_ios_class", tab_ios_class),
            ("tab_web_selected", tab_web_selected),
            ("tab_ios_selected", tab_ios_selected),
            ("tab_android", strings.setup_tab_web),
            ("tab_ios", strings.setup_tab_ios),
            ("panel_web_display", panel_web_display),
            ("panel_ios_display", panel_ios_display),
            ("token_box_display", token_box_display),
            ("web_token_label", strings.setup_web_token_label),
            ("web_token_placeholder", strings.setup_web_token_placeholder),
            ("web_auth_required", strings.setup_web_auth_required),
            ("web_files_title", strings.setup_web_files_title),
            ("web_drop_hint", strings.setup_web_drop_hint),
            ("web_send_files", strings.setup_web_send_files),
            ("web_download_title", strings.setup_web_download_title),
            ("web_refresh_btn", strings.setup_web_refresh_btn),
            ("web_download_empty", strings.setup_web_download_empty),
            ("web_clipboard_title", strings.setup_web_clipboard_title),
            ("web_clipboard_placeholder", strings.setup_web_clipboard_placeholder),
            ("web_send_text", strings.setup_web_send_text),
            ("web_get_clipboard", strings.setup_web_get_clipboard),
            ("web_peers_title", strings.setup_web_peers_title),
            ("shortcut_install_url", &escaped_install_url),
            ("btn_install", strings.setup_btn_install),
            ("btn_connect", strings.setup_btn_connect),
            ("instructions_title", strings.setup_instructions_title),
            ("step1", strings.setup_step1),
            ("step2", strings.setup_step2),
            ("step3", strings.setup_step3),
            ("setup_data_json", &setup_data_json),
        ],
    );

    ([(header::CONTENT_SECURITY_POLICY, SETUP_CSP)], Html(html))
}

/// Redirects `GET /` (with optional setup query parameters) to `/setup`.
pub async fn root_redirect_handler(Query(query): Query<SetupQuery>) -> Redirect {
    let mut params = Vec::new();
    if let Some(p) = query.pair.filter(|v| !v.is_empty()) {
        params.push(format!("pair={}", urlencoding::encode(&p)));
    }
    if let Some(l) = query.lang.filter(|v| !v.is_empty()) {
        params.push(format!("lang={}", urlencoding::encode(&l)));
    }
    if let Some(h) = query.host.filter(|v| !v.is_empty()) {
        params.push(format!("host={}", urlencoding::encode(&h)));
    }

    let target = if params.is_empty() {
        "/setup".to_string()
    } else {
        format!("/setup?{}", params.join("&"))
    };
    Redirect::temporary(&target)
}

#[cfg(test)]
mod tests {
    use super::is_ios_user_agent;
    use crate::config::AppConfig;
    use crate::server::{AppState, create_router};
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use tower::ServiceExt;

    fn test_config() -> AppConfig {
        AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "my_secret_123".to_string(),
            device_tokens: Vec::new(),
            download_dir: std::path::PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: true,
            play_sound: true,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: crate::i18n::Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        }
    }

    #[test]
    fn test_is_ios_user_agent() {
        assert!(is_ios_user_agent(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15"
        ));
        assert!(is_ios_user_agent(
            "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15"
        ));
        assert!(!is_ios_user_agent(
            "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 Chrome/131.0.0.0 Mobile Safari/537.36"
        ));
        assert!(!is_ios_user_agent(
            "Mozilla/5.0 (Linux; Android 14; SM-S918B) AppleWebKit/537.36 Brave/1.71 Chrome/130.0.0.0 Mobile"
        ));
        assert!(!is_ios_user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0"
        ));
        assert!(!is_ios_user_agent(
            "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0"
        ));
    }

    #[tokio::test]
    async fn test_root_redirects_to_setup_preserving_pair_param() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/setup");

        let res_with_pair = app
            .oneshot(
                Request::builder()
                    .uri("/?pair=ephemeral_pair_123&lang=es")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_with_pair.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            res_with_pair.headers().get(header::LOCATION).unwrap(),
            "/setup?pair=ephemeral_pair_123&lang=es"
        );
    }

    #[tokio::test]
    async fn test_setup_page_defaults_to_web_tab_for_android_user_agent() {
        let (state, _) = AppState::new(test_config());
        let pair_token = state.pairing.current_token();
        let app = create_router(state);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/setup?pair={pair_token}"))
                    .header(
                        header::USER_AGENT,
                        "Mozilla/5.0 (Linux; Android 15; Pixel 8) Chrome/131.0.0.0 Mobile",
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains(r#"id="panel-web" style="display:block;""#));
        assert!(html.contains(r#"id="panel-ios" style="display:none;""#));
        assert!(html.contains(r#"id="shared-files-list""#));
        assert!(html.contains(r#"<link rel="stylesheet" href="/setup.css">"#));
        assert!(html.contains(r#"<script src="/setup.js" defer></script>"#));
        assert!(!html.contains("Quick Share"));
        assert!(!html.contains("my_secret_123"));

        let js_res = app
            .oneshot(Request::builder().uri("/setup.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(js_res.status(), StatusCode::OK);
        let js = String::from_utf8(
            to_bytes(js_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(js.contains("/api/v1/upload"));
        assert!(js.contains("/api/v1/clipboard"));
        assert!(js.contains("/api/v1/shared"));
    }

    #[tokio::test]
    async fn test_setup_page_defaults_to_ios_tab_for_iphone_user_agent() {
        let (state, _) = AppState::new(test_config());
        let pair_token = state.pairing.current_token();
        let app = create_router(state);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/setup?pair={pair_token}"))
                    .header(
                        header::USER_AGENT,
                        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) Safari/604.1",
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains(r#"id="panel-ios" style="display:block;""#));
        assert!(html.contains(r#"id="panel-web" style="display:none;""#));
        assert!(html.contains(&format!(r#""pairToken":"{pair_token}""#)));
        assert!(!html.contains("my_secret_123"));

        let js_res = app
            .oneshot(Request::builder().uri("/setup.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(js_res.status(), StatusCode::OK);
        let js = String::from_utf8(
            to_bytes(js_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(js.contains("shortcuts://run-shortcut"));
    }

    #[tokio::test]
    async fn test_setup_page_never_leaks_master_token_even_with_valid_pair() {
        let (state, _) = AppState::new(test_config());
        let valid_pair = state.pairing.current_token();
        let app = create_router(state);

        for uri in [
            "/setup".to_string(),
            "/setup?pair=wrong_token".to_string(),
            format!("/setup?pair={valid_pair}"),
        ] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(&uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
            let html = String::from_utf8(body.to_vec()).unwrap();
            assert!(
                !html.contains("my_secret_123"),
                "master secret token leaked on request to {uri}"
            );
        }
    }

    #[tokio::test]
    async fn test_pairing_token_redeem_is_single_use_and_issues_device_token() {
        let (state, mut rx) = AppState::new(test_config());
        let pair_token = state.pairing.current_token();
        let app = create_router(state.clone());

        // GET /setup?pair=... validates without burning
        let setup_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/setup?pair={pair_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(setup_res.status(), StatusCode::OK);
        let setup_html = String::from_utf8(
            to_bytes(setup_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(setup_html.contains(r#""pairStatus":"valid""#));

        // First POST /api/v1/pair/redeem succeeds and issues a unique device token
        let redeem_body = serde_json::json!({
            "pair_token": pair_token,
            "device_label": "Pixel 9"
        });
        let first = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/pair/redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&redeem_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(first.status(), StatusCode::OK);
        let first_json: serde_json::Value = serde_json::from_slice(
            &to_bytes(first.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let issued_token = first_json["token"].as_str().unwrap().to_string();
        assert_ne!(issued_token, "my_secret_123");
        assert_ne!(issued_token, pair_token);
        assert_eq!(first_json["device_name"], "TestPC");

        // PairingTokenConsumed event was broadcast
        assert!(matches!(
            rx.try_recv().unwrap(),
            crate::server::ServerEvent::PairingTokenConsumed
        ));

        // Issued device token authenticates API requests
        let verify_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/verify")
                    .header(header::AUTHORIZATION, format!("Bearer {issued_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(verify_res.status(), StatusCode::OK);

        // Second POST /api/v1/pair/redeem with the same pair_token fails (burned after use)
        let second = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/pair/redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&redeem_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_expired_pairing_token_is_rejected() {
        let pairing = crate::auth::PairingManager::with_ttl(std::time::Duration::from_millis(20));
        let pair_token = pairing.current_token();
        let (state, _) = AppState::with_pairing(test_config(), pairing);
        let app = create_router(state);

        std::thread::sleep(std::time::Duration::from_millis(40));

        let setup_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/setup?pair={pair_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(setup_res.status(), StatusCode::OK);
        let html = String::from_utf8(
            to_bytes(setup_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(html.contains(r#""pairStatus":"expired""#));

        let redeem_body = serde_json::json!({ "pair_token": pair_token });
        let redeem_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/pair/redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&redeem_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(redeem_res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_pairing_token_cannot_authenticate_api_routes() {
        let (state, _) = AppState::new(test_config());
        let pair_token = state.pairing.current_token();
        let app = create_router(state);

        let verify_res = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/verify")
                    .header(header::AUTHORIZATION, format!("Bearer {pair_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(verify_res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_redeem_rate_limit_returns_429() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);
        let bad_body = serde_json::json!({ "pair_token": "not-valid" });

        for _ in 0..15 {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/v1/pair/redeem")
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(serde_json::to_vec(&bad_body).unwrap()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        }

        let blocked = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/pair/redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&bad_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn test_setup_page_rejects_untrusted_host_query() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/setup?host=evil.example")
                    .header(header::HOST, "evil.example:53317")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            !html.contains("evil.example"),
            "untrusted host should be rejected and omitted from setup page and setup-data"
        );
    }

    #[tokio::test]
    async fn test_setup_page_rejects_non_https_shortcut_url() {
        let mut cfg = test_config();
        cfg.shortcut_url = Some("javascript:alert(1)".to_string());
        let (state, _) = AppState::new(cfg);
        let app = create_router(state);

        let res = app
            .oneshot(Request::builder().uri("/setup").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(!html.contains("javascript:alert(1)"));
        assert!(html.contains(super::DEFAULT_SHORTCUT_ICLOUD_URL));
    }

    #[tokio::test]
    async fn test_legacy_shortcut_download_route_is_removed() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/shortcut/Drop_Bridge.shortcut")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn test_setup_assets_and_tightened_csp() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let css_res = app
            .clone()
            .oneshot(Request::builder().uri("/setup.css").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(css_res.status(), StatusCode::OK);
        assert_eq!(
            css_res.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/css; charset=utf-8"
        );

        let js_res = app
            .clone()
            .oneshot(Request::builder().uri("/setup.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(js_res.status(), StatusCode::OK);
        assert_eq!(
            js_res.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/javascript; charset=utf-8"
        );

        let setup_res = app
            .oneshot(Request::builder().uri("/setup").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(setup_res.status(), StatusCode::OK);
        let csp = setup_res
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("script-src 'self'"));
        let script_src = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("script-src"))
            .unwrap();
        assert!(!script_src.contains("'unsafe-inline'"));

        let html = String::from_utf8(
            to_bytes(setup_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!html.contains("user-scalable=no"));
    }
}
