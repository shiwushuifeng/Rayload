//! Tauri IPC commands for mirror acceleration, probing, and official mirror patch.

use crate::error::AppError;
use crate::services::mirror::{
    get_config_snapshot, install_official_patch, load_config, match_candidates,
    probe_candidates_sorted, save_config, MirrorConfig, MirrorConfigSnapshot,
    MirrorMatchCandidate, MirrorProbeResult,
};
use tauri::AppHandle;

#[tauri::command]
pub fn mirror_get_config(app: AppHandle) -> Result<MirrorConfigSnapshot, AppError> {
    get_config_snapshot(&app)
}

#[tauri::command]
pub fn mirror_save_config(
    app: AppHandle,
    config: MirrorConfig,
) -> Result<MirrorConfigSnapshot, AppError> {
    save_config(&app, &config)?;
    get_config_snapshot(&app)
}

#[tauri::command]
pub fn mirror_install_official_patch(app: AppHandle) -> Result<MirrorConfigSnapshot, AppError> {
    install_official_patch(&app)
}

#[tauri::command]
pub fn mirror_match_url(
    app: AppHandle,
    url: String,
) -> Result<Vec<MirrorMatchCandidate>, AppError> {
    let snapshot = get_config_snapshot(&app)?;
    if !snapshot.config.enabled {
        return Ok(Vec::new());
    }
    Ok(match_candidates(
        url.trim(),
        &snapshot.config.user_rules,
        &snapshot.plugin_rules,
    ))
}

#[tauri::command]
pub async fn mirror_probe_url(
    app: AppHandle,
    url: String,
) -> Result<Vec<MirrorProbeResult>, AppError> {
    let snapshot = get_config_snapshot(&app)?;
    if !snapshot.config.enabled {
        return Ok(Vec::new());
    }
    let candidates = match_candidates(
        url.trim(),
        &snapshot.config.user_rules,
        &snapshot.plugin_rules,
    );
    Ok(probe_candidates_sorted(&candidates).await)
}

#[tauri::command]
pub fn mirror_is_enabled(app: AppHandle) -> Result<bool, AppError> {
    Ok(load_config(&app)?.enabled)
}
