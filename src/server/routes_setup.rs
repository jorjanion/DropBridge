use crate::qr::QrManager;
use crate::server::AppState;
use axum::{
    Json,
    extract::{Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub const DEFAULT_SHORTCUT_ICLOUD_URL: &str =
    "https://www.icloud.com/shortcuts/fec06d32321c4284b96f76457f296206";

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

const SETUP_SCRIPT: &str = r#"
(function () {
    const dataEl = document.getElementById('setup-data');
    if (!dataEl) return;
    const data = JSON.parse(dataEl.textContent || '{}');
    const strings = data.strings || {};

    const tabWeb = document.getElementById('tab-web');
    const tabIos = document.getElementById('tab-ios');
    const panelWeb = document.getElementById('panel-web');
    const panelIos = document.getElementById('panel-ios');

    function setTab(tab) {
        const isWeb = tab === 'web';
        if (tabWeb) {
            tabWeb.classList.toggle('active', isWeb);
            tabWeb.setAttribute('aria-selected', isWeb ? 'true' : 'false');
        }
        if (tabIos) {
            tabIos.classList.toggle('active', !isWeb);
            tabIos.setAttribute('aria-selected', !isWeb ? 'true' : 'false');
        }
        if (panelWeb) panelWeb.style.display = isWeb ? 'block' : 'none';
        if (panelIos) panelIos.style.display = isWeb ? 'none' : 'block';
    }

    if (tabWeb) tabWeb.addEventListener('click', function () { setTab('web'); });
    if (tabIos) tabIos.addEventListener('click', function () { setTab('ios'); });
    setTab(data.defaultTab || 'web');

    const tokenInput = document.getElementById('token-input');
    if (tokenInput && !data.token) {
        try {
            const saved = sessionStorage.getItem('dropbridge_token');
            if (saved) tokenInput.value = saved;
        } catch (_) {}
        tokenInput.addEventListener('input', function () {
            try {
                sessionStorage.setItem('dropbridge_token', tokenInput.value.trim());
            } catch (_) {}
        });
    }

    function getToken() {
        if (data.token) return data.token;
        return tokenInput ? tokenInput.value.trim() : '';
    }

    function formatSize(bytes) {
        if (bytes < 1024) return bytes + ' B';
        if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
        if (bytes < 1024 * 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
        return (bytes / (1024 * 1024 * 1024)).toFixed(2) + ' GB';
    }

    function setStatus(el, msg, isError) {
        if (!el) return;
        el.textContent = msg || '';
        el.className = 'status-msg' + (msg ? (isError ? ' err' : ' ok') : '');
    }

    const fileInput = document.getElementById('file-input');
    const dropzone = document.getElementById('dropzone');
    const fileListEl = document.getElementById('file-list');
    const progressWrap = document.getElementById('upload-progress-wrap');
    const progressBar = document.getElementById('upload-progress-bar');
    const progressText = document.getElementById('upload-progress-text');
    const btnSendFiles = document.getElementById('btn-send-files');
    const uploadStatus = document.getElementById('upload-status');

    let selectedFiles = [];

    function renderFileList() {
        if (!fileListEl) return;
        fileListEl.innerHTML = '';
        selectedFiles.forEach(function (file) {
            const item = document.createElement('div');
            item.className = 'file-item';
            const nameSpan = document.createElement('span');
            nameSpan.className = 'file-name';
            nameSpan.textContent = file.name;
            const sizeSpan = document.createElement('span');
            sizeSpan.className = 'file-size';
            sizeSpan.textContent = formatSize(file.size);
            item.appendChild(nameSpan);
            item.appendChild(sizeSpan);
            fileListEl.appendChild(item);
        });
    }

    if (fileInput) {
        fileInput.addEventListener('change', function () {
            selectedFiles = Array.from(fileInput.files || []);
            renderFileList();
            setStatus(uploadStatus, '', false);
        });
    }

    if (dropzone) {
        dropzone.addEventListener('dragover', function (e) {
            e.preventDefault();
            dropzone.classList.add('drag-over');
        });
        dropzone.addEventListener('dragleave', function () {
            dropzone.classList.remove('drag-over');
        });
        dropzone.addEventListener('drop', function (e) {
            e.preventDefault();
            dropzone.classList.remove('drag-over');
            if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {
                selectedFiles = Array.from(e.dataTransfer.files);
                renderFileList();
                setStatus(uploadStatus, '', false);
            }
        });
    }

    if (btnSendFiles) {
        btnSendFiles.addEventListener('click', function () {
            const token = getToken();
            if (!token) {
                setStatus(uploadStatus, strings.invalidToken || 'Missing token', true);
                return;
            }
            if (!selectedFiles.length) {
                setStatus(uploadStatus, strings.noFiles || 'Select at least one file first.', true);
                return;
            }

            const formData = new FormData();
            selectedFiles.forEach(function (f) {
                formData.append('file', f, f.name);
            });

            btnSendFiles.disabled = true;
            btnSendFiles.textContent = strings.sending || 'Sending...';
            setStatus(uploadStatus, '', false);
            if (progressWrap) progressWrap.style.display = 'flex';
            if (progressBar) progressBar.style.width = '0%';
            if (progressText) progressText.textContent = '0%';

            const xhr = new XMLHttpRequest();
            xhr.open('POST', '/api/v1/upload', true);
            xhr.setRequestHeader('Authorization', 'Bearer ' + token);

            xhr.upload.onprogress = function (e) {
                if (e.lengthComputable && e.total > 0) {
                    const pct = Math.min(100, Math.round((e.loaded / e.total) * 100));
                    if (progressBar) progressBar.style.width = pct + '%';
                    if (progressText) progressText.textContent = pct + '%';
                }
            };

            xhr.onload = function () {
                btnSendFiles.disabled = false;
                btnSendFiles.textContent = strings.sendFiles || 'Send Files';
                if (xhr.status === 401) {
                    setStatus(uploadStatus, strings.invalidToken || 'Invalid token', true);
                    return;
                }
                if (xhr.status >= 200 && xhr.status < 300) {
                    let msg = strings.sentOk || 'Sent successfully';
                    try {
                        const res = JSON.parse(xhr.responseText || '{}');
                        if (Array.isArray(res.files) && res.files.length > 0) {
                            const names = res.files.map(function (f) { return f.filename; }).join(', ');
                            msg = (strings.sentOk || 'Sent successfully') + ' (' + res.files.length + ': ' + names + ')';
                        }
                    } catch (_) {}
                    if (progressBar) progressBar.style.width = '100%';
                    if (progressText) progressText.textContent = '100%';
                    setStatus(uploadStatus, msg, false);
                    selectedFiles = [];
                    if (fileInput) fileInput.value = '';
                    renderFileList();
                } else {
                    let errMsg = 'HTTP ' + xhr.status;
                    try {
                        const res = JSON.parse(xhr.responseText || '{}');
                        if (res.message) errMsg = res.message;
                    } catch (_) {}
                    setStatus(uploadStatus, (strings.errorPrefix || 'Error:') + ' ' + errMsg, true);
                }
            };

            xhr.onerror = function () {
                btnSendFiles.disabled = false;
                btnSendFiles.textContent = strings.sendFiles || 'Send Files';
                setStatus(uploadStatus, (strings.errorPrefix || 'Error:') + ' Network error', true);
            };

            xhr.send(formData);
        });
    }

    const clipboardText = document.getElementById('clipboard-text');
    const btnSendText = document.getElementById('btn-send-text');
    const btnGetClipboard = document.getElementById('btn-get-clipboard');
    const clipboardStatus = document.getElementById('clipboard-status');
    const clipboardImgPreview = document.getElementById('clipboard-image-preview');

    if (btnSendText) {
        btnSendText.addEventListener('click', async function () {
            const token = getToken();
            if (!token) {
                setStatus(clipboardStatus, strings.invalidToken || 'Missing token', true);
                return;
            }
            const text = clipboardText ? clipboardText.value : '';
            if (!text.trim()) {
                setStatus(clipboardStatus, strings.emptyText || 'Enter some text first.', true);
                return;
            }

            btnSendText.disabled = true;
            try {
                const resp = await fetch('/api/v1/clipboard', {
                    method: 'POST',
                    headers: {
                        'Authorization': 'Bearer ' + token,
                        'Content-Type': 'application/json'
                    },
                    body: JSON.stringify({ type: 'text', content: text })
                });
                if (resp.status === 401) {
                    setStatus(clipboardStatus, strings.invalidToken || 'Invalid token', true);
                } else if (resp.status === 403) {
                    setStatus(clipboardStatus, strings.clipboardDisabled || 'Clipboard sync disabled', true);
                } else if (resp.ok) {
                    setStatus(clipboardStatus, strings.sentOk || 'Sent successfully', false);
                } else {
                    const errBody = await resp.json().catch(function () { return {}; });
                    setStatus(clipboardStatus, (strings.errorPrefix || 'Error:') + ' ' + (errBody.message || ('HTTP ' + resp.status)), true);
                }
            } catch (e) {
                setStatus(clipboardStatus, (strings.errorPrefix || 'Error:') + ' ' + e.message, true);
            } finally {
                btnSendText.disabled = false;
            }
        });
    }

    if (btnGetClipboard) {
        btnGetClipboard.addEventListener('click', async function () {
            const token = getToken();
            if (!token) {
                setStatus(clipboardStatus, strings.invalidToken || 'Missing token', true);
                return;
            }

            btnGetClipboard.disabled = true;
            if (clipboardImgPreview) {
                clipboardImgPreview.style.display = 'none';
                clipboardImgPreview.innerHTML = '';
            }

            try {
                const resp = await fetch('/api/v1/clipboard', {
                    method: 'GET',
                    headers: { 'Authorization': 'Bearer ' + token }
                });
                if (resp.status === 401) {
                    setStatus(clipboardStatus, strings.invalidToken || 'Invalid token', true);
                } else if (resp.status === 403) {
                    setStatus(clipboardStatus, strings.clipboardDisabled || 'Clipboard sync disabled', true);
                } else if (resp.ok) {
                    const payload = await resp.json();
                    if (payload.type === 'text' && payload.content) {
                        if (clipboardText) clipboardText.value = payload.content;
                        if (navigator.clipboard && navigator.clipboard.writeText) {
                            navigator.clipboard.writeText(payload.content).catch(function () {});
                        }
                        setStatus(clipboardStatus, strings.clipboardCopied || 'Loaded PC clipboard.', false);
                    } else if (payload.type === 'image' && payload.content) {
                        if (clipboardImgPreview) {
                            const img = document.createElement('img');
                            img.alt = 'PC Clipboard';
                            img.src = 'data:image/png;base64,' + payload.content;
                            clipboardImgPreview.appendChild(img);
                            clipboardImgPreview.style.display = 'block';
                        }
                        setStatus(clipboardStatus, strings.clipboardCopied || 'Loaded PC clipboard.', false);
                    } else {
                        setStatus(clipboardStatus, strings.clipboardEmpty || 'PC clipboard is empty.', false);
                    }
                } else {
                    const errBody = await resp.json().catch(function () { return {}; });
                    setStatus(clipboardStatus, (strings.errorPrefix || 'Error:') + ' ' + (errBody.message || ('HTTP ' + resp.status)), true);
                }
            } catch (e) {
                setStatus(clipboardStatus, (strings.errorPrefix || 'Error:') + ' ' + e.message, true);
            } finally {
                btnGetClipboard.disabled = false;
            }
        });
    }
})();
"#;

#[derive(Deserialize)]
pub struct SetupQuery {
    pub token: Option<String>,
    pub lang: Option<String>,
    pub host: Option<String>,
}

pub async fn setup_page_handler(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<SetupQuery>,
) -> impl IntoResponse {
    let conf = state.config.read().await;

    let lang = query
        .lang
        .as_deref()
        .map(crate::i18n::Language::from_code)
        .unwrap_or(conf.language);
    let strings = crate::i18n::t(lang);

    // Validate token if provided or warn
    let is_authorized = match &query.token {
        Some(t) => t == &conf.token,
        None => false,
    };

    let token_param = match &query.token {
        Some(t) => format!("&token={}", urlencoding::encode(t)),
        None => String::new(),
    };

    let host_param = match &query.host {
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
                r#"<a href="?lang={code}{token_param}{host_param}" class="lang-link" style="color: {color}; font-weight: {weight};">{name}</a>"#,
                code = l.code(),
                token_param = token_param,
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
                host_part.to_string()
            } else {
                h.to_string()
            }
        })
        .filter(|h| h != "localhost" && h != "127.0.0.1");

    let effective_host = if let Some(ref q_host) = query.host {
        let trimmed = q_host.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            conf.resolve_primary_host()
        }
    } else if let Some(ref c_host) = conf.custom_host {
        let trimmed = c_host.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            header_host.unwrap_or_else(|| conf.resolve_primary_host())
        }
    } else if let Some(h) = header_host {
        h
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

    let safe_token = if is_authorized {
        conf.token.as_str()
    } else {
        ""
    };

    let shortcut_config = json!({
        "token": safe_token,
        "host": target_host,
        "ip": effective_host,
        "port": conf.port.to_string(),
        "device_name": conf.device_name
    });

    let config_str = shortcut_config.to_string();
    let encoded_config = urlencoding::encode(&config_str);
    let shortcut_deep_link = format!(
        "shortcuts://run-shortcut?name=Drop%20Bridge&input=text&text={}",
        encoded_config
    );

    let shortcut_install_url = conf
        .shortcut_url
        .as_deref()
        .unwrap_or(DEFAULT_SHORTCUT_ICLOUD_URL);

    let all_endpoints = crate::config::AppConfig::get_available_endpoints();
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
        endpoint_selector.push_str(r#"<div style="margin:14px 0;background:var(--surface);padding:10px 14px;border-radius:12px;border:1px solid var(--border);text-align:left;">"#);
        endpoint_selector.push_str(r#"<div style="font-size:11px;font-weight:600;margin-bottom:8px;color:var(--text-muted);text-transform:uppercase;letter-spacing:0.5px;">Network Endpoint (Tailscale / LAN):</div><div style="display:flex;flex-wrap:wrap;gap:6px;">"#);

        for ep in &available_endpoints {
            let is_active = ep.ip == effective_host;
            let bg = if is_active { "var(--primary)" } else { "rgba(255,255,255,0.06)" };
            let fg = if is_active { "#ffffff" } else { "var(--text)" };
            let border = if is_active { "var(--primary)" } else { "var(--border)" };
            let badge = if ep.is_tailscale { " 🔒 Tailscale" } else { "" };
            let href = format!("?host={}{token_param}&lang={lang_code}", urlencoding::encode(&ep.ip), lang_code = lang.code());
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
            let href = format!("?host={}{token_param}&lang={lang_code}", urlencoding::encode(custom), lang_code = lang.code());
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
    let token_box_display = if is_authorized { "display:none;" } else { "display:block;" };

    let setup_data_json = json!({
        "defaultTab": if default_ios { "ios" } else { "web" },
        "token": safe_token,
        "isAuthorized": is_authorized,
        "clipboardSync": conf.clipboard_sync,
        "strings": {
            "sendFiles": strings.setup_web_send_files,
            "sending": strings.setup_web_sending,
            "sentOk": strings.setup_web_sent_ok,
            "errorPrefix": strings.setup_web_error_prefix,
            "emptyText": strings.setup_web_empty_text,
            "noFiles": strings.setup_web_no_files,
            "invalidToken": strings.setup_web_invalid_token,
            "clipboardDisabled": strings.setup_web_clipboard_disabled,
            "clipboardEmpty": strings.setup_web_clipboard_empty,
            "clipboardCopied": strings.setup_web_clipboard_copied
        }
    })
    .to_string()
    .replace("</", "<\\/");

    let escaped_device_name = html_escape(&conf.device_name);
    let escaped_target_host = html_escape(&target_host);
    let escaped_effective_host = html_escape(&effective_host);
    let escaped_install_url = html_escape(shortcut_install_url);

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="{lang_code}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0, user-scalable=no">
    <title>Drop Bridge</title>
    <style>
        :root {{
            --bg: #0f172a;
            --card-bg: #1e293b;
            --surface: rgba(148, 163, 184, 0.08);
            --text: #f8fafc;
            --text-muted: #94a3b8;
            --primary: #38bdf8;
            --primary-hover: #0284c7;
            --accent: #10b981;
            --danger: #f87171;
            --border: #334155;
        }}
        @media (prefers-color-scheme: light) {{
            :root {{
                --bg: #f1f5f9;
                --card-bg: #ffffff;
                --surface: rgba(15, 23, 42, 0.04);
                --text: #0f172a;
                --text-muted: #64748b;
                --primary: #0284c7;
                --primary-hover: #0369a1;
                --accent: #059669;
                --danger: #dc2626;
                --border: #e2e8f0;
            }}
        }}
        body {{
            font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Segoe UI", Roboto, sans-serif;
            background: var(--bg);
            color: var(--text);
            margin: 0;
            padding: 24px 16px;
            display: flex;
            flex-direction: column;
            align-items: center;
            min-height: 100vh;
            box-sizing: border-box;
        }}
        .card {{
            background: var(--card-bg);
            border: 1px solid var(--border);
            border-radius: 24px;
            padding: 28px 24px;
            max-width: 440px;
            width: 100%;
            box-shadow: 0 10px 25px -5px rgba(0, 0, 0, 0.1), 0 8px 10px -6px rgba(0, 0, 0, 0.1);
            box-sizing: border-box;
        }}
        .lang-picker {{
            display: flex;
            justify-content: flex-end;
            align-items: center;
            flex-wrap: wrap;
            gap: 6px 10px;
            font-size: 13px;
            margin-bottom: 12px;
        }}
        .lang-link {{
            text-decoration: none;
            transition: color 0.15s ease;
        }}
        .lang-sep {{
            color: var(--border);
        }}
        .header {{
            text-align: center;
            margin-bottom: 24px;
        }}
        .badge {{
            display: inline-flex;
            align-items: center;
            gap: 6px;
            background: rgba(16, 185, 129, 0.15);
            color: var(--accent);
            padding: 4px 12px;
            border-radius: 9999px;
            font-size: 13px;
            font-weight: 600;
            margin-bottom: 12px;
        }}
        .dot {{
            width: 8px;
            height: 8px;
            background: var(--accent);
            border-radius: 50%;
        }}
        h1 {{
            font-size: 26px;
            margin: 0 0 6px 0;
            font-weight: 700;
        }}
        p.subtitle {{
            color: var(--text-muted);
            font-size: 15px;
            margin: 0;
        }}
        .info-box {{
            background: rgba(56, 189, 248, 0.08);
            border: 1px solid rgba(56, 189, 248, 0.2);
            border-radius: 16px;
            padding: 16px;
            margin-bottom: 16px;
            font-size: 14px;
        }}
        .info-row {{
            display: flex;
            justify-content: space-between;
            margin-bottom: 6px;
        }}
        .info-row:last-child {{
            margin-bottom: 0;
        }}
        .info-label {{
            color: var(--text-muted);
        }}
        .info-val {{
            font-weight: 600;
            font-family: ui-monospace, Menlo, Consolas, monospace;
        }}
        .tabs {{
            display: grid;
            grid-template-columns: 1fr 1fr;
            gap: 6px;
            background: var(--surface);
            border: 1px solid var(--border);
            border-radius: 14px;
            padding: 4px;
            margin: 16px 0;
        }}
        .tab-btn {{
            border: none;
            background: transparent;
            color: var(--text-muted);
            font-size: 14px;
            font-weight: 600;
            padding: 10px 12px;
            border-radius: 10px;
            cursor: pointer;
            transition: all 0.15s ease;
        }}
        .tab-btn.active {{
            background: var(--primary);
            color: #ffffff;
        }}
        .web-section {{
            background: var(--surface);
            border: 1px solid var(--border);
            border-radius: 16px;
            padding: 16px;
            margin-bottom: 14px;
        }}
        .web-section-title {{
            font-size: 14px;
            font-weight: 700;
            margin: 0 0 10px 0;
        }}
        .token-box {{
            background: rgba(245, 158, 11, 0.1);
            border: 1px solid rgba(245, 158, 11, 0.3);
            border-radius: 14px;
            padding: 14px;
            margin-bottom: 14px;
        }}
        .token-label {{
            display: block;
            font-size: 13px;
            font-weight: 600;
            margin-bottom: 6px;
        }}
        .token-input {{
            width: 100%;
            box-sizing: border-box;
            padding: 10px 12px;
            border-radius: 10px;
            border: 1px solid var(--border);
            background: var(--card-bg);
            color: var(--text);
            font-size: 14px;
            font-family: ui-monospace, Menlo, Consolas, monospace;
        }}
        .token-hint {{
            font-size: 12px;
            color: var(--text-muted);
            margin-top: 6px;
        }}
        .sr-only {{
            position: absolute;
            width: 1px;
            height: 1px;
            padding: 0;
            margin: -1px;
            overflow: hidden;
            clip: rect(0, 0, 0, 0);
            border: 0;
        }}
        .dropzone {{
            display: block;
            border: 2px dashed var(--border);
            border-radius: 12px;
            padding: 22px 14px;
            text-align: center;
            color: var(--text-muted);
            font-size: 14px;
            cursor: pointer;
            transition: border-color 0.15s ease, background 0.15s ease;
            margin-bottom: 10px;
        }}
        .dropzone:hover,
        .dropzone.drag-over {{
            border-color: var(--primary);
            background: rgba(56, 189, 248, 0.08);
            color: var(--text);
        }}
        .file-list {{
            display: flex;
            flex-direction: column;
            gap: 6px;
            margin-bottom: 10px;
        }}
        .file-item {{
            display: flex;
            justify-content: space-between;
            align-items: center;
            gap: 8px;
            font-size: 13px;
            padding: 6px 10px;
            border-radius: 8px;
            background: var(--card-bg);
            border: 1px solid var(--border);
        }}
        .file-name {{
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
        }}
        .file-size {{
            color: var(--text-muted);
            font-size: 12px;
            flex-shrink: 0;
        }}
        .progress-wrap {{
            align-items: center;
            gap: 10px;
            margin-bottom: 10px;
            font-size: 12px;
            color: var(--text-muted);
        }}
        .progress-track {{
            flex: 1;
            height: 8px;
            border-radius: 9999px;
            background: var(--card-bg);
            border: 1px solid var(--border);
            overflow: hidden;
        }}
        .progress-bar {{
            height: 100%;
            width: 0%;
            background: var(--primary);
            transition: width 0.1s linear;
        }}
        .textarea {{
            width: 100%;
            box-sizing: border-box;
            padding: 10px 12px;
            border-radius: 12px;
            border: 1px solid var(--border);
            background: var(--card-bg);
            color: var(--text);
            font-family: inherit;
            font-size: 14px;
            resize: vertical;
            margin-bottom: 10px;
        }}
        .btn-row {{
            display: grid;
            grid-template-columns: 1fr 1fr;
            gap: 8px;
        }}
        .btn-row .btn {{
            margin-bottom: 0;
            font-size: 14px;
            padding: 12px 10px;
        }}
        .status-msg {{
            font-size: 13px;
            margin-top: 8px;
            min-height: 18px;
            word-break: break-word;
        }}
        .status-msg.ok {{
            color: var(--accent);
        }}
        .status-msg.err {{
            color: var(--danger);
        }}
        #clipboard-image-preview img {{
            max-width: 100%;
            border-radius: 10px;
            margin-top: 8px;
            border: 1px solid var(--border);
        }}
        .quickshare-box {{
            background: rgba(16, 185, 129, 0.08);
            border: 1px solid rgba(16, 185, 129, 0.25);
            border-radius: 16px;
            padding: 14px 16px;
            font-size: 13px;
            line-height: 1.5;
            color: var(--text-muted);
        }}
        .quickshare-box strong {{
            display: block;
            color: var(--text);
            margin-bottom: 4px;
        }}
        .btn {{
            display: block;
            width: 100%;
            padding: 14px 18px;
            border-radius: 14px;
            font-size: 16px;
            font-weight: 600;
            text-align: center;
            text-decoration: none;
            box-sizing: border-box;
            margin-bottom: 12px;
            transition: all 0.2s ease;
            cursor: pointer;
            border: none;
        }}
        .btn:disabled {{
            opacity: 0.6;
            cursor: not-allowed;
        }}
        .btn-primary {{
            background: var(--primary);
            color: #ffffff;
        }}
        .btn-primary:active {{
            transform: scale(0.98);
            background: var(--primary-hover);
        }}
        .btn-secondary {{
            background: rgba(148, 163, 184, 0.15);
            color: var(--text);
        }}
        .btn-secondary:active {{
            transform: scale(0.98);
        }}
        .btn-outline {{
            background: transparent;
            color: var(--primary);
            border: 1px solid var(--border);
            font-size: 14px;
            padding: 10px 14px;
        }}
        .btn-outline:active {{
            transform: scale(0.98);
            background: rgba(56, 189, 248, 0.1);
        }}
        .instructions {{
            margin-top: 20px;
            border-top: 1px solid var(--border);
            padding-top: 16px;
            font-size: 13px;
            color: var(--text-muted);
            line-height: 1.5;
        }}
    </style>
</head>
<body>
    <div class="card">
        <div class="lang-picker">
            {lang_links}
        </div>
        <div class="header">
            <div class="badge"><div class="dot"></div> {badge_text} &bull; v{app_version}</div>
            <h1>Drop Bridge</h1>
            <p class="subtitle">{connection_prefix} <strong>{device_name}</strong></p>
        </div>

        <div class="info-box">
            <div class="info-row"><span class="info-label">{label_version}</span> <span class="info-val">v{app_version}</span></div>
            <div class="info-row"><span class="info-label">{label_mdns}</span> <span class="info-val">{target_host}</span></div>
            <div class="info-row"><span class="info-label">{label_lan}</span> <span class="info-val">{effective_host}:{port}</span></div>
            <div class="info-row"><span class="info-label">{label_security}</span> <span class="info-val">{auth_status}</span></div>
        </div>

        {endpoint_selector}

        <div class="tabs" role="tablist">
            <button type="button" id="tab-web" class="{tab_web_class}" role="tab" aria-selected="{tab_web_selected}">{tab_android}</button>
            <button type="button" id="tab-ios" class="{tab_ios_class}" role="tab" aria-selected="{tab_ios_selected}">{tab_ios}</button>
        </div>

        <div id="panel-web" style="{panel_web_display}">
            <div class="token-box" style="{token_box_display}">
                <label for="token-input" class="token-label">{web_token_label}</label>
                <input type="password" id="token-input" class="token-input" placeholder="{web_token_placeholder}" autocomplete="off">
                <div class="token-hint">{web_auth_required}</div>
            </div>

            <div class="web-section">
                <div class="web-section-title">{web_files_title}</div>
                <label for="file-input" class="dropzone" id="dropzone">
                    {web_drop_hint}
                    <input type="file" id="file-input" class="sr-only" multiple>
                </label>
                <div id="file-list" class="file-list"></div>
                <div id="upload-progress-wrap" class="progress-wrap" style="display:none;">
                    <div class="progress-track"><div id="upload-progress-bar" class="progress-bar"></div></div>
                    <span id="upload-progress-text">0%</span>
                </div>
                <button type="button" id="btn-send-files" class="btn btn-primary" style="margin-bottom:0;">{web_send_files}</button>
                <div id="upload-status" class="status-msg" role="status" aria-live="polite"></div>
            </div>

            <div class="web-section">
                <div class="web-section-title">{web_clipboard_title}</div>
                <textarea id="clipboard-text" class="textarea" rows="3" placeholder="{web_clipboard_placeholder}"></textarea>
                <div class="btn-row">
                    <button type="button" id="btn-send-text" class="btn btn-primary">{web_send_text}</button>
                    <button type="button" id="btn-get-clipboard" class="btn btn-secondary">{web_get_clipboard}</button>
                </div>
                <div id="clipboard-status" class="status-msg" role="status" aria-live="polite"></div>
                <div id="clipboard-image-preview" style="display:none;"></div>
            </div>

            <div class="quickshare-box">
                <strong>{web_quickshare_title}</strong>
                {web_quickshare_body}
            </div>
        </div>

        <div id="panel-ios" style="{panel_ios_display}">
            <a href="{shortcut_install_url}" class="btn btn-primary">
                {btn_install}
            </a>

            <a href="{shortcut_deep_link}" class="btn btn-secondary">
                {btn_connect}
            </a>

            <div class="instructions">
                <strong>{instructions_title}</strong><br>
                {step1}<br>
                {step2}<br>
                {step3}
            </div>
        </div>
    </div>
    <script id="setup-data" type="application/json">{setup_data_json}</script>
    <script>{setup_script}</script>
</body>
</html>"#,
        lang_code = lang.code(),
        lang_links = lang_links,
        badge_text = strings.setup_online_badge,
        app_version = env!("CARGO_PKG_VERSION"),
        label_version = strings.setup_version,
        connection_prefix = strings.setup_connection_with,
        device_name = escaped_device_name,
        label_mdns = strings.setup_host_mdns,
        target_host = escaped_target_host,
        label_lan = strings.setup_lan_ip,
        effective_host = escaped_effective_host,
        port = conf.port,
        label_security = strings.setup_security,
        auth_status = if is_authorized {
            strings.setup_authenticated
        } else {
            strings.setup_pending
        },
        endpoint_selector = endpoint_selector,
        tab_web_class = tab_web_class,
        tab_ios_class = tab_ios_class,
        tab_web_selected = tab_web_selected,
        tab_ios_selected = tab_ios_selected,
        tab_android = strings.setup_tab_android,
        tab_ios = strings.setup_tab_ios,
        panel_web_display = panel_web_display,
        panel_ios_display = panel_ios_display,
        token_box_display = token_box_display,
        web_token_label = strings.setup_web_token_label,
        web_token_placeholder = strings.setup_web_token_placeholder,
        web_auth_required = strings.setup_web_auth_required,
        web_files_title = strings.setup_web_files_title,
        web_drop_hint = strings.setup_web_drop_hint,
        web_send_files = strings.setup_web_send_files,
        web_clipboard_title = strings.setup_web_clipboard_title,
        web_clipboard_placeholder = strings.setup_web_clipboard_placeholder,
        web_send_text = strings.setup_web_send_text,
        web_get_clipboard = strings.setup_web_get_clipboard,
        web_quickshare_title = strings.setup_web_quickshare_title,
        web_quickshare_body = strings.setup_web_quickshare_body,
        shortcut_install_url = escaped_install_url,
        btn_install = strings.setup_btn_install,
        shortcut_deep_link = shortcut_deep_link,
        btn_connect = strings.setup_btn_connect,
        instructions_title = strings.setup_instructions_title,
        step1 = strings.setup_step1,
        step2 = strings.setup_step2,
        step3 = strings.setup_step3,
        setup_data_json = setup_data_json,
        setup_script = SETUP_SCRIPT
    );

    Html(html)
}

