//! WebDAV download target orchestration service.
//!
//! Coordinates target CRUD, encrypted credential vault access, local staging
//! directory management, post-Aria2 upload/verification/cleanup, cancellation,
//! and startup recovery.

pub mod client;
pub mod vault;

use crate::aria2::types::Aria2Task;
use crate::database::{Database, DatabaseState, TaskWebDavUpload, WebDavTargetRecord};
use crate::error::AppError;
use client::{
    normalize_base_url, normalize_remote_dir, test_connection, upload_and_verify,
    validate_webdav_uris, WebDavCredentials, WebDavTestResult,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{watch, Mutex};
use vault::{PlatformSecretVault, SecretVault};

pub const STAGING_DIR_NAME: &str = ".rayload-staging";
pub const EVENT_UPLOAD_UPDATED: &str = "webdav:upload-updated";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTargetSummary {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub remote_dir: String,
    pub username: String,
    pub has_password: bool,
    pub verify_tls: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTargetInput {
    pub id: Option<String>,
    pub name: String,
    pub base_url: String,
    pub remote_dir: String,
    pub username: String,
    /// `None` keeps existing stored secret on update; `Some("")` clears it.
    pub password: Option<String>,
    #[serde(default = "default_verify_tls")]
    pub verify_tls: bool,
}

fn default_verify_tls() -> bool {
    true
}

pub struct WebDavManager {
    vault: Arc<dyn SecretVault>,
    active_cancels: Mutex<HashMap<String, (u64, watch::Sender<bool>)>>,
    next_attempt_id: std::sync::atomic::AtomicU64,
}

pub struct WebDavState(pub Arc<WebDavManager>);

impl WebDavManager {
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self {
            vault: Arc::new(PlatformSecretVault::new(app_data_dir)),
            active_cancels: Mutex::new(HashMap::new()),
            next_attempt_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    #[cfg(test)]
    pub fn with_vault(vault: Arc<dyn SecretVault>) -> Self {
        Self {
            vault,
            active_cancels: Mutex::new(HashMap::new()),
            next_attempt_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    pub async fn list_targets(&self, db: &Database) -> Result<Vec<WebDavTargetSummary>, AppError> {
        let rows = db.list_webdav_targets().await?;
        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            let has_password = self.vault.has_secret(&row.id).unwrap_or(false);
            summaries.push(WebDavTargetSummary {
                id: row.id,
                name: row.name,
                base_url: row.base_url,
                remote_dir: row.remote_dir,
                username: row.username,
                has_password,
                verify_tls: row.verify_tls,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        Ok(summaries)
    }

    pub async fn save_target(
        &self,
        db: &Database,
        input: WebDavTargetInput,
    ) -> Result<WebDavTargetSummary, AppError> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::InvalidInput("Target name is required".into()));
        }
        let base_url = normalize_base_url(&input.base_url)?.to_string();
        let remote_dir = normalize_remote_dir(&input.remote_dir)?;
        let username = input.username.trim().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        let (id, created_at) = if let Some(existing_id) = input.id.filter(|s| !s.trim().is_empty())
        {
            let existing = db.get_webdav_target(&existing_id).await?;
            let created = existing
                .map(|r| r.created_at)
                .unwrap_or_else(|| now.clone());
            (existing_id, created)
        } else {
            (uuid::Uuid::new_v4().to_string(), now.clone())
        };

        let record = WebDavTargetRecord {
            id: id.clone(),
            name,
            base_url,
            remote_dir,
            username,
            verify_tls: input.verify_tls,
            created_at,
            updated_at: now,
        };
        db.upsert_webdav_target(&record).await?;

        if let Some(password) = input.password {
            if password.is_empty() {
                self.vault.delete_secret(&id)?;
            } else {
                self.vault.set_secret(&id, &password)?;
            }
        }

        let has_password = self.vault.has_secret(&id).unwrap_or(false);
        Ok(WebDavTargetSummary {
            id: record.id,
            name: record.name,
            base_url: record.base_url,
            remote_dir: record.remote_dir,
            username: record.username,
            has_password,
            verify_tls: record.verify_tls,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
    }

    pub async fn delete_target(&self, db: &Database, id: &str) -> Result<bool, AppError> {
        let _ = self.vault.delete_secret(id);
        db.delete_webdav_target(id).await
    }

    pub async fn test_target_input(
        &self,
        db: &Database,
        input: WebDavTargetInput,
    ) -> Result<WebDavTestResult, AppError> {
        let base_url = normalize_base_url(&input.base_url)?;
        let remote_dir = normalize_remote_dir(&input.remote_dir)?;
        let username = input.username.trim().to_string();

        let password = match input.password {
            Some(p) => p,
            None => {
                if let Some(id) = input.id.as_deref() {
                    if db.get_webdav_target(id).await?.is_some() {
                        self.vault.get_secret(id)?.unwrap_or_default()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            }
        };

        let creds = if username.is_empty() && password.is_empty() {
            None
        } else {
            Some(WebDavCredentials { username, password })
        };
        test_connection(&base_url, &remote_dir, creds.as_ref(), input.verify_tls).await
    }

    /// Computes and creates a task-isolated local staging directory under `<base_download_dir>/.rayload-staging/<gid>`.
    pub fn prepare_staging_dir(base_download_dir: &Path, gid: &str) -> Result<PathBuf, AppError> {
        let staging_dir = base_download_dir.join(STAGING_DIR_NAME).join(gid);
        std::fs::create_dir_all(&staging_dir).map_err(|e| AppError::WebDav {
            code: "staging-create-failed".into(),
            message: format!("Failed to prepare local staging directory: {e}"),
        })?;
        Ok(staging_dir)
    }

    /// Binds a new single-file HTTP/FTP task to a WebDAV target before/after Aria2 creation.
    pub async fn bind_task(
        &self,
        db: &Database,
        gid: &str,
        target_id: &str,
        staging_dir: &Path,
        uris: &[String],
    ) -> Result<TaskWebDavUpload, AppError> {
        validate_webdav_uris(uris)?;
        let target = db
            .get_webdav_target(target_id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("WebDAV target not found: {target_id}")))?;
        let upload = TaskWebDavUpload {
            gid: gid.to_string(),
            target_id: target.id,
            target_name: target.name,
            remote_dir: target.remote_dir,
            remote_filename: None,
            staging_path: staging_dir.to_string_lossy().to_string(),
            local_size: 0,
            uploaded_bytes: 0,
            state: "downloading".into(),
            error_code: None,
            error_message: None,
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        db.upsert_task_webdav_upload(&upload).await?;
        Ok(upload)
    }

    /// Cancels any active upload for `gid`, cleans up local staging, and removes the binding.
    /// Never deletes any already-completed remote file.
    pub async fn cancel_and_cleanup(&self, db: &Database, gid: &str) -> Result<(), AppError> {
        if let Some((_, cancel_tx)) = self.active_cancels.lock().await.remove(gid) {
            let _ = cancel_tx.send(true);
        }
        if let Some(upload) = db.get_task_webdav_upload(gid).await? {
            cleanup_staging_path(Path::new(&upload.staging_path));
            db.delete_task_webdav_upload(gid).await?;
        }
        Ok(())
    }

    /// Runs the upload + verification + staging cleanup workflow for a staged local file.
    pub async fn run_upload_for_gid(
        self: &Arc<Self>,
        db: Arc<Database>,
        gid: String,
        staged_file: PathBuf,
        emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync>,
    ) -> Result<TaskWebDavUpload, AppError> {
        let mut upload = db
            .get_task_webdav_upload(&gid)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("No WebDAV upload bound to {gid}")))?;

        let target = match db.get_webdav_target(&upload.target_id).await? {
            Some(t) => t,
            None => {
                upload.state = "failed".into();
                upload.error_code = Some("target-missing".into());
                upload.error_message = Some("Configured WebDAV target was deleted".into());
                upload.updated_at = chrono::Utc::now().to_rfc3339();
                let _ = db.upsert_task_webdav_upload(&upload).await;
                emit(&upload);
                return Err(AppError::NotFound("WebDAV target was deleted".into()));
            }
        };

        let local_size = tokio::fs::metadata(&staged_file)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        let desired_name = staged_file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download.bin")
            .to_string();

        upload.staging_path = staged_file.to_string_lossy().to_string();
        upload.local_size = local_size;
        upload.uploaded_bytes = 0;
        upload.state = "uploading".into();
        upload.error_code = None;
        upload.error_message = None;
        upload.updated_at = chrono::Utc::now().to_rfc3339();
        db.upsert_task_webdav_upload(&upload).await?;
        emit(&upload);

        let (cancel_tx, cancel_rx) = watch::channel(false);
        let attempt_id = self
            .next_attempt_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some((_, previous_tx)) = self
            .active_cancels
            .lock()
            .await
            .insert(gid.clone(), (attempt_id, cancel_tx))
        {
            let _ = previous_tx.send(true);
        }

        // Setup failures must follow the same cleanup and retry path as transfer errors.
        let result = async {
            let base_url = normalize_base_url(&target.base_url)?;
            let password = self.vault.get_secret(&target.id)?.unwrap_or_default();
            let creds = if target.username.is_empty() && password.is_empty() {
                None
            } else {
                Some(WebDavCredentials {
                    username: target.username.clone(),
                    password,
                })
            };

            let emit_progress = emit.clone();
            let upload_snapshot = upload.clone();
            let emit_verifying = emit.clone();
            let verifying_snapshot = upload.clone();
            upload_and_verify(
                &base_url,
                &target.remote_dir,
                &desired_name,
                &staged_file,
                creds.as_ref(),
                target.verify_tls,
                cancel_rx,
                move |sent, total| {
                    let mut progress_row = upload_snapshot.clone();
                    progress_row.uploaded_bytes = sent;
                    progress_row.local_size = total;
                    progress_row.state = "uploading".into();
                    progress_row.updated_at = chrono::Utc::now().to_rfc3339();
                    emit_progress(&progress_row);
                },
                move |total| {
                    let mut verifying_row = verifying_snapshot.clone();
                    verifying_row.uploaded_bytes = total;
                    verifying_row.local_size = total;
                    verifying_row.state = "verifying".into();
                    verifying_row.updated_at = chrono::Utc::now().to_rfc3339();
                    emit_verifying(&verifying_row);
                },
            )
            .await
        }
        .await;

        // Only the still-active attempt may remove its own handle and persist
        // its final state. A worker whose binding was cancelled/deleted or
        // superseded by a newer attempt must never resurrect the deleted row
        // or overwrite the newer attempt.
        let still_current = {
            let mut active = self.active_cancels.lock().await;
            if active
                .get(&gid)
                .is_some_and(|(current_id, _)| *current_id == attempt_id)
            {
                active.remove(&gid);
                true
            } else {
                false
            }
        };
        if !still_current {
            return Err(AppError::WebDav {
                code: "cancelled".into(),
                message: "WebDAV upload was cancelled or superseded".into(),
            });
        }

        // Guard against a race where the binding row was deleted concurrently.
        if db.get_task_webdav_upload(&gid).await?.is_none() {
            return Err(AppError::WebDav {
                code: "cancelled".into(),
                message: "WebDAV upload binding was removed".into(),
            });
        }

        match result {
            Ok(uploaded) => {
                upload.remote_filename = Some(uploaded.remote_filename);
                upload.uploaded_bytes = uploaded.remote_size;
                upload.local_size = uploaded.remote_size;
                upload.state = "completed".into();
                upload.error_code = None;
                upload.error_message = None;
                upload.updated_at = chrono::Utc::now().to_rfc3339();
                db.upsert_task_webdav_upload(&upload).await?;
                // Clean up local staging ONLY after remote verification succeeded.
                cleanup_staging_path(&staged_file);
                emit(&upload);
                Ok(upload)
            }
            Err(err) => {
                let (code, message) = match &err {
                    AppError::WebDav { code, message } => (code.clone(), message.clone()),
                    other => ("upload-failed".into(), other.to_string()),
                };
                if code == "cancelled" {
                    upload.state = "cancelled".into();
                    cleanup_staging_path(&staged_file);
                } else {
                    upload.state = "failed".into();
                }
                upload.error_code = Some(code);
                upload.error_message = Some(message);
                upload.updated_at = chrono::Utc::now().to_rfc3339();
                let _ = db.upsert_task_webdav_upload(&upload).await;
                emit(&upload);
                Err(err)
            }
        }
    }
}

/// Removes a staged file and its parent `<gid>` staging folder if empty/inside `.rayload-staging`.
pub fn cleanup_staging_path(path: &Path) {
    if path.is_file() {
        let _ = std::fs::remove_file(path);
        if let Some(parent) = path.parent() {
            if parent
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some(STAGING_DIR_NAME)
            {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    } else if path.is_dir()
        && path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            == Some(STAGING_DIR_NAME)
    {
        let _ = std::fs::remove_dir_all(path);
    }
}

/// Called from `monitor::process_lifecycle_task` when Aria2 finishes downloading a task.
/// Returns `true` if the task is bound to a WebDAV target (and spawns the background upload).
pub async fn on_aria2_complete(app: &AppHandle, task: &Aria2Task, notify: bool) -> bool {
    let Some(db_state) = app.try_state::<DatabaseState>() else {
        return false;
    };
    let Some(webdav_state) = app.try_state::<WebDavState>() else {
        return false;
    };
    let db = db_state.0.clone();
    if !db.is_ready().await {
        return false;
    }
    let Ok(Some(mut upload)) = db.get_task_webdav_upload(&task.gid).await else {
        return false;
    };
    if upload.state == "completed" || upload.state == "uploading" || upload.state == "verifying" {
        return true;
    }

    // Enforce single-file policy even at completion time.
    if task.bittorrent.is_some() || task.files.len() != 1 {
        upload.state = "failed".into();
        upload.error_code = Some("multi-file-unsupported".into());
        upload.error_message = Some(
            "WebDAV upload skipped: only single-file HTTP/FTP downloads are supported.".into(),
        );
        upload.updated_at = chrono::Utc::now().to_rfc3339();
        let _ = db.upsert_task_webdav_upload(&upload).await;
        let _ = app.emit(EVENT_UPLOAD_UPDATED, &upload);
        return true;
    }

    let staged_file = PathBuf::from(&task.files[0].path);
    let manager = webdav_state.0.clone();
    let app_handle = app.clone();
    let gid = task.gid.clone();
    let task_snapshot = task.clone();
    tokio::spawn(async move {
        let emit_app = app_handle.clone();
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(move |row| {
            let _ = emit_app.emit(EVENT_UPLOAD_UPDATED, row);
        });
        match manager
            .run_upload_for_gid(db, gid.clone(), staged_file, emit)
            .await
        {
            Ok(_) => {
                crate::services::monitor::finalize_deferred_completion(
                    &app_handle,
                    &task_snapshot,
                    notify,
                )
                .await;
            }
            Err(err) => {
                log::warn!("webdav: upload failed gid={gid} error={err}");
            }
        }
    });
    true
}

/// Called when a task is cancelled or removed by the user.
pub async fn on_task_removed(app: &AppHandle, gid: &str) {
    let Some(db_state) = app.try_state::<DatabaseState>() else {
        return;
    };
    let Some(webdav_state) = app.try_state::<WebDavState>() else {
        return;
    };
    if !db_state.0.is_ready().await {
        return;
    }
    if let Err(err) = webdav_state.0.cancel_and_cleanup(&db_state.0, gid).await {
        log::warn!("webdav: cleanup failed for gid={gid}: {err}");
    } else {
        let _ = app.emit(
            EVENT_UPLOAD_UPDATED,
            serde_json::json!({ "gid": gid, "state": "cancelled" }),
        );
    }
}

/// Called when completed/stopped task records are purged in bulk.
/// Cleans terminal WebDAV bindings (`completed`, `failed`, `cancelled`) and their
/// leftover staging folders without interrupting active downloads or uploads.
pub async fn on_purge_task_records(app: &AppHandle) {
    let Some(db_state) = app.try_state::<DatabaseState>() else {
        return;
    };
    let Some(webdav_state) = app.try_state::<WebDavState>() else {
        return;
    };
    if !db_state.0.is_ready().await {
        return;
    }
    let Ok(uploads) = db_state.0.list_task_webdav_uploads().await else {
        return;
    };
    for upload in uploads {
        if matches!(upload.state.as_str(), "completed" | "failed" | "cancelled") {
            if let Err(err) = webdav_state
                .0
                .cancel_and_cleanup(&db_state.0, &upload.gid)
                .await
            {
                log::warn!("webdav: purge cleanup failed for gid={}: {err}", upload.gid);
            } else {
                let _ = app.emit(
                    EVENT_UPLOAD_UPDATED,
                    serde_json::json!({ "gid": upload.gid, "state": "cancelled" }),
                );
            }
        }
    }
}

/// Startup recovery: marks interrupted uploads as retryable failures without deleting
/// active/retryable staged files, and sweeps orphan `.rayload-staging/<gid>` directories
/// that no longer have a database binding.
pub async fn recover_on_startup(app: &AppHandle) {
    let Some(db_state) = app.try_state::<DatabaseState>() else {
        return;
    };
    if !db_state.0.is_ready().await {
        return;
    }
    match db_state.0.recover_interrupted_webdav_uploads().await {
        Ok(0) => {}
        Ok(n) => log::info!("webdav: recovered {n} interrupted uploads into retryable state"),
        Err(err) => log::warn!("webdav: startup recovery failed: {err}"),
    }
    sweep_orphan_staging_dirs(app, &db_state.0).await;
}

async fn sweep_orphan_staging_dirs(app: &AppHandle, db: &Database) {
    let known_gids: std::collections::HashSet<String> = match db.list_task_webdav_uploads().await {
        Ok(rows) => rows.into_iter().map(|r| r.gid).collect(),
        Err(_) => return,
    };

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(prefs) = crate::services::downloads::preferences::load(app) {
        let dir = PathBuf::from(prefs.dir.trim());
        if !dir.as_os_str().is_empty() {
            roots.push(dir);
        }
    }
    if let Ok(dl) = app.path().download_dir() {
        if !roots.contains(&dl) {
            roots.push(dl);
        }
    }

    sweep_orphan_staging_in_roots(&roots, &known_gids);
}

fn sweep_orphan_staging_in_roots(
    roots: &[PathBuf],
    known_gids: &std::collections::HashSet<String>,
) -> usize {
    let mut removed = 0;
    for root in roots {
        let staging_root = root.join(STAGING_DIR_NAME);
        let Ok(entries) = std::fs::read_dir(&staging_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(gid) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !known_gids.contains(gid) {
                log::info!("webdav: removing orphan staging directory gid={gid}");
                if std::fs::remove_dir_all(&path).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Bytes;
    use axum::extract::State as AxumState;
    use axum::http::{HeaderMap, StatusCode, Uri};
    use axum::response::IntoResponse;
    use axum::Router;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::net::TcpListener;
    use vault::InMemorySecretVault;

    #[derive(Clone, Default)]
    struct MockDavState {
        files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        dirs: Arc<Mutex<Vec<String>>>,
        required_auth: Option<String>,
        corrupt_head_length: Arc<AtomicBool>,
        forced_put_status: Arc<Mutex<Option<StatusCode>>>,
    }

    async fn mock_dav_handler(
        AxumState(state): AxumState<MockDavState>,
        method: axum::http::Method,
        uri: Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> impl IntoResponse {
        if let Some(expected) = &state.required_auth {
            let got = headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok());
            if got != Some(expected.as_str()) {
                return (StatusCode::UNAUTHORIZED, HeaderMap::new(), Vec::new());
            }
        }
        let decoded = urlencoding::decode(uri.path())
            .map(|s| s.into_owned())
            .unwrap_or_else(|_| uri.path().to_string());
        let trimmed = decoded.trim_matches('/');
        let key = if trimmed.is_empty() {
            "/".to_string()
        } else {
            format!("/{trimmed}")
        };
        match method.as_str() {
            "OPTIONS" => (StatusCode::OK, HeaderMap::new(), Vec::new()),
            "PROPFIND" => {
                if key == "/" || state.dirs.lock().await.contains(&key) {
                    (StatusCode::MULTI_STATUS, HeaderMap::new(), b"<d:multistatus/>".to_vec())
                } else if let Some(data) = state.files.lock().await.get(&key) {
                    let xml = format!(
                        "<d:multistatus><d:getcontentlength>{}</d:getcontentlength></d:multistatus>",
                        data.len()
                    );
                    (StatusCode::MULTI_STATUS, HeaderMap::new(), xml.into_bytes())
                } else {
                    (StatusCode::NOT_FOUND, HeaderMap::new(), Vec::new())
                }
            }
            "MKCOL" => {
                let mut dirs = state.dirs.lock().await;
                if dirs.contains(&key) {
                    (StatusCode::METHOD_NOT_ALLOWED, HeaderMap::new(), Vec::new())
                } else {
                    dirs.push(key);
                    (StatusCode::CREATED, HeaderMap::new(), Vec::new())
                }
            }
            "HEAD" => {
                if let Some(data) = state.files.lock().await.get(&key) {
                    let mut h = HeaderMap::new();
                    let reported = if state.corrupt_head_length.load(Ordering::SeqCst) {
                        data.len() + 10
                    } else {
                        data.len()
                    };
                    h.insert(
                        axum::http::header::CONTENT_LENGTH,
                        reported.to_string().parse().expect("header"),
                    );
                    (StatusCode::OK, h, Vec::new())
                } else {
                    (StatusCode::NOT_FOUND, HeaderMap::new(), Vec::new())
                }
            }
            "PUT" => {
                if let Some(forced) = *state.forced_put_status.lock().await {
                    return (forced, HeaderMap::new(), Vec::new());
                }
                let mut files = state.files.lock().await;
                let if_none_match = headers
                    .get(axum::http::header::IF_NONE_MATCH)
                    .and_then(|v| v.to_str().ok());
                if if_none_match == Some("*") && files.contains_key(&key) {
                    return (StatusCode::PRECONDITION_FAILED, HeaderMap::new(), Vec::new());
                }
                let existed = files.insert(key, body.to_vec()).is_some();
                let status = if existed {
                    StatusCode::NO_CONTENT
                } else {
                    StatusCode::CREATED
                };
                (status, HeaderMap::new(), Vec::new())
            }
            _ => (StatusCode::METHOD_NOT_ALLOWED, HeaderMap::new(), Vec::new()),
        }
    }

    async fn spawn_mock_dav(state: MockDavState) -> String {
        let app = Router::new()
            .fallback(mock_dav_handler)
            .with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://{}", addr)
    }

    #[tokio::test]
    async fn credential_failure_releases_cancel_handle_and_preserves_staged_file() {
        struct LockedVault;
        impl SecretVault for LockedVault {
            fn set_secret(&self, _: &str, _: &str) -> Result<(), AppError> {
                unreachable!()
            }
            fn get_secret(&self, _: &str) -> Result<Option<String>, AppError> {
                Err(AppError::WebDav {
                    code: "vault-locked".into(),
                    message: "Vault locked".into(),
                })
            }
            fn has_secret(&self, _: &str) -> Result<bool, AppError> {
                Ok(true)
            }
            fn delete_secret(&self, _: &str) -> Result<(), AppError> {
                unreachable!()
            }
        }

        let db = Arc::new(Database::open_in_memory().unwrap());
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(LockedVault)));
        let target = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "NAS".into(),
                    base_url: "https://example.com".into(),
                    remote_dir: "/".into(),
                    username: "alice".into(),
                    password: None,
                    verify_tls: true,
                },
            )
            .await
            .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dir = WebDavManager::prepare_staging_dir(tmp.path(), "gid").unwrap();
        let file = dir.join("file.bin");
        std::fs::write(&file, b"payload").unwrap();
        let uris = ["https://example.com/file.bin".into()];
        manager
            .bind_task(&db, "gid", &target.id, &dir, &uris)
            .await
            .unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let result = manager
            .run_upload_for_gid(
                db.clone(),
                "gid".into(),
                file.clone(),
                Arc::new(move |row| tx.send(row.state.clone()).unwrap()),
            )
            .await;
        assert!(matches!(result, Err(AppError::WebDav { code, .. }) if code == "vault-locked"));
        assert_eq!(rx.try_recv().unwrap(), "uploading");
        assert_eq!(rx.try_recv().unwrap(), "failed");
        let row = db.get_task_webdav_upload("gid").await.unwrap().unwrap();
        assert_eq!(row.state, "failed");
        assert_eq!(row.error_code.as_deref(), Some("vault-locked"));
        assert!(manager.active_cancels.lock().await.is_empty());
        assert_eq!(std::fs::read(file).unwrap(), b"payload");
    }

    #[tokio::test]
    async fn end_to_end_upload_collision_verification_and_cleanup() {
        use base64::Engine;
        let auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode("alice:secret-pass")
        );
        let dav_state = MockDavState {
            required_auth: Some(auth),
            ..Default::default()
        };
        let base_url = spawn_mock_dav(dav_state.clone()).await;

        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));

        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Mock NAS".into(),
                    base_url: base_url.clone(),
                    remote_dir: "/downloads/videos".into(),
                    username: "alice".into(),
                    password: Some("secret-pass".into()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save target");
        assert!(saved.has_password);

        // Wrong password fails with auth-failed
        let bad_test = manager
            .test_target_input(
                &db,
                WebDavTargetInput {
                    id: Some(saved.id.clone()),
                    name: "Mock NAS".into(),
                    base_url: base_url.clone(),
                    remote_dir: "/downloads/videos".into(),
                    username: "alice".into(),
                    password: Some("wrong".into()),
                    verify_tls: true,
                },
            )
            .await;
        assert!(matches!(bad_test, Err(AppError::WebDav { code, .. }) if code == "auth-failed"));

        // Good credentials pass test_connection (dir doesn't exist yet -> remote_dir_exists = false)
        let ok_test = manager
            .test_target_input(
                &db,
                WebDavTargetInput {
                    id: Some(saved.id.clone()),
                    name: "Mock NAS".into(),
                    base_url: base_url.clone(),
                    remote_dir: "/downloads/videos".into(),
                    username: "alice".into(),
                    password: None,
                    verify_tls: true,
                },
            )
            .await
            .expect("test ok");
        assert!(ok_test.ok);
        assert!(!ok_test.remote_dir_exists);
        assert!(ok_test.plain_http_warning);

        // Stage file 1 and upload
        let tmp = tempfile::tempdir().expect("tempdir");
        let staging1 = WebDavManager::prepare_staging_dir(tmp.path(), "gid-1").expect("staging1");
        let file1 = staging1.join("clip.mp4");
        let payload1 = b"hello webdav streaming world!".to_vec();
        std::fs::write(&file1, &payload1).expect("write file1");

        manager
            .bind_task(&db, "gid-1", &saved.id, &staging1, &["https://example.com/clip.mp4".into()])
            .await
            .expect("bind1");

        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});
        let done1 = manager
            .run_upload_for_gid(db.clone(), "gid-1".into(), file1.clone(), emit.clone())
            .await
            .expect("upload1");
        assert_eq!(done1.state, "completed");
        assert_eq!(done1.remote_filename.as_deref(), Some("clip.mp4"));
        assert!(!file1.exists(), "staging file must be removed after verified upload");

        // Stage file 2 with the SAME filename -> auto-resolves to `clip (1).mp4`
        let staging2 = WebDavManager::prepare_staging_dir(tmp.path(), "gid-2").expect("staging2");
        let file2 = staging2.join("clip.mp4");
        std::fs::write(&file2, b"second clip").expect("write file2");
        manager
            .bind_task(&db, "gid-2", &saved.id, &staging2, &["https://example.com/clip.mp4".into()])
            .await
            .expect("bind2");
        let done2 = manager
            .run_upload_for_gid(db.clone(), "gid-2".into(), file2.clone(), emit.clone())
            .await
            .expect("upload2");
        assert_eq!(done2.remote_filename.as_deref(), Some("clip (1).mp4"));
        assert_eq!(
            dav_state.files.lock().await.get("/downloads/videos/clip.mp4"),
            Some(&payload1)
        );
        assert_eq!(
            dav_state.files.lock().await.get("/downloads/videos/clip (1).mp4"),
            Some(&b"second clip".to_vec())
        );

        // Verification mismatch must NOT mark completed and must keep staging file for retry
        dav_state.corrupt_head_length.store(true, Ordering::SeqCst);
        let staging3 = WebDavManager::prepare_staging_dir(tmp.path(), "gid-3").expect("staging3");
        let file3 = staging3.join("verify.bin");
        std::fs::write(&file3, b"123456").expect("write file3");
        manager
            .bind_task(&db, "gid-3", &saved.id, &staging3, &["https://example.com/verify.bin".into()])
            .await
            .expect("bind3");
        let err3 = manager
            .run_upload_for_gid(db.clone(), "gid-3".into(), file3.clone(), emit)
            .await;
        assert!(matches!(err3, Err(AppError::WebDav { code, .. }) if code == "verification-failed"));
        assert!(file3.exists(), "staging file must be kept when verification fails");

        // Cancel & cleanup removes staging file but keeps already-uploaded remote files intact
        manager
            .cancel_and_cleanup(&db, "gid-3")
            .await
            .expect("cancel3");
        assert!(!file3.exists());
        assert!(dav_state.files.lock().await.contains_key("/downloads/videos/clip.mp4"));
    }

    #[tokio::test]
    async fn concurrent_uploads_to_same_target_preserve_all_files() {
        let dav_state = MockDavState::default();
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Concurrent NAS".into(),
                    base_url,
                    remote_dir: "/concurrent".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});

        let mut futs = Vec::new();
        for idx in 1..=3 {
            let gid = format!("cgid-{idx}");
            let staging = WebDavManager::prepare_staging_dir(tmp.path(), &gid).expect("staging");
            let file = staging.join(format!("part-{idx}.bin"));
            std::fs::write(&file, format!("payload-{idx}").as_bytes()).expect("write");
            manager
                .bind_task(
                    &db,
                    &gid,
                    &saved.id,
                    &staging,
                    &[format!("https://example.com/part-{idx}.bin")],
                )
                .await
                .expect("bind");
            let m = manager.clone();
            let d = db.clone();
            let e = emit.clone();
            futs.push(async move { m.run_upload_for_gid(d, gid, file, e).await });
        }

        let results = futures_util::future::join_all(futs).await;
        for res in results {
            let done = res.expect("concurrent upload succeeds");
            assert_eq!(done.state, "completed");
        }
        let files = dav_state.files.lock().await;
        assert_eq!(files.get("/concurrent/part-1.bin"), Some(&b"payload-1".to_vec()));
        assert_eq!(files.get("/concurrent/part-2.bin"), Some(&b"payload-2".to_vec()));
        assert_eq!(files.get("/concurrent/part-3.bin"), Some(&b"payload-3".to_vec()));
    }

    #[tokio::test]
    async fn error_classification_403_507_network_preserves_staging_for_retry() {
        let dav_state = MockDavState::default();
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Error NAS".into(),
                    base_url,
                    remote_dir: "/errors".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let staging = WebDavManager::prepare_staging_dir(tmp.path(), "egid-1").expect("staging");
        let file = staging.join("data.bin");
        std::fs::write(&file, b"retryable payload").expect("write");
        manager
            .bind_task(
                &db,
                "egid-1",
                &saved.id,
                &staging,
                &["https://example.com/data.bin".into()],
            )
            .await
            .expect("bind");
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});

        // 403 Forbidden -> permission-denied, staging file retained
        *dav_state.forced_put_status.lock().await = Some(StatusCode::FORBIDDEN);
        let err_403 = manager
            .run_upload_for_gid(db.clone(), "egid-1".into(), file.clone(), emit.clone())
            .await;
        assert!(matches!(err_403, Err(AppError::WebDav { code, .. }) if code == "permission-denied"));
        assert!(file.exists());

        // 507 Insufficient Storage -> insufficient-storage, staging file retained
        *dav_state.forced_put_status.lock().await = Some(StatusCode::INSUFFICIENT_STORAGE);
        let err_507 = manager
            .run_upload_for_gid(db.clone(), "egid-1".into(), file.clone(), emit.clone())
            .await;
        assert!(matches!(err_507, Err(AppError::WebDav { code, .. }) if code == "insufficient-storage"));
        assert!(file.exists());

        // Clear fault and retry -> succeeds and removes staging file
        *dav_state.forced_put_status.lock().await = None;
        let ok = manager
            .run_upload_for_gid(db.clone(), "egid-1".into(), file.clone(), emit.clone())
            .await
            .expect("retry succeeds");
        assert_eq!(ok.state, "completed");
        assert!(!file.exists());

        // Abrupt connection drop -> network-error, staging file retained
        let drop_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind drop");
        let drop_addr = drop_listener.local_addr().expect("drop addr");
        tokio::spawn(async move {
            if let Ok((stream, _)) = drop_listener.accept().await {
                drop(stream);
            }
        });
        let dead_target = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Drop NAS".into(),
                    base_url: format!("http://{drop_addr}"),
                    remote_dir: "/".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save drop");
        let staging_net = WebDavManager::prepare_staging_dir(tmp.path(), "egid-net").expect("staging");
        let file_net = staging_net.join("net.bin");
        std::fs::write(&file_net, b"keep-me").expect("write");
        manager
            .bind_task(
                &db,
                "egid-net",
                &dead_target.id,
                &staging_net,
                &["https://example.com/net.bin".into()],
            )
            .await
            .expect("bind");
        let err_net = manager
            .run_upload_for_gid(db.clone(), "egid-net".into(), file_net.clone(), emit)
            .await;
        assert!(
            matches!(err_net, Err(AppError::WebDav { ref code, .. }) if code == "network-error"),
            "expected network-error, got: {err_net:?}"
        );
        assert!(file_net.exists());
    }

    #[tokio::test]
    async fn startup_recovery_and_orphan_staging_sweep() {
        let dav_state = MockDavState::default();
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Recovery NAS".into(),
                    base_url,
                    remote_dir: "/recover".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let active_staging = WebDavManager::prepare_staging_dir(tmp.path(), "rec-1").expect("staging");
        let staged_file = active_staging.join("interrupted.zip");
        std::fs::write(&staged_file, b"resumable data").expect("write");

        let orphan_staging = WebDavManager::prepare_staging_dir(tmp.path(), "orphan-999").expect("orphan");
        std::fs::write(orphan_staging.join("junk.tmp"), b"stale").expect("write");

        let mut upload = manager
            .bind_task(
                &db,
                "rec-1",
                &saved.id,
                &active_staging,
                &["https://example.com/interrupted.zip".into()],
            )
            .await
            .expect("bind");
        upload.state = "uploading".into();
        upload.staging_path = staged_file.to_string_lossy().to_string();
        db.upsert_task_webdav_upload(&upload).await.expect("mark uploading");

        // Recover interrupted upload & sweep orphans
        let recovered = db.recover_interrupted_webdav_uploads().await.expect("recover");
        assert_eq!(recovered, 1);
        let known: std::collections::HashSet<String> = db
            .list_task_webdav_uploads()
            .await
            .expect("list")
            .into_iter()
            .map(|r| r.gid)
            .collect();
        let swept = sweep_orphan_staging_in_roots(&[tmp.path().to_path_buf()], &known);
        assert_eq!(swept, 1);
        assert!(!orphan_staging.exists(), "orphan staging folder must be removed");
        assert!(staged_file.exists(), "interrupted staging file must stay for retry");

        let after_recover = db.get_task_webdav_upload("rec-1").await.expect("get").expect("row");
        assert_eq!(after_recover.state, "failed");
        assert_eq!(after_recover.error_code.as_deref(), Some("interrupted"));

        // Retry after recovery succeeds and cleans up staging
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});
        let done = manager
            .run_upload_for_gid(db.clone(), "rec-1".into(), staged_file.clone(), emit)
            .await
            .expect("retry after recovery succeeds");
        assert_eq!(done.state, "completed");
        assert!(!staged_file.exists());
        assert_eq!(
            dav_state.files.lock().await.get("/recover/interrupted.zip"),
            Some(&b"resumable data".to_vec())
        );
    }

    #[tokio::test]
    async fn concurrent_same_name_uploads_use_create_only_and_preserve_both_payloads() {
        let dav_state = MockDavState::default();
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "SameName NAS".into(),
                    base_url,
                    remote_dir: "/same".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});

        let mut futs = Vec::new();
        for (gid, payload) in [("same-1", b"AAA".to_vec()), ("same-2", b"BBB".to_vec())] {
            let staging = WebDavManager::prepare_staging_dir(tmp.path(), gid).expect("staging");
            let file = staging.join("report.bin");
            std::fs::write(&file, &payload).expect("write");
            manager
                .bind_task(
                    &db,
                    gid,
                    &saved.id,
                    &staging,
                    &["https://example.com/report.bin".into()],
                )
                .await
                .expect("bind");
            let m = manager.clone();
            let d = db.clone();
            let e = emit.clone();
            futs.push(async move { m.run_upload_for_gid(d, gid.into(), file, e).await });
        }

        let results = futures_util::future::join_all(futs).await;
        let mut names = Vec::new();
        for res in results {
            let done = res.expect("concurrent same-name upload succeeds");
            assert_eq!(done.state, "completed");
            names.push(done.remote_filename.expect("remote filename"));
        }
        names.sort();
        assert_eq!(names, vec!["report (1).bin", "report.bin"]);

        let files = dav_state.files.lock().await;
        let mut payloads: Vec<Vec<u8>> = [
            files.get("/same/report.bin").cloned().expect("report.bin"),
            files
                .get("/same/report (1).bin")
                .cloned()
                .expect("report (1).bin"),
        ]
        .into();
        payloads.sort();
        assert_eq!(payloads, vec![b"AAA".to_vec(), b"BBB".to_vec()]);
    }

    #[tokio::test]
    async fn ambiguous_overwrite_put_response_preserves_local_staging() {
        let dav_state = MockDavState::default();
        *dav_state.forced_put_status.lock().await = Some(StatusCode::NO_CONTENT);
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Ambiguous NAS".into(),
                    base_url,
                    remote_dir: "/ambig".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let staging = WebDavManager::prepare_staging_dir(tmp.path(), "amb-1").expect("staging");
        let file = staging.join("doc.bin");
        std::fs::write(&file, b"XYZ").expect("write");
        manager
            .bind_task(
                &db,
                "amb-1",
                &saved.id,
                &staging,
                &["https://example.com/doc.bin".into()],
            )
            .await
            .expect("bind");
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});

        let err = manager
            .run_upload_for_gid(db.clone(), "amb-1".into(), file.clone(), emit)
            .await;
        assert!(
            matches!(err, Err(AppError::WebDav { ref code, .. }) if code == "ambiguous-overwrite"),
            "expected ambiguous-overwrite, got {err:?}"
        );
        assert!(file.exists(), "local staging must be preserved on ambiguous PUT");
        assert_eq!(std::fs::read(&file).unwrap(), b"XYZ");
    }

    #[tokio::test]
    async fn cancelled_worker_cannot_resurrect_deleted_binding() {
        let dav_state = MockDavState::default();
        let base_url = spawn_mock_dav(dav_state.clone()).await;
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let manager = Arc::new(WebDavManager::with_vault(Arc::new(
            InMemorySecretVault::default(),
        )));
        let saved = manager
            .save_target(
                &db,
                WebDavTargetInput {
                    id: None,
                    name: "Cancel NAS".into(),
                    base_url,
                    remote_dir: "/cancel".into(),
                    username: String::new(),
                    password: Some(String::new()),
                    verify_tls: true,
                },
            )
            .await
            .expect("save");

        let tmp = tempfile::tempdir().expect("tmp");
        let staging = WebDavManager::prepare_staging_dir(tmp.path(), "can-1").expect("staging");
        let file = staging.join("large.bin");
        std::fs::write(&file, vec![42u8; 256 * 1024]).expect("write");
        manager
            .bind_task(
                &db,
                "can-1",
                &saved.id,
                &staging,
                &["https://example.com/large.bin".into()],
            )
            .await
            .expect("bind");

        let m_cancel = manager.clone();
        let db_cancel = db.clone();
        let cancel_task = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            m_cancel.cancel_and_cleanup(&db_cancel, "can-1").await.unwrap();
        });

        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(|_| {});
        let _ = manager
            .run_upload_for_gid(db.clone(), "can-1".into(), file.clone(), emit)
            .await;
        cancel_task.await.unwrap();
        // Ensure binding stays deleted even if cancel raced with worker finish.
        manager.cancel_and_cleanup(&db, "can-1").await.unwrap();
        assert!(
            db.get_task_webdav_upload("can-1").await.unwrap().is_none(),
            "deleted WebDAV binding must never be resurrected"
        );
    }
}
