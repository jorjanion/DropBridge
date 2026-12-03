use crate::config::AppConfig;
use crate::server::AppState;
use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use rand::RngCore;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio_util::io::ReaderStream;

pub const DEFAULT_TICKET_TTL: Duration = Duration::from_secs(60);
pub const MAX_ACTIVE_TICKETS: usize = 200;

#[derive(Clone, Debug, Serialize)]
pub struct SharedFile {
    pub id: String,
    pub filename: String,
    pub size_bytes: u64,
    pub added_at_unix: u64,
    #[serde(skip_serializing)]
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
struct DownloadTicket {
    file_id: String,
    expires_at: Instant,
}

#[derive(Default)]
struct ShareStoreInner {
    files: Vec<SharedFile>,
    tickets: HashMap<String, DownloadTicket>,
    ticket_order: VecDeque<String>,
}

/// Manages files shared from the PC and short-lived single-use download tickets.
pub struct ShareStore {
    inner: Mutex<ShareStoreInner>,
    ticket_ttl: Duration,
}

impl Default for ShareStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ShareStore {
    pub fn new() -> Self {
        Self::with_ticket_ttl(DEFAULT_TICKET_TTL)
    }

    pub fn with_ticket_ttl(ticket_ttl: Duration) -> Self {
        Self {
            inner: Mutex::new(ShareStoreInner::default()),
            ticket_ttl,
        }
    }

    fn generate_file_id() -> String {
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        hex::encode(bytes)
    }

    fn unix_timestamp_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn prune_expired_tickets(inner: &mut ShareStoreInner, now: Instant) {
        inner.tickets.retain(|_, t| t.expires_at > now);
        inner.ticket_order.retain(|k| inner.tickets.contains_key(k));
    }

    /// Adds existing regular files to the share list (updating duplicates by canonical path).
    pub fn add_files(&self, paths: Vec<PathBuf>) -> Vec<SharedFile> {
        let mut added = Vec::new();
        let now_unix = Self::unix_timestamp_now();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());

        for raw_path in paths {
            if !raw_path.is_file() {
                continue;
            }
            let canonical = std::fs::canonicalize(&raw_path).unwrap_or(raw_path);
            let Ok(meta) = std::fs::metadata(&canonical) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let filename = canonical
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "file.bin".to_string());
            let size_bytes = meta.len();

            if let Some(existing) = guard.files.iter_mut().find(|f| f.path == canonical) {
                existing.filename = filename;
                existing.size_bytes = size_bytes;
                existing.added_at_unix = now_unix;
                added.push(existing.clone());
            } else {
                let entry = SharedFile {
                    id: Self::generate_file_id(),
                    filename,
                    size_bytes,
                    added_at_unix: now_unix,
                    path: canonical,
                };
                guard.files.push(entry.clone());
                added.push(entry);
            }
        }

        added
    }

    /// Returns all currently valid shared files, pruning missing ones and refreshing sizes.
    pub fn list_files(&self) -> Vec<SharedFile> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.files.retain_mut(|entry| {
            let Ok(meta) = std::fs::metadata(&entry.path) else {
                return false;
            };
            if !meta.is_file() {
                return false;
            }
            entry.size_bytes = meta.len();
            true
        });
        guard.files.clone()
    }

    /// Removes a file from the share list without deleting the file from disk.
    pub fn remove_file(&self, id: &str) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let before = guard.files.len();
        guard.files.retain(|f| f.id != id);
        let removed = guard.files.len() < before;
        if removed {
            let inner = &mut *guard;
            inner.tickets.retain(|_, t| t.file_id != id);
            inner.ticket_order.retain(|k| inner.tickets.contains_key(k));
        }
        removed
    }

    /// Clears all shared entries and pending download tickets.
    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.files.clear();
        guard.tickets.clear();
        guard.ticket_order.clear();
    }

    /// Creates a short-lived single-use download ticket for an active shared file.
    pub fn create_download_ticket(&self, file_id: &str) -> Option<String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        Self::prune_expired_tickets(&mut guard, now);

        let file_exists = guard
            .files
            .iter()
            .any(|f| f.id == file_id && f.path.is_file());
        if !file_exists {
            return None;
        }

        while guard.tickets.len() >= MAX_ACTIVE_TICKETS {
            if let Some(oldest) = guard.ticket_order.pop_front() {
                guard.tickets.remove(&oldest);
            } else {
                break;
            }
        }

        let ticket = AppConfig::generate_token();
        guard.tickets.insert(
            ticket.clone(),
            DownloadTicket {
                file_id: file_id.to_string(),
                expires_at: now + self.ticket_ttl,
            },
        );
        guard.ticket_order.push_back(ticket.clone());
        Some(ticket)
    }

    /// Atomically redeems a single-use download ticket, returning the target shared file.
    pub fn redeem_download_ticket(&self, ticket: &str) -> Option<SharedFile> {
        if ticket.is_empty() {
            return None;
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        Self::prune_expired_tickets(&mut guard, now);

        let entry = guard.tickets.remove(ticket)?;
        guard.ticket_order.retain(|k| k != ticket);
        if entry.expires_at <= now {
            return None;
        }

        guard
            .files
            .iter()
            .find(|f| f.id == entry.file_id && f.path.is_file())
            .cloned()
    }
}

