//! Tauri commands for managing local Web transfer and connecting to peer Web transfer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, COOKIE, SET_COOKIE};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::commands::lan::current_lan_port;
use crate::error::AppError;
use crate::services::web_transfer::{
    unique_target_path, validate_transfer_filename, WebFileSource, WebFileView, WebTransferState,
    WebUploadView,
};

const REMOTE_CHUNK_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebTransferStatus {
    pub enabled: bool,
    pub port: u16,
    pub addresses: Vec<String>,
    pub pairing_code: String,
    pub expires_at: u64,
    pub active_sessions: usize,
    pub receive_dir: String,
    pub active_uploads: Vec<WebUploadView>,
}

fn build_status(app: &AppHandle, web: &WebTransferState) -> WebTransferStatus {
    let port = current_lan_port(app);
    let enabled = web.is_enabled();
    let addresses = if enabled {
        crate::lan_discovery::local_addresses()
            .into_iter()
            .map(|ip| match ip {
                std::net::IpAddr::V4(v4) => format!("http://{v4}:{port}/transfer"),
                std::net::IpAddr::V6(v6) => format!("http://[{v6}]:{port}/transfer"),
            })
            .collect()
    } else {
        Vec::new()
    };
    let (pairing_code, expires_at) = web.current_pairing_code();
    WebTransferStatus {
        enabled,
        port,
        addresses,
        pairing_code,
        expires_at,
        active_sessions: web.active_session_count(),
        receive_dir: web.receive_dir().to_string_lossy().to_string(),
        active_uploads: web.active_uploads(),
    }
}

#[tauri::command]
pub fn web_transfer_status(
    app: AppHandle,
    web: State<'_, Arc<WebTransferState>>,
) -> WebTransferStatus {
    build_status(&app, &web)
}

#[tauri::command]
pub fn web_transfer_set_enabled(
    app: AppHandle,
    web: State<'_, Arc<WebTransferState>>,
    enabled: bool,
) -> WebTransferStatus {
    web.set_enabled(enabled);
    build_status(&app, &web)
}

#[tauri::command]
pub fn web_transfer_refresh_code(
    app: AppHandle,
    web: State<'_, Arc<WebTransferState>>,
) -> WebTransferStatus {
    if web.is_enabled() {
        web.rotate_code();
        web.emit_updated(true);
    }
    build_status(&app, &web)
}

#[tauri::command]
pub fn web_transfer_revoke_sessions(
    app: AppHandle,
    web: State<'_, Arc<WebTransferState>>,
) -> WebTransferStatus {
    web.revoke_all_sessions();
    web.emit_updated(true);
    build_status(&app, &web)
}

#[tauri::command]
pub async fn web_transfer_list_files(
    web: State<'_, Arc<WebTransferState>>,
) -> Result<Vec<WebFileView>, AppError> {
    Ok(web
        .list_files()
        .await
        .into_iter()
        .map(|entry| entry.view())
        .collect())
}

#[tauri::command]
pub async fn web_transfer_import_files(
    web: State<'_, Arc<WebTransferState>>,
    paths: Vec<String>,
) -> Result<Vec<WebFileView>, AppError> {
    let receive_dir = web.receive_dir();
    tokio::fs::create_dir_all(&receive_dir)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;

    let mut imported = Vec::new();
    for raw in paths {
        let staged = stage_picked_file(&raw)?;
        let src = staged.path.as_path();
        let metadata = tokio::fs::metadata(src)
            .await
            .map_err(|error| AppError::Io(error.to_string()))?;
        if !metadata.is_file() {
            continue;
        }
        let raw_name = src
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| AppError::InvalidInput("invalid source filename".into()))?;
        let name = validate_transfer_filename(raw_name).map_err(AppError::InvalidInput)?;
        let dest = unique_target_path(&receive_dir, &name);
        tokio::fs::copy(src, &dest)
            .await
            .map_err(|error| AppError::Io(error.to_string()))?;
        imported.push(
            dest.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&name)
                .to_string(),
        );
    }

    let files = web.list_files().await;
    web.emit_updated(true);
    Ok(files
        .into_iter()
        .filter(|entry| {
            entry.source == WebFileSource::Received && imported.iter().any(|n| n == &entry.name)
        })
        .map(|entry| entry.view())
        .collect())
}

