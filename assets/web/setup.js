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
