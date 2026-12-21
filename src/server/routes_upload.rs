use crate::server::{AppState, ServerEvent};
use axum::{
    Json,
    extract::{Multipart, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Default maximum upload size per file (10 GiB).
pub const MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// Default per-chunk read timeout to abort stalled upload streams.
pub const CHUNK_READ_TIMEOUT: Duration = Duration::from_secs(60);

static UNIQUE_PATH_LOCK: Mutex<()> = Mutex::new(());

/// RAII guard that removes a temporary file on drop unless explicitly disarmed.
pub struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    pub fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct UploadedFileResult {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
}

pub async fn upload_handler(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    handle_upload_with_limits(state, multipart, MAX_UPLOAD_BYTES, CHUNK_READ_TIMEOUT).await
}

async fn handle_upload_with_limits(
    state: AppState,
    mut multipart: Multipart,
    max_upload_bytes: u64,
    chunk_timeout: Duration,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let download_dir = {
        let conf = crate::config::read_config(&state.config);
        conf.download_dir.clone()
    };

    if let Err(e) = tokio::fs::create_dir_all(&download_dir).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": "StorageError",
                "message": format!("Failed to create download directory: {}", e)
            })),
        ));
    }

    let mut results = Vec::new();

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "MultipartError",
                "message": format!("Failed to read multipart stream: {}", e)
            })),
        )
    })? {
        let raw_filename = field.file_name().unwrap_or("received_file").to_string();

        let safe_name = sanitize_filename::sanitize(&raw_filename);
        let safe_name = if safe_name.trim().is_empty() {
            "file.bin".to_string()
        } else {
            safe_name
        };

        let temp_filename = format!("{}.part_{}", safe_name, rand::random::<u64>());
        let temp_path = download_dir.join(&temp_filename);

        let mut file = tokio::fs::File::create(&temp_path).await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "DiskWriteError",
                    "message": format!("Failed to create destination file: {}", e)
                })),
            )
        })?;
        let mut temp_guard = TempFileGuard::new(temp_path.clone());

        let mut total_bytes = 0u64;

        // Stream chunks directly from network to disk (O(1) memory usage)
        loop {
            let chunk_result = tokio::time::timeout(chunk_timeout, field.chunk())
                .await
                .map_err(|_| {
                    (
                        StatusCode::REQUEST_TIMEOUT,
                        Json(json!({
                            "error": "UploadTimeout",
                            "message": "Timed out waiting for upload stream data"
                        })),
                    )
                })?
                .map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "error": "StreamReadError",
                            "message": format!("Network error while reading stream: {}", e)
                        })),
                    )
                })?;

            let Some(chunk) = chunk_result else {
                break;
            };

            total_bytes = total_bytes.saturating_add(chunk.len() as u64);
            if total_bytes > max_upload_bytes {
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    Json(json!({
                        "error": "PayloadTooLarge",
                        "message": format!("File exceeds maximum allowed size of {} bytes", max_upload_bytes)
                    })),
                ));
            }

            if let Err(e) = file.write_all(&chunk).await {
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({
                        "error": "DiskWriteError",
                        "message": format!("Error writing chunk to disk: {}", e)
                    })),
                ));
            }
        }

        if let Err(e) = file.flush().await {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "FlushError",
                    "message": format!("Failed to flush file to disk: {}", e)
                })),
            ));
        }

        drop(file);

        // Atomically reserve a unique destination path and rename the temp file into it.
        let target_path = finalize_unique_file(&temp_path, &download_dir, &safe_name).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "AtomicRenameError",
                    "message": format!("Failed to finalize file: {}", e)
                })),
            )
        })?;
        temp_guard.disarm();

        let final_filename = target_path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(&safe_name)
            .to_string();

        // Emit notification event
        let _ = state.event_tx.send(ServerEvent::FileReceived {
            filename: final_filename.clone(),
            path: target_path.clone(),
            size_bytes: total_bytes,
        });

        results.push(UploadedFileResult {
            filename: final_filename,
            path: target_path.to_string_lossy().to_string(),
            size_bytes: total_bytes,
        });
    }

    Ok(Json(json!({
        "status": "success",
        "received_count": results.len(),
        "files": results
    })))
}

fn candidate_path(dir: &Path, filename: &str, counter: usize) -> PathBuf {
    if counter == 0 {
        return dir.join(filename);
    }

    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e))
        .unwrap_or_default();

    dir.join(format!("{} ({}){}", stem, counter, ext))
}