#[tauri::command]
pub async fn web_transfer_delete_received(
    web: State<'_, Arc<WebTransferState>>,
    id: String,
) -> Result<(), AppError> {
    if web.lookup_file(&id).is_none() {
        let _ = web.list_files().await;
    }
    let Some(entry) = web.lookup_file(&id) else {
        return Err(AppError::NotFound("file not found".into()));
    };
    if entry.source != WebFileSource::Received {
        return Err(AppError::InvalidInput(
            "only received WebTransfer files can be removed here".into(),
        ));
    }
    let receive_dir = std::fs::canonicalize(web.receive_dir())
        .map_err(|error| AppError::Io(error.to_string()))?;
    let target =
        std::fs::canonicalize(&entry.path).map_err(|error| AppError::Io(error.to_string()))?;
    if !target.starts_with(&receive_dir) || !target.is_file() {
        return Err(AppError::InvalidInput("file is outside WebTransfer directory".into()));
    }
    tokio::fs::remove_file(&target)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;
    let _ = web.list_files().await;
    web.emit_updated(true);
    Ok(())
}

// ── In-app client connecting to another Rayload's Web Transfer ───────

#[derive(Clone)]
struct RemoteWebSessionEntry {
    base_url: String,
    cookie: String,
}

#[derive(Default)]
pub struct RemoteWebClientState {
    sessions: Mutex<HashMap<String, RemoteWebSessionEntry>>,
}

/// A picked file whose Android `content://` URI was staged in the app cache.
/// Dropping the value removes the staged file and its per-file directory.
struct PickedTransferFile {
    path: PathBuf,
    staging_dir: Option<PathBuf>,
}

impl Drop for PickedTransferFile {
    fn drop(&mut self) {
        if let Some(dir) = &self.staging_dir {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_dir(dir);
        }
    }
}