pub async fn pair_url_handler(State(state): State<AppState>) -> Json<Value> {
    let conf = state.config.read().await;
    let primary_host = conf.resolve_primary_host();

    let url = QrManager::pairing_url(&primary_host, conf.port, &conf.token);

    Json(json!({
        "device_name": conf.device_name,
        "ip": primary_host,
        "port": conf.port,
        "url": url,
        "token": conf.token,
        "custom_host": conf.custom_host,
        "endpoints": crate::config::AppConfig::get_available_endpoints()
    }))
}

pub async fn qr_image_handler(State(state): State<AppState>) -> Result<Response, StatusCode> {
    let conf = state.config.read().await;
    let primary_host = conf.resolve_primary_host();

    let url = QrManager::pairing_url(&primary_host, conf.port, &conf.token);
    let png_bytes =
        QrManager::render_png(&url, 300).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(([(header::CONTENT_TYPE, "image/png")], png_bytes).into_response())
}

pub async fn shortcut_download_handler() -> impl IntoResponse {
    let bytes = include_bytes!("../../resources/shortcut/Drop_Bridge.shortcut");
    (
        [
            (header::CONTENT_TYPE, "application/x-apple-shortcut"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"Drop Bridge.shortcut\"",
            ),
        ],
        bytes.as_slice(),
    )
}