/// Atomically reserves a unique destination path inside `dir` and renames `temp_path` into it.
fn finalize_unique_file(temp_path: &Path, dir: &Path, filename: &str) -> std::io::Result<PathBuf> {
    let _guard = UNIQUE_PATH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut counter = 0usize;
    loop {
        let candidate = candidate_path(dir, filename, counter);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(placeholder) => {
                drop(placeholder);
                if let Err(e) = std::fs::rename(temp_path, &candidate) {
                    let _ = std::fs::remove_file(&candidate);
                    return Err(e);
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                counter += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Resolves a non-colliding destination path if a file already exists.
pub fn resolve_unique_path(dir: &Path, filename: &str) -> PathBuf {
    let mut counter = 0usize;
    loop {
        let candidate = candidate_path(dir, filename, counter);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_unique_path_non_existent() {
        let temp_dir = std::env::temp_dir();
        let unique_name = format!("test_file_{}.txt", rand::random::<u32>());
        let resolved = resolve_unique_path(&temp_dir, &unique_name);
        assert_eq!(resolved, temp_dir.join(&unique_name));
    }

    #[tokio::test]
    async fn test_upload_allows_files_larger_than_2mb() {
        use crate::config::AppConfig;
        use crate::i18n::Language;
        use crate::server::{AppState, create_router};
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use tower::ServiceExt;

        let temp_dir = std::env::temp_dir().join(format!("drop_bridge_test_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: temp_dir.clone(),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: false,
            play_sound: false,
            open_folder_on_receive: false,
            clipboard_sync: false,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        let (state, _rx) = AppState::new(config);
        let router = create_router(state);

        let boundary = "----DropBridgeTestBoundary";
        let payload_size = 3 * 1024 * 1024; // 3 MB (> Axum's 2 MB default limit)
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"large_photo.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend(std::iter::repeat_n(b'a', payload_size));
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/upload")
            .header(header::AUTHORIZATION, "Bearer secret123")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();

        let resp = router.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let saved_path = temp_dir.join("large_photo.jpg");
        assert!(saved_path.exists());
        assert_eq!(std::fs::metadata(&saved_path).unwrap().len(), payload_size as u64);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_temp_file_guard_removes_on_drop_and_preserves_when_disarmed() {
        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_guard_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let drop_path = temp_dir.join("aborted.part_1");
        std::fs::write(&drop_path, b"partial").unwrap();
        {
            let _guard = TempFileGuard::new(drop_path.clone());
        }
        assert!(!drop_path.exists());

        let keep_path = temp_dir.join("completed.part_2");
        std::fs::write(&keep_path, b"complete").unwrap();
        {
            let mut guard = TempFileGuard::new(keep_path.clone());
            guard.disarm();
        }
        assert!(keep_path.exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_concurrent_uploads_same_filename_do_not_overwrite() {
        use crate::config::AppConfig;
        use crate::i18n::Language;
        use crate::server::{AppState, create_router};
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use tower::ServiceExt;

        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_concurrent_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: temp_dir.clone(),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: false,
            play_sound: false,
            open_folder_on_receive: false,
            clipboard_sync: false,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        let (state, _rx) = AppState::new(config);
        let router = create_router(state);

        let upload_count = 8usize;
        let mut handles = Vec::new();
        for i in 0..upload_count {
            let app = router.clone();
            handles.push(tokio::spawn(async move {
                let boundary = "----DropBridgeConcurrentBoundary";
                let payload = format!("payload-{i}");
                let body = format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"same.txt\"\r\nContent-Type: text/plain\r\n\r\n{payload}\r\n--{boundary}--\r\n"
                );
                let req = Request::builder()
                    .method("POST")
                    .uri("/api/v1/upload")
                    .header(header::AUTHORIZATION, "Bearer secret123")
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(body))
                    .unwrap();
                let resp = app.oneshot(req).await.unwrap();
                assert_eq!(resp.status(), StatusCode::OK);
            }));
        }

        for handle in handles {
            handle.await.unwrap();
        }

        let mut contents: Vec<String> = std::fs::read_dir(&temp_dir)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                assert!(
                    !path.to_string_lossy().contains(".part_"),
                    "orphan temp file found: {:?}",
                    path
                );
                std::fs::read_to_string(path).unwrap()
            })
            .collect();
        contents.sort();

        let mut expected: Vec<String> = (0..upload_count).map(|i| format!("payload-{i}")).collect();
        expected.sort();
        assert_eq!(contents, expected);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_upload_exceeding_max_size_returns_413_and_cleans_temp() {
        use crate::config::AppConfig;
        use crate::i18n::Language;
        use crate::server::AppState;
        use axum::Router;
        use axum::body::Body;
        use axum::extract::Multipart;
        use axum::http::{Request, StatusCode, header};
        use axum::routing::post;
        use tower::ServiceExt;

        let temp_dir =
            std::env::temp_dir().join(format!("drop_bridge_limit_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let config = AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: temp_dir.clone(),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: false,
            play_sound: false,
            open_folder_on_receive: false,
            clipboard_sync: false,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        };

        let (state, _rx) = AppState::new(config);
        let app = Router::new()
            .route(
                "/api/v1/upload",
                post(
                    move |axum::extract::State(st): axum::extract::State<AppState>,
                          mp: Multipart| async move {
                        handle_upload_with_limits(st, mp, 16, Duration::from_secs(5)).await
                    },
                ),
            )
            .with_state(state);

        let boundary = "----DropBridgeLimitBoundary";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"too_big.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n01234567890123456789\r\n--{boundary}--\r\n"
        );
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/upload")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();

        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(std::fs::read_dir(&temp_dir).unwrap().count(), 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
