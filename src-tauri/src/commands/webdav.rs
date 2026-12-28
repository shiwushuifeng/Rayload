//! Tauri IPC commands for WebDAV download targets and uploads.

use crate::database::{DatabaseState, TaskWebDavUpload};
use crate::error::AppError;
use crate::services::webdav::client::{validate_webdav_uris, WebDavTestResult};
use crate::services::webdav::{
    WebDavManager, WebDavState, WebDavTargetInput, WebDavTargetSummary, EVENT_UPLOAD_UPDATED,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub async fn webdav_list_targets(
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
) -> Result<Vec<WebDavTargetSummary>, AppError> {
    webdav.0.list_targets(&db.0).await
}

#[tauri::command]
pub async fn webdav_save_target(
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    input: WebDavTargetInput,
) -> Result<WebDavTargetSummary, AppError> {
    webdav.0.save_target(&db.0, input).await
}

#[tauri::command]
pub async fn webdav_delete_target(
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    id: String,
) -> Result<bool, AppError> {
    webdav.0.delete_target(&db.0, &id).await
}

#[tauri::command]
pub async fn webdav_test_target(
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    input: WebDavTargetInput,
) -> Result<WebDavTestResult, AppError> {
    webdav.0.test_target_input(&db.0, input).await
}

#[tauri::command]
pub async fn webdav_list_uploads(
    db: State<'_, DatabaseState>,
) -> Result<Vec<TaskWebDavUpload>, AppError> {
    if !db.0.is_ready().await {
        return Ok(Vec::new());
    }
    db.0.list_task_webdav_uploads().await
}

#[tauri::command]
pub async fn webdav_retry_upload(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    gid: String,
) -> Result<(), AppError> {
    let upload = db
        .0
        .get_task_webdav_upload(&gid)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No WebDAV upload found for task {gid}")))?;
    if upload.state == "uploading" || upload.state == "verifying" || upload.state == "completed" {
        return Ok(());
    }

    let staged_file = resolve_staged_file(&upload.staging_path)?;
    let manager = webdav.0.clone();
    let database = db.0.clone();
    let app_handle = app.clone();
    tokio::spawn(async move {
        let emit_app = app_handle.clone();
        let emit: Arc<dyn Fn(&TaskWebDavUpload) + Send + Sync> = Arc::new(move |row| {
            let _ = emit_app.emit(EVENT_UPLOAD_UPDATED, row);
        });
        match manager
            .run_upload_for_gid(database, gid.clone(), staged_file, emit)
            .await
        {
            Ok(_) => {
                crate::services::monitor::finalize_deferred_completion_by_gid(&app_handle, &gid)
                    .await;
            }
            Err(err) => {
                log::warn!("webdav: retry failed gid={gid} error={err}");
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn webdav_cancel_upload(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    gid: String,
) -> Result<(), AppError> {
    webdav.0.cancel_and_cleanup(&db.0, &gid).await?;
    let _ = app.emit(
        EVENT_UPLOAD_UPDATED,
        serde_json::json!({ "gid": gid, "state": "cancelled" }),
    );
    Ok(())
}

/// Adds a single-file HTTP/FTP download targeted to a configured WebDAV server.
/// Stages the file locally under `<base_dir>/.rayload-staging/<gid>`, then uploads
/// and verifies it once Aria2 finishes downloading.
#[tauri::command]
pub async fn webdav_add_uri(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    webdav: State<'_, WebDavState>,
    uris: Vec<String>,
    mut options: serde_json::Value,
    target_id: String,
    request_id: Option<String>,
) -> Result<String, AppError> {
    validate_webdav_uris(&uris)?;
    let base_dir = resolve_base_download_dir(&app, &options)?;
    let gid = options
        .get("gid")
        .and_then(serde_json::Value::as_str)
        .filter(|s| s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_owned)
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()[..16].to_string());

    // Verify target exists BEFORE creating the staging directory on disk.
    if db.0.get_webdav_target(&target_id).await?.is_none() {
        return Err(AppError::NotFound(format!(
            "WebDAV target not found: {target_id}"
        )));
    }

    // Preflight local disk free space check before creating the staging directory.
    const MIN_STAGING_FREE_BYTES: u64 = 16 * 1024 * 1024;
    if let Some(free) = crate::commands::fs::disk_free_space(base_dir.to_string_lossy().to_string())
    {
        if free < MIN_STAGING_FREE_BYTES {
            return Err(AppError::WebDav {
                code: "insufficient-local-space".into(),
                message: format!(
                    "Insufficient free disk space in local staging directory ({free} bytes available)"
                ),
            });
        }
    }

    let staging_dir = WebDavManager::prepare_staging_dir(&base_dir, &gid)?;
    let upload = match webdav
        .0
        .bind_task(&db.0, &gid, &target_id, &staging_dir, &uris)
        .await
    {
        Ok(u) => u,
        Err(err) => {
            crate::services::webdav::cleanup_staging_path(&staging_dir);
            return Err(err);
        }
    };

    if let Some(map) = options.as_object_mut() {
        map.insert("gid".into(), serde_json::Value::String(gid.clone()));
        map.insert(
            "dir".into(),
            serde_json::Value::String(staging_dir.to_string_lossy().to_string()),
        );
        // Disable media probing so single-file HTTP downloads don't fork into multi-file media tasks.
        map.insert("media".into(), serde_json::Value::String("file".into()));
    }

    match crate::services::downloads::submit(
        &app,
        crate::services::downloads::TaskInput::Uris(uris),
        options,
        request_id.as_deref(),
    )
    .await
    {
        Ok(created_gid) => {
            let _ = app.emit(EVENT_UPLOAD_UPDATED, &upload);
            Ok(created_gid)
        }
        Err(err) => {
            let _ = webdav.0.cancel_and_cleanup(&db.0, &gid).await;
            Err(err)
        }
    }
}

fn resolve_base_download_dir(
    app: &AppHandle,
    options: &serde_json::Value,
) -> Result<PathBuf, AppError> {
    if let Some(dir) = options
        .get("dir")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(PathBuf::from(dir));
    }
    app.path()
        .download_dir()
        .or_else(|_| app.path().app_cache_dir())
        .map_err(|e| AppError::WebDav {
            code: "staging-create-failed".into(),
            message: format!("Unable to resolve local staging directory: {e}"),
        })
}

fn resolve_staged_file(staging_path: &str) -> Result<PathBuf, AppError> {
    let path = PathBuf::from(staging_path);
    if path.is_file() {
        return Ok(path);
    }
    if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&path) {
            for entry in entries.flatten() {
                let candidate = entry.path();
                if candidate.is_file() {
                    let name = candidate.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if !name.ends_with(".aria2") {
                        return Ok(candidate);
                    }
                }
            }
        }
    }
    Err(AppError::WebDav {
        code: "staging-missing".into(),
        message: "Staged download file no longer exists on disk".into(),
    })
}