fn sanitize_header_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '"' && c != '\\')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "file.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

pub async fn list_shared_files_handler(State(state): State<AppState>) -> Json<Value> {
    let files = state.shared_files.list_files();
    Json(json!({
        "status": "success",
        "files": files
    }))
}

pub async fn remove_shared_file_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if state.shared_files.remove_file(&id) {
        Ok(Json(json!({
            "status": "success",
            "id": id
        })))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "NotFound",
                "message": "Shared file not found"
            })),
        ))
    }
}

pub async fn create_download_ticket_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let Some(ticket) = state.shared_files.create_download_ticket(&id) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "NotFound",
                "message": "Shared file not found"
            })),
        ));
    };

    Ok(Json(json!({
        "status": "success",
        "ticket": ticket,
        "download_url": format!("/api/v1/shared/download/{}", ticket)
    })))
}

pub async fn download_by_ticket_handler(
    State(state): State<AppState>,
    Path(ticket): Path<String>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let Some(shared) = state.shared_files.redeem_download_ticket(&ticket) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "TicketInvalid",
                "message": "Download ticket is invalid, expired, or already used"
            })),
        ));
    };

    let file = tokio::fs::File::open(&shared.path).await.map_err(|e| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "FileOpenError",
                "message": format!("Failed to open shared file: {}", e)
            })),
        )
    })?;

    let size_bytes = file
        .metadata()
        .await
        .map(|m| m.len())
        .unwrap_or(shared.size_bytes);

    let safe_name = sanitize_header_filename(&shared.filename);
    let encoded_name = urlencoding::encode(&safe_name);
    let content_disposition = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        safe_name, encoded_name
    );

    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);

    let mut resp = Response::new(body);
    *resp.status_mut() = StatusCode::OK;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(len_val) = HeaderValue::from_str(&size_bytes.to_string()) {
        headers.insert(header::CONTENT_LENGTH, len_val);
    }
    if let Ok(cd_val) = HeaderValue::from_str(&content_disposition) {
        headers.insert(header::CONTENT_DISPOSITION, cd_val);
    }

    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, QuickShareVisibility};
    use crate::i18n::Language;
    use crate::server::create_router;
    use axum::body::to_bytes;
    use tower::ServiceExt;

    fn test_config() -> AppConfig {
        AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: false,
            play_sound: false,
            open_folder_on_receive: false,
            clipboard_sync: false,
            language: Language::En,
            custom_host: None,
            quickshare_enabled: false,
            quickshare_visibility: QuickShareVisibility::Invisible,
            quickshare_auto_accept: false,
            quickshare_port: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        }
    }

    #[tokio::test]
    async fn test_shared_endpoints_require_auth() {
        let (state, _rx) = AppState::new(test_config());
        let app = create_router(state);

        for (method, uri) in [
            ("GET", "/api/v1/shared"),
            ("POST", "/api/v1/shared/abc/ticket"),
            ("DELETE", "/api/v1/shared/abc"),
        ] {
            let req = axum::http::Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
        }
    }

    #[tokio::test]
    async fn test_list_and_stream_shared_file_with_single_use_ticket() {
        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_share_test_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let file_path = temp_dir.join("hello world.txt");
        let payload = b"DropBridge PC-to-phone test payload\nline 2";
        std::fs::write(&file_path, payload).unwrap();

        let (state, _rx) = AppState::new(test_config());
        let added = state.shared_files.add_files(vec![file_path.clone()]);
        assert_eq!(added.len(), 1);
        let file_id = added[0].id.clone();

        let app = create_router(state);

        let list_req = axum::http::Request::builder()
            .method("GET")
            .uri("/api/v1/shared")
            .header(header::AUTHORIZATION, "Bearer secret123")
            .body(Body::empty())
            .unwrap();
        let list_resp = app.clone().oneshot(list_req).await.unwrap();
        assert_eq!(list_resp.status(), StatusCode::OK);
        let list_body = to_bytes(list_resp.into_body(), usize::MAX).await.unwrap();
        let list_text = String::from_utf8(list_body.to_vec()).unwrap();
        assert!(!list_text.contains(&temp_dir.to_string_lossy().to_string()));
        let list_json: Value = serde_json::from_str(&list_text).unwrap();
        assert_eq!(list_json["files"][0]["id"], file_id);
        assert_eq!(list_json["files"][0]["filename"], "hello world.txt");
        assert_eq!(list_json["files"][0]["size_bytes"], payload.len() as u64);

        let ticket_req = axum::http::Request::builder()
            .method("POST")
            .uri(format!("/api/v1/shared/{}/ticket", file_id))
            .header(header::AUTHORIZATION, "Bearer secret123")
            .body(Body::empty())
            .unwrap();
        let ticket_resp = app.clone().oneshot(ticket_req).await.unwrap();
        assert_eq!(ticket_resp.status(), StatusCode::OK);
        let ticket_json: Value = serde_json::from_slice(
            &to_bytes(ticket_resp.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let download_url = ticket_json["download_url"].as_str().unwrap().to_string();

        // First download succeeds with exact bytes & headers
        let dl_req = axum::http::Request::builder()
            .method("GET")
            .uri(&download_url)
            .body(Body::empty())
            .unwrap();
        let dl_resp = app.clone().oneshot(dl_req).await.unwrap();
        assert_eq!(dl_resp.status(), StatusCode::OK);
        assert_eq!(
            dl_resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/octet-stream"
        );
        assert_eq!(
            dl_resp.headers().get(header::CONTENT_LENGTH).unwrap(),
            &payload.len().to_string()
        );
        let cd = dl_resp
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(cd.contains("hello world.txt"));
        let dl_bytes = to_bytes(dl_resp.into_body(), usize::MAX).await.unwrap();
        assert_eq!(dl_bytes.as_ref(), payload);

        // Second download with same single-use ticket fails with 404
        let replay_req = axum::http::Request::builder()
            .method("GET")
            .uri(&download_url)
            .body(Body::empty())
            .unwrap();
        let replay_resp = app.oneshot(replay_req).await.unwrap();
        assert_eq!(replay_resp.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_expired_download_ticket_returns_none() {
        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_ttl_test_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let file_path = temp_dir.join("sample.bin");
        std::fs::write(&file_path, b"123").unwrap();

        let store = ShareStore::with_ticket_ttl(Duration::from_millis(20));
        let added = store.add_files(vec![file_path]);
        let ticket = store.create_download_ticket(&added[0].id).unwrap();

        std::thread::sleep(Duration::from_millis(40));
        assert!(store.redeem_download_ticket(&ticket).is_none());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_delete_shared_file_keeps_file_on_disk() {
        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_del_test_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let file_path = temp_dir.join("keep_me.txt");
        std::fs::write(&file_path, b"keep").unwrap();

        let (state, _rx) = AppState::new(test_config());
        let added = state.shared_files.add_files(vec![file_path.clone()]);
        let id = added[0].id.clone();

        let app = create_router(state);
        let del_req = axum::http::Request::builder()
            .method("DELETE")
            .uri(format!("/api/v1/shared/{}", id))
            .header(header::AUTHORIZATION, "Bearer secret123")
            .body(Body::empty())
            .unwrap();
        let del_resp = app.clone().oneshot(del_req).await.unwrap();
        assert_eq!(del_resp.status(), StatusCode::OK);
        assert!(file_path.exists());

        let list_req = axum::http::Request::builder()
            .method("GET")
            .uri("/api/v1/shared")
            .header(header::AUTHORIZATION, "Bearer secret123")
            .body(Body::empty())
            .unwrap();
        let list_resp = app.oneshot(list_req).await.unwrap();
        let list_json: Value = serde_json::from_slice(
            &to_bytes(list_resp.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(list_json["files"].as_array().unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