fn stage_picked_file(raw: &str) -> Result<PickedTransferFile, AppError> {
    if raw.starts_with("content://") {
        #[cfg(target_os = "android")]
        {
            let path = crate::commands::fs::copy_content_uri_to_cache(raw)?;
            let staging_dir = path.parent().map(PathBuf::from);
            return Ok(PickedTransferFile {
                path,
                staging_dir,
            });
        }
        #[cfg(not(target_os = "android"))]
        {
            return Err(AppError::InvalidInput(
                "content URI paths are only supported on Android".into(),
            ));
        }
    }
    Ok(PickedTransferFile {
        path: PathBuf::from(raw),
        staging_dir: None,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteWebSession {
    pub session_id: String,
    pub base_url: String,
    pub files: Vec<WebFileView>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteFilesPayload {
    files: Vec<RemoteWebFileDto>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteWebFileDto {
    id: String,
    name: String,
    size: u64,
    source: String,
}

impl From<RemoteWebFileDto> for WebFileView {
    fn from(value: RemoteWebFileDto) -> Self {
        Self {
            id: value.id,
            name: value.name,
            size: value.size,
            source: if value.source == "task" {
                WebFileSource::Task
            } else {
                WebFileSource::Received
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteWebProgress {
    pub session_id: String,
    pub direction: &'static str,
    pub name: String,
    pub transferred: u64,
    pub total: u64,
    pub done: bool,
}

fn normalize_web_base_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("target address is empty".into()));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('[') {
        format!("http://{trimmed}")
    } else if trimmed.matches(':').count() > 1 {
        format!("http://[{trimmed}]")
    } else {
        format!("http://{trimmed}")
    };
    let mut url = url::Url::parse(&with_scheme)
        .map_err(|_| AppError::InvalidInput("invalid target URL".into()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(AppError::InvalidInput("invalid target URL".into()));
    }
    if url.port().is_none() {
        let _ = url.set_port(Some(crate::lan_client::API_PORT));
    }
    url.set_path("");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string().trim_end_matches('/').to_string())
}

fn remote_http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| AppError::Lan(error.to_string()))
}

#[tauri::command]
pub async fn web_transfer_remote_connect(
    clients: State<'_, RemoteWebClientState>,
    address: String,
    code: String,
) -> Result<RemoteWebSession, AppError> {
    let base_url = normalize_web_base_url(&address)?;
    let code = code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return Err(AppError::InvalidInput("pairing code is required".into()));
    }

    let client = remote_http_client()?;
    let response = client
        .post(format!("{base_url}/api/v1/web/session"))
        .header("X-Rayload-Web", "1")
        .json(&serde_json::json!({ "code": code }))
        .send()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;

    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|val| val["error"].as_str().map(str::to_string))
            .unwrap_or_else(|| format!("target returned HTTP {status}"));
        return Err(AppError::Lan(message));
    }

    let cookie = response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|raw| raw.split(';').next())
        .find(|pair| pair.trim_start().starts_with("rayload_web_session="))
        .map(|pair| pair.trim().to_string())
        .ok_or_else(|| AppError::Lan("target did not issue a web session cookie".into()))?;

    let files = fetch_remote_files(&client, &base_url, &cookie).await?;
    let session_id = uuid::Uuid::new_v4().to_string();
    clients
        .sessions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(
            session_id.clone(),
            RemoteWebSessionEntry {
                base_url: base_url.clone(),
                cookie,
            },
        );

    Ok(RemoteWebSession {
        session_id,
        base_url,
        files,
    })
}

async fn fetch_remote_files(
    client: &reqwest::Client,
    base_url: &str,
    cookie: &str,
) -> Result<Vec<WebFileView>, AppError> {
    let response = client
        .get(format!("{base_url}/api/v1/web/files"))
        .header(COOKIE, cookie)
        .send()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    if !response.status().is_success() {
        return Err(AppError::Lan(format!(
            "failed to list remote files (HTTP {})",
            response.status().as_u16()
        )));
    }
    let payload: RemoteFilesPayload = response
        .json()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    Ok(payload.files.into_iter().map(WebFileView::from).collect())
}

fn get_remote_session(
    clients: &RemoteWebClientState,
    session_id: &str,
) -> Result<RemoteWebSessionEntry, AppError> {
    clients
        .sessions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(session_id)
        .cloned()
        .ok_or_else(|| AppError::NotFound("remote web transfer session not found".into()))
}

#[tauri::command]
pub async fn web_transfer_remote_files(
    clients: State<'_, RemoteWebClientState>,
    session_id: String,
) -> Result<Vec<WebFileView>, AppError> {
    let session = get_remote_session(&clients, &session_id)?;
    let client = remote_http_client()?;
    fetch_remote_files(&client, &session.base_url, &session.cookie).await
}

#[tauri::command]
pub async fn web_transfer_remote_upload(
    app: AppHandle,
    clients: State<'_, RemoteWebClientState>,
    session_id: String,
    path: String,
) -> Result<(), AppError> {
    let session = get_remote_session(&clients, &session_id)?;
    let staged = stage_picked_file(&path)?;
    let src = staged.path.as_path();
    let metadata = tokio::fs::metadata(src)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Err(AppError::InvalidInput("selected path is not a file".into()));
    }
    let total = metadata.len();
    let raw_name = src
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::InvalidInput("invalid filename".into()))?;
    let name = validate_transfer_filename(raw_name).map_err(AppError::InvalidInput)?;

    let client = remote_http_client()?;
    let create_res = client
        .post(format!("{}/api/v1/web/uploads", session.base_url))
        .header(COOKIE, &session.cookie)
        .header("X-Rayload-Web", "1")
        .json(&serde_json::json!({ "name": name, "totalSize": total }))
        .send()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    if !create_res.status().is_success() {
        return Err(AppError::Lan(format!(
            "remote upload create failed (HTTP {})",
            create_res.status().as_u16()
        )));
    }
    let created: serde_json::Value = create_res
        .json()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    let upload_id = created["id"]
        .as_str()
        .ok_or_else(|| AppError::Lan("missing upload id".into()))?
        .to_string();

    let mut file = tokio::fs::File::open(src)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;
    let mut offset = 0u64;
    let mut buffer = vec![0u8; REMOTE_CHUNK_BYTES];
    while offset < total {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|error| AppError::Io(error.to_string()))?;
        if read == 0 {
            break;
        }
        let chunk = buffer[..read].to_vec();
        let put_res = client
            .put(format!("{}/api/v1/web/uploads/{upload_id}", session.base_url))
            .header(COOKIE, &session.cookie)
            .header("X-Rayload-Web", "1")
            .header("X-Offset", offset.to_string())
            .body(chunk)
            .send()
            .await
            .map_err(|error| AppError::Lan(error.to_string()))?;
        if !put_res.status().is_success() {
            return Err(AppError::Lan(format!(
                "remote upload chunk failed (HTTP {})",
                put_res.status().as_u16()
            )));
        }
        offset += read as u64;
        let _ = app.emit(
            "web-transfer:remote-progress",
            RemoteWebProgress {
                session_id: session_id.clone(),
                direction: "upload",
                name: name.clone(),
                transferred: offset,
                total,
                done: false,
            },
        );
    }

    let complete_res = client
        .post(format!(
            "{}/api/v1/web/uploads/{upload_id}/complete",
            session.base_url
        ))
        .header(COOKIE, &session.cookie)
        .header("X-Rayload-Web", "1")
        .send()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    if !complete_res.status().is_success() {
        return Err(AppError::Lan(format!(
            "remote upload finalize failed (HTTP {})",
            complete_res.status().as_u16()
        )));
    }
    let _ = app.emit(
        "web-transfer:remote-progress",
        RemoteWebProgress {
            session_id,
            direction: "upload",
            name,
            transferred: total,
            total,
            done: true,
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn web_transfer_remote_download(
    app: AppHandle,
    web: State<'_, Arc<WebTransferState>>,
    clients: State<'_, RemoteWebClientState>,
    session_id: String,
    file_id: String,
    filename: Option<String>,
) -> Result<String, AppError> {
    let session = get_remote_session(&clients, &session_id)?;
    let client = remote_http_client()?;
    let mut response = client
        .get(format!("{}/api/v1/web/files/{file_id}", session.base_url))
        .header(COOKIE, &session.cookie)
        .send()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?;
    if !response.status().is_success() {
        return Err(AppError::Lan(format!(
            "remote download failed (HTTP {})",
            response.status().as_u16()
        )));
    }

    let total = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let header_name = response
        .headers()
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.split("filename*=UTF-8''").nth(1))
        .and_then(|encoded| urlencoding::decode(encoded).ok())
        .map(|decoded| decoded.into_owned());
    let chosen_name = filename
        .filter(|n| !n.trim().is_empty())
        .or(header_name)
        .unwrap_or_else(|| format!("download-{file_id}"));
    let safe_name = validate_transfer_filename(&chosen_name).map_err(AppError::InvalidInput)?;

    let receive_dir = web.receive_dir();
    tokio::fs::create_dir_all(&receive_dir)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;
    let dest_path = unique_target_path(&receive_dir, &safe_name);
    let mut file = tokio::fs::File::create(&dest_path)
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;

    let mut transferred = 0u64;
    let mut last_emit = std::time::Instant::now();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| AppError::Lan(error.to_string()))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|error| AppError::Io(error.to_string()))?;
        transferred += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = std::time::Instant::now();
            let _ = app.emit(
                "web-transfer:remote-progress",
                RemoteWebProgress {
                    session_id: session_id.clone(),
                    direction: "download",
                    name: safe_name.clone(),
                    transferred,
                    total,
                    done: false,
                },
            );
        }
    }
    file.flush()
        .await
        .map_err(|error| AppError::Io(error.to_string()))?;

    let _ = web.list_files().await;
    web.emit_updated(true);
    let _ = app.emit(
        "web-transfer:remote-progress",
        RemoteWebProgress {
            session_id,
            direction: "download",
            name: safe_name,
            transferred,
            total: total.max(transferred),
            done: true,
        },
    );
    Ok(dest_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn web_transfer_remote_disconnect(
    clients: State<'_, RemoteWebClientState>,
    session_id: String,
) -> Result<(), AppError> {
    let removed = clients
        .sessions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&session_id);
    if let Some(session) = removed {
        if let Ok(client) = remote_http_client() {
            let _ = client
                .delete(format!("{}/api/v1/web/session", session.base_url))
                .header(COOKIE, &session.cookie)
                .header("X-Rayload-Web", "1")
                .send()
                .await;
        }
    }
    Ok(())
}
