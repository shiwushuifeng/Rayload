//! Portable-mode data directory resolution for Windows/desktop ZIP distributions.
//!
//! When a `portable` or `portable.txt` marker file sits alongside the Rayload
//! executable (or `RAYLOAD_PORTABLE=1` is set), app data (SQLite database,
//! WebDAV credential vault, AI settings vault, etc.) is stored in `<exe_dir>/data`
//! instead of the per-user `%APPDATA%` directory.

use crate::error::AppError;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const PORTABLE_DATA_SUBDIR: &str = "data";

/// Returns the portable data directory next to `exe_dir` if a portable marker
/// (`portable` or `portable.txt`) is present in `exe_dir`.
pub fn detect_portable_dir_in(exe_dir: &Path) -> Option<PathBuf> {
    if exe_dir.join("portable").exists() || exe_dir.join("portable.txt").exists() {
        Some(exe_dir.join(PORTABLE_DATA_SUBDIR))
    } else {
        None
    }
}

/// Returns `<exe_dir>/data` when running in portable mode on desktop platforms.
pub fn portable_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let env_enabled = std::env::var("RAYLOAD_PORTABLE")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
        let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let dir = if env_enabled {
            Some(exe_dir.join(PORTABLE_DATA_SUBDIR))
        } else {
            detect_portable_dir_in(&exe_dir)
        }?;
        let _ = std::fs::create_dir_all(&dir);
        Some(dir)
    }
}

/// Resolves the app data directory, honoring portable mode when active.
pub fn resolve_app_data_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    if let Some(dir) = portable_data_dir() {
        return Ok(dir);
    }
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::Io(e.to_string()))
}

/// Resolves the app config directory, honoring portable mode when active.
pub fn resolve_app_config_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    if let Some(dir) = portable_data_dir() {
        return Ok(dir);
    }
    app.path()
        .app_config_dir()
        .map_err(|e| AppError::Io(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_portable_marker_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(detect_portable_dir_in(dir.path()), None);

        std::fs::write(dir.path().join("portable"), "").expect("write marker");
        assert_eq!(
            detect_portable_dir_in(dir.path()),
            Some(dir.path().join("data"))
        );

        std::fs::remove_file(dir.path().join("portable")).expect("remove");
        std::fs::write(dir.path().join("portable.txt"), "1").expect("write txt");
        assert_eq!(
            detect_portable_dir_in(dir.path()),
            Some(dir.path().join("data"))
        );
    }
}
