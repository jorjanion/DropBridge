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

    const STORAGE_KEY = 'dropbridge_device_token';
    const MANUAL_KEY = 'dropbridge_manual_token';
    let activeToken = '';

    const tokenInput = document.getElementById('token-input');
    const tokenBox = document.querySelector('.token-box');
    const authStatusVal = document.getElementById('auth-status-val');
    const pairBanner = document.getElementById('pair-banner');
    const btnIosConnect = document.getElementById('btn-ios-connect');
    const iosAuthStatus = document.getElementById('ios-auth-status');

    function getSavedToken() {
        try {
            const v = localStorage.getItem(STORAGE_KEY);
            if (v) return v;
        } catch (_) {}
        try {
            return sessionStorage.getItem(STORAGE_KEY) || '';
        } catch (_) {
            return '';
        }
    }

    function saveToken(token) {
        try { localStorage.setItem(STORAGE_KEY, token); } catch (_) {}
        try { sessionStorage.setItem(STORAGE_KEY, token); } catch (_) {}
    }

    function clearSavedToken() {
        try { localStorage.removeItem(STORAGE_KEY); } catch (_) {}
        try { sessionStorage.removeItem(STORAGE_KEY); } catch (_) {}
    }

    function getToken() {
        if (activeToken) return activeToken;
        return tokenInput ? tokenInput.value.trim() : '';
    }

    function buildIosDeepLink(token) {
        const cfg = Object.assign({}, data.shortcutConfigBase || {}, { token: token });
        return 'shortcuts://run-shortcut?name=Drop%20Bridge&input=text&text=' + encodeURIComponent(JSON.stringify(cfg));
    }

    function stripPairParamFromUrl() {
        try {
            const url = new URL(window.location.href);
            if (url.searchParams.has('pair')) {
                url.searchParams.delete('pair');
                const qs = url.searchParams.toString();
                window.history.replaceState({}, '', url.pathname + (qs ? '?' + qs : ''));
            }
        } catch (_) {}
    }

    function stripPairFromLinks() {
        try {
            document.querySelectorAll('a.lang-link, #endpoint-selector a').forEach(function (a) {
                const href = a.getAttribute('href');
                if (!href || href.indexOf('pair=') === -1) return;
                const url = new URL(href, window.location.origin);
                url.searchParams.delete('pair');
                const qs = url.searchParams.toString();
                a.setAttribute('href', qs ? '?' + qs : '?');
            });
        } catch (_) {}
    }

    function updateIosConnectTarget() {
        if (!btnIosConnect) return;
        const tok = getToken();
        if (tok) {
            btnIosConnect.setAttribute('href', buildIosDeepLink(tok));
        } else {
            btnIosConnect.setAttribute('href', '#');
        }
    }

    function applyAuthState(token, bannerMsg, isError) {
        activeToken = token || '';
        if (authStatusVal) {
            authStatusVal.textContent = activeToken
                ? (strings.authenticated || 'Authenticated')
                : (strings.pending || 'Pending');
        }
        if (tokenBox) {
            tokenBox.style.display = activeToken ? 'none' : 'block';
        }
        if (pairBanner) {
            if (bannerMsg) {
                pairBanner.textContent = bannerMsg;
                pairBanner.className = 'status-msg ' + (isError ? 'err' : 'ok');
                pairBanner.style.display = 'block';
            } else {
                pairBanner.textContent = '';
                pairBanner.className = 'status-msg';
                pairBanner.style.display = 'none';
            }
        }
        if (activeToken) {
            stripPairFromLinks();
            setStatus(iosAuthStatus, '', false);
            if (typeof loadSharedFiles === 'function') {
                loadSharedFiles();
            }
            if (typeof loadPeers === 'function') {
                loadPeers();
            }
        } else {
            if (typeof renderSharedFiles === 'function') {
                renderSharedFiles([]);
            }
            if (typeof renderPeers === 'function') {
                renderPeers([]);
            }
        }
        updateIosConnectTarget();
    }

    if (tokenInput) {
        try {
            const savedManual = sessionStorage.getItem(MANUAL_KEY);
            if (savedManual) tokenInput.value = savedManual;
        } catch (_) {}
        tokenInput.addEventListener('input', function () {
            try {
                sessionStorage.setItem(MANUAL_KEY, tokenInput.value.trim());
            } catch (_) {}
            updateIosConnectTarget();
            if (tokenInput.value.trim()) {
                setStatus(iosAuthStatus, '', false);
            }
        });
    }

    if (btnIosConnect) {
        btnIosConnect.addEventListener('click', function (e) {
            const tok = getToken();
            if (!tok) {
                e.preventDefault();
                setStatus(iosAuthStatus, strings.iosAuthRequired || 'Scan a fresh QR code or enter a valid token first.', true);
                return;
            }
            btnIosConnect.setAttribute('href', buildIosDeepLink(tok));
            setStatus(iosAuthStatus, '', false);
        });
    }

    async function verifyStoredToken(tok) {
        if (!tok) return false;
        try {
            const resp = await fetch('/api/v1/auth/verify', {
                method: 'GET',
                headers: { 'Authorization': 'Bearer ' + tok }
            });
            return resp.ok;
        } catch (_) {
            return false;
        }
    }

    function deriveDeviceLabel() {
        const ua = navigator.userAgent || '';
        if (/iPhone/i.test(ua)) return 'iPhone';
        if (/iPad/i.test(ua)) return 'iPad';
        if (/Android/i.test(ua)) return 'Android';
        return 'Web Client';
    }

    async function bootstrapPairing() {
        if (data.pairStatus === 'valid' && data.pairToken) {
            stripPairParamFromUrl();
            try {
                const resp = await fetch('/api/v1/pair/redeem', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({
                        pair_token: data.pairToken,
                        device_label: deriveDeviceLabel()
                    })
                });
                if (resp.ok) {
                    const res = await resp.json();
                    if (res && res.token) {
                        saveToken(res.token);
                        applyAuthState(res.token, '', false);
                        return;
                    }
                }
            } catch (_) {}
            const fallback = getSavedToken();
            if (fallback && await verifyStoredToken(fallback)) {
                applyAuthState(fallback, '', false);
                return;
            }
            clearSavedToken();
            applyAuthState('', strings.pairingExpired || 'Pairing link expired or already used.', true);
            return;
        }

        if (data.pairStatus === 'expired') {
            stripPairParamFromUrl();
            const existing = getSavedToken();
            if (existing && await verifyStoredToken(existing)) {
                applyAuthState(existing, '', false);
                return;
            }
            clearSavedToken();
            applyAuthState('', strings.pairingExpired || 'Pairing link expired or already used.', true);
            return;
        }

        const existing = getSavedToken();
        if (existing) {
            if (await verifyStoredToken(existing)) {
                if (data.defaultTab === 'ios') {
                    setTab('web');
                }
                applyAuthState(existing, '', false);
                return;
            }
            clearSavedToken();
        }
        applyAuthState('', '', false);
    }

    bootstrapPairing();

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
                    clearSavedToken();
                    applyAuthState('', '', false);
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

    const sharedFilesList = document.getElementById('shared-files-list');
    const sharedFilesEmpty = document.getElementById('shared-files-empty');
    const sharedStatus = document.getElementById('shared-status');
    const btnRefreshShared = document.getElementById('btn-refresh-shared');

    function renderSharedFiles(files) {
        if (!sharedFilesList || !sharedFilesEmpty) return;
        sharedFilesList.innerHTML = '';
        if (!Array.isArray(files) || files.length === 0) {
            sharedFilesEmpty.style.display = 'block';
            return;
        }
        sharedFilesEmpty.style.display = 'none';
        files.forEach(function (file) {
            const row = document.createElement('div');
            row.className = 'shared-item';

            const meta = document.createElement('div');
            meta.className = 'shared-meta';
            const nameEl = document.createElement('div');
            nameEl.className = 'file-name';
            nameEl.textContent = file.filename;
            const sizeEl = document.createElement('div');
            sizeEl.className = 'file-size';
            sizeEl.textContent = formatSize(file.size_bytes || 0);
            meta.appendChild(nameEl);
            meta.appendChild(sizeEl);

            const dlBtn = document.createElement('button');
            dlBtn.type = 'button';
            dlBtn.className = 'btn-download';
            dlBtn.textContent = strings.downloadBtn || 'Download';
            dlBtn.addEventListener('click', async function () {
                const tok = getToken();
                if (!tok) {
                    setStatus(sharedStatus, strings.invalidToken || 'Missing token', true);
                    return;
                }
                dlBtn.disabled = true;
                setStatus(sharedStatus, '', false);
                try {
                    const resp = await fetch('/api/v1/shared/' + encodeURIComponent(file.id) + '/ticket', {
                        method: 'POST',
                        headers: { 'Authorization': 'Bearer ' + tok }
                    });
                    if (resp.status === 401) {
                        clearSavedToken();
                        applyAuthState('', '', false);
                        setStatus(sharedStatus, strings.invalidToken || 'Invalid token', true);
                    } else if (resp.ok) {
                        const res = await resp.json();
                        if (res && res.download_url) {
                            const a = document.createElement('a');
                            a.href = res.download_url;
                            a.download = file.filename;
                            document.body.appendChild(a);
                            a.click();
                            a.remove();
                        }
                    } else {
                        const errBody = await resp.json().catch(function () { return {}; });
                        setStatus(sharedStatus, (strings.errorPrefix || 'Error:') + ' ' + (errBody.message || ('HTTP ' + resp.status)), true);
                        loadSharedFiles();
                    }
                } catch (e) {
                    setStatus(sharedStatus, (strings.errorPrefix || 'Error:') + ' ' + e.message, true);
                } finally {
                    dlBtn.disabled = false;
                }
            });

            row.appendChild(meta);
            row.appendChild(dlBtn);
            sharedFilesList.appendChild(row);
        });
    }

    async function loadSharedFiles() {
        const tok = getToken();
        if (!tok) {
            renderSharedFiles([]);
            return;
        }
        try {
            const resp = await fetch('/api/v1/shared', {
                method: 'GET',
                headers: { 'Authorization': 'Bearer ' + tok }
            });
            if (resp.status === 401) {
                clearSavedToken();
                applyAuthState('', '', false);
                return;
            }
            if (resp.ok) {
                const payload = await resp.json();
                renderSharedFiles((payload && payload.files) || []);
            }
        } catch (_) {}
    }

    if (btnRefreshShared) {
        btnRefreshShared.addEventListener('click', function () {
            setStatus(sharedStatus, '', false);
            loadSharedFiles();
        });
    }

    setInterval(function () {
        if (document.visibilityState === 'visible' && getToken()) {
            loadSharedFiles();
            loadPeers();
        }
    }, 5000);

    const peersSection = document.getElementById('peers-section');
    const peersList = document.getElementById('peers-list');

    function renderPeers(peers) {
        if (!peersSection || !peersList) return;
        peersList.innerHTML = '';
        if (!Array.isArray(peers) || peers.length === 0) {
            peersSection.style.display = 'none';
            return;
        }
        peersSection.style.display = 'block';
        peers.forEach(function (peer) {
            const row = document.createElement('div');
            row.className = 'shared-item';

            const meta = document.createElement('div');
            meta.className = 'shared-meta';
            const nameEl = document.createElement('div');
            nameEl.className = 'file-name';
            nameEl.textContent = peer.device_name || 'Drop Bridge';
            meta.appendChild(nameEl);

            const openLink = document.createElement('a');
            openLink.className = 'btn-download';
            openLink.style.textDecoration = 'none';
            openLink.textContent = strings.peersOpen || 'Open';
            openLink.href = 'http://' + peer.ip + ':' + peer.port + '/setup';

            row.appendChild(meta);
            row.appendChild(openLink);
            peersList.appendChild(row);
        });
    }

    async function loadPeers() {
        const tok = getToken();
        if (!tok) {
            renderPeers([]);
            return;
        }
        try {
            const resp = await fetch('/api/v1/peers', {
                method: 'GET',
                headers: { 'Authorization': 'Bearer ' + tok }
            });
            if (resp.ok) {
                const payload = await resp.json();
                renderPeers((payload && payload.peers) || []);
            }
        } catch (_) {}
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
                    clearSavedToken();
                    applyAuthState('', '', false);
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
                    clearSavedToken();
                    applyAuthState('', '', false);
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
                            img.src = payload.content.startsWith('data:image/') ? payload.content : ('data:image/png;base64,' + payload.content);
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

    let html = format!(
        r##"<!DOCTYPE html>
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
        .section-header {{
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            margin-bottom: 10px;
        }}
        .section-header .web-section-title {{
            margin: 0;
        }}
        .btn-mini {{
            border: 1px solid var(--border);
            background: var(--card-bg);
            color: var(--text);
            border-radius: 8px;
            padding: 5px 10px;
            font-size: 12px;
            font-weight: 600;
            cursor: pointer;
        }}
        .shared-empty {{
            font-size: 13px;
            color: var(--text-muted);
            line-height: 1.45;
        }}
        .shared-item {{
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 10px;
            padding: 8px 10px;
            border-radius: 10px;
            background: var(--card-bg);
            border: 1px solid var(--border);
        }}
        .shared-meta {{
            min-width: 0;
            flex: 1;
        }}
        .btn-download {{
            flex-shrink: 0;
            border: none;
            border-radius: 8px;
            padding: 7px 12px;
            font-size: 13px;
            font-weight: 600;
            background: var(--primary);
            color: #ffffff;
            cursor: pointer;
        }}
        .btn-download:disabled {{
            opacity: 0.6;
            cursor: not-allowed;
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
            <div class="info-row"><span class="info-label">{label_security}</span> <span class="info-val" id="auth-status-val">{auth_status}</span></div>
        </div>

        <div id="pair-banner" class="status-msg" style="display:none;margin-bottom:12px;text-align:center;" role="alert"></div>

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

            <div class="web-section" id="shared-files-section">
                <div class="section-header">
                    <div class="web-section-title">{web_download_title}</div>
                    <button type="button" id="btn-refresh-shared" class="btn-mini">{web_refresh_btn}</button>
                </div>
                <div id="shared-files-list" class="file-list"></div>
                <div id="shared-files-empty" class="shared-empty">{web_download_empty}</div>
                <div id="shared-status" class="status-msg" role="status" aria-live="polite"></div>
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

            <div class="web-section" id="peers-section" style="display:none;">
                <div class="web-section-title">{web_peers_title}</div>
                <div id="peers-list" class="file-list"></div>
            </div>
        </div>

        <div id="panel-ios" style="{panel_ios_display}">
            <a href="{shortcut_install_url}" class="btn btn-primary">
                {btn_install}
            </a>

            <a href="#" id="btn-ios-connect" class="btn btn-secondary">
                {btn_connect}
            </a>
            <div id="ios-auth-status" class="status-msg" role="status" aria-live="polite"></div>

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
</html>"##,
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
        auth_status = strings.setup_pending,
        endpoint_selector = endpoint_selector,
        tab_web_class = tab_web_class,
        tab_ios_class = tab_ios_class,
        tab_web_selected = tab_web_selected,
        tab_ios_selected = tab_ios_selected,
        tab_android = strings.setup_tab_web,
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
        web_download_title = strings.setup_web_download_title,
        web_refresh_btn = strings.setup_web_refresh_btn,
        web_download_empty = strings.setup_web_download_empty,
        web_clipboard_title = strings.setup_web_clipboard_title,
        web_clipboard_placeholder = strings.setup_web_clipboard_placeholder,
        web_send_text = strings.setup_web_send_text,
        web_get_clipboard = strings.setup_web_get_clipboard,
        web_peers_title = strings.setup_web_peers_title,
        shortcut_install_url = escaped_install_url,
        btn_install = strings.setup_btn_install,
        btn_connect = strings.setup_btn_connect,
        instructions_title = strings.setup_instructions_title,
        step1 = strings.setup_step1,
        step2 = strings.setup_step2,
        step3 = strings.setup_step3,
        setup_data_json = setup_data_json,
        setup_script = SETUP_SCRIPT
    );

    (
        [(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'",
        )],
        Html(html),
    )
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
        assert!(html.contains("/api/v1/upload"));
        assert!(html.contains("/api/v1/clipboard"));
        assert!(html.contains(r#"id="shared-files-list""#));
        assert!(html.contains("/api/v1/shared"));
        assert!(!html.contains("Quick Share"));
        assert!(!html.contains("my_secret_123"));
    }

    #[tokio::test]
    async fn test_setup_page_defaults_to_ios_tab_for_iphone_user_agent() {
        let (state, _) = AppState::new(test_config());
        let pair_token = state.pairing.current_token();
        let app = create_router(state);

        let res = app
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
        assert!(html.contains("shortcuts://run-shortcut"));
        assert!(html.contains(&format!(r#""pairToken":"{pair_token}""#)));
        assert!(!html.contains("my_secret_123"));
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
}