/// Redirects `GET /` (with optional setup query parameters) to `/setup`.
pub async fn root_redirect_handler(Query(query): Query<SetupQuery>) -> Redirect {
    let mut params = Vec::new();
    if let Some(t) = query.token.filter(|v| !v.is_empty()) {
        params.push(format!("token={}", urlencoding::encode(&t)));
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
            quickshare_enabled: true,
            quickshare_visibility: crate::config::QuickShareVisibility::Visible,
            quickshare_auto_accept: false,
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
    async fn test_root_redirects_to_setup_preserving_token() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(res.headers().get(header::LOCATION).unwrap(), "/setup");

        let res_with_token = app
            .oneshot(
                Request::builder()
                    .uri("/?token=my_secret_123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_with_token.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            res_with_token.headers().get(header::LOCATION).unwrap(),
            "/setup?token=my_secret_123"
        );
    }

    #[tokio::test]
    async fn test_setup_page_defaults_to_web_tab_for_android_user_agent() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/setup?token=my_secret_123")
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
        assert!(html.contains("/api/v1/upload"));
        assert!(html.contains("/api/v1/clipboard"));
        assert!(html.contains("Quick Share"));
    }

    #[tokio::test]
    async fn test_setup_page_defaults_to_ios_tab_for_iphone_user_agent() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/setup?token=my_secret_123")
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
        assert!(html.contains("shortcuts://run-shortcut"));
        assert!(html.contains("my_secret_123"));
    }

    #[tokio::test]
    async fn test_setup_page_does_not_leak_token_when_unauthorized() {
        let (state, _) = AppState::new(test_config());
        let app = create_router(state);

        for uri in ["/setup", "/setup?token=wrong_token"] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
            let html = String::from_utf8(body.to_vec()).unwrap();
            assert!(
                !html.contains("my_secret_123"),
                "secret token leaked on unauthorized request to {uri}"
            );
        }
    }
}
