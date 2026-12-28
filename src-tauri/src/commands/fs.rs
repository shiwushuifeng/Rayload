use crate::error::AppError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri::Manager;

/// Whether turning GPU acceleration on is known to freeze windows on this
/// system (#795).
#[tauri::command]
pub fn gpu_acceleration_unstable() -> bool {
    crate::webkit::nvidia_driver()
}

/// Drags finished downloads out of the window to other applications, as from
/// a file manager (#785). The page calls it from `dragstart`, while the
/// mouse button that starts the drag is still held.
#[tauri::command]
pub async fn start_file_drag(
    window: tauri::WebviewWindow,
    paths: Vec<String>,
) -> Result<(), AppError> {
    #[cfg(target_os = "android")]
    {
        let _ = (window, paths);
        return Err(AppError::Io(
            "Dragging files to other applications is not available on Android".into(),
        ));
    }

    #[cfg(not(target_os = "android"))]
    {
        const ICON: &[u8] = include_bytes!("../../icons/64x64.png");
        let paths: Vec<std::path::PathBuf> = paths.into_iter().map(Into::into).collect();
        if paths.is_empty() || !paths.iter().all(|path| path.is_absolute() && path.exists()) {
            return Err(AppError::InvalidInput(
                "Only existing files can be dragged".into(),
            ));
        }
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let target = window.clone();
        window
            .run_on_main_thread(move || {
                #[cfg(target_os = "linux")]
                let source = target.gtk_window();
                #[cfg(not(target_os = "linux"))]
                let source: tauri::Result<_> = Ok(target);
                let result = source
                    .map_err(|error| error.to_string())
                    .and_then(|source| {
                        drag::start_drag(
                            &source,
                            drag::DragItem::Files(paths),
                            drag::Image::Raw(ICON.to_vec()),
                            |_, _| {},
                            drag::Options::default(),
                        )
                        .map_err(|error| error.to_string())
                    });
                let _ = sender.send(result);
            })
            .map_err(|error| AppError::Io(error.to_string()))?;
        receiver
            .await
            .map_err(|error| AppError::Io(error.to_string()))?
            .map_err(AppError::Io)
    }
}

/// Returns `true` when the current process was launched by the OS
/// autostart mechanism (the Tauri autostart plugin appends `--autostart`)
/// **and** the app is still in the initial cold-start phase.
///
/// Once the user first dismisses the window (triggering
/// `handle_minimize_to_tray`), the lifecycle transitions to runtime
/// and this function always returns `false`.  This prevents lightweight
/// mode window recreations from incorrectly re-applying autostart-hide
/// logic — the recreated frontend calls this again, but the argv
/// `--autostart` flag is a process-level constant that never changes.
/// See issue #206.
///
/// Checks for both exact `--autostart` and prefix `--autostart=` variants
/// to tolerate edge cases from the auto-launch crate's Windows registry
/// entry handling (nicehash/auto-launch#771).
///
/// Logging strategy (privacy-safe):
/// - `info!`: argument count and boolean result only
/// - `debug!`: structured diagnostics (match type counts) — no raw argv,
///   because diagnostic exports can include debug logs when users enable them
///   for issue reproduction
#[tauri::command]
pub fn is_autostart_launch(lifecycle: tauri::State<'_, crate::AppLifecycleState>) -> bool {
    // After the cold-start phase ends (user dismissed the window at least
    // once), always return false.  Window recreations in lightweight mode
    // are user-initiated — they must NOT trigger autostart-hide.  #206.
    if !lifecycle.is_cold_start() {
        log::info!("is_autostart_launch: post-cold-start phase → false");
        return false;
    }

    // Cold start: check argv as before.
    let args: Vec<String> = std::env::args().collect();
    let matched_exact = args.iter().any(|a| a == "--autostart");
    let matched_prefixed = args.iter().any(|a| a.starts_with("--autostart="));
    let result = matched_exact || matched_prefixed;
    // Subtract 1 for argv[0] (binary name), then subtract matched args
    let other_arg_count =
        args.len().saturating_sub(1) - (matched_exact as usize) - (matched_prefixed as usize);
    log::info!("is_autostart_launch: argc={} result={}", args.len(), result);
    log::debug!(
        "is_autostart_launch: matched_exact={} matched_prefixed={} other_arg_count={}",
        matched_exact,
        matched_prefixed,
        other_arg_count
    );
    result
}

fn clear_managed_log_files_in_dir(log_dir: &Path) -> Result<(), AppError> {
    if !log_dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(log_dir)
        .map_err(|e| AppError::Io(format!("Failed to read log dir: {e}")))?
        .flatten()
    {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if !path.is_file() {
            continue;
        }
        if crate::log_policy::is_managed_active_log_file(name) {
            std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .map_err(|e| AppError::Io(format!("Failed to clear active log: {e}")))?;
        } else if crate::log_policy::managed_log_source(name).is_some() {
            std::fs::remove_file(&path)
                .map_err(|e| AppError::Io(format!("Failed to remove rotated log: {e}")))?;
        }
    }
    Ok(())
}

/// Clears managed logs in the app log directory.
#[tauri::command]
pub fn clear_log_file(app: AppHandle) -> Result<(), AppError> {
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|e| AppError::Io(e.to_string()))?;
    clear_managed_log_files_in_dir(&log_dir)
}

/// Exports a redacted runtime snapshot and the complete application and engine logs.
#[tauri::command]
pub async fn export_diagnostic_logs(app: AppHandle, save_path: String) -> Result<String, AppError> {
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|e| AppError::Io(e.to_string()))?;

    if !log_dir.exists() {
        return Err(AppError::NotFound("Log directory does not exist".into()));
    }

    let zip_path = std::path::PathBuf::from(&save_path);

    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Io(e.to_string()))?;
    let config_path = data_dir.join("config.json");
    let raw_config = if config_path.exists() {
        match std::fs::read(&config_path) {
            Ok(content) => match serde_json::from_slice::<Value>(&content) {
                Ok(value) => Some(value),
                Err(e) => {
                    log::warn!("diagnostic export: config parse failed, omitting raw config: {e}");
                    None
                }
            },
            Err(e) => {
                log::warn!("diagnostic export: config read failed: {e}");
                None
            }
        }
    } else {
        None
    };
    log::logger().flush();
    if let (Some(state), Some(level)) = (
        app.try_state::<crate::services::tasks::TaskServiceState>(),
        raw_config
            .as_ref()
            .and_then(|value| value.get("preferences"))
            .and_then(|value| value.get("aria2LogLevel"))
            .and_then(Value::as_str),
    ) {
        let mut log_option = serde_json::Map::new();
        log_option.insert("log-level".to_string(), Value::String(level.to_string()));
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            state.0.change_global_option(log_option),
        )
        .await;
    }

    let logs = crate::diagnostics::collect_logs(&log_dir)?;
    let diagnostics = crate::diagnostics::runtime_snapshot(&app, raw_config.as_ref()).await;
    crate::diagnostics::write_archive(&zip_path, &logs, &diagnostics)?;

    log::info!(target: "diagnostics", event = "diagnostics_exported", path:% = zip_path.display(); "diagnostics_exported");
    Ok(crate::engine::path_to_safe_string(&zip_path))
}

#[cfg(test)]
mod export_tests {
    use super::*;

    #[test]
    fn clear_managed_log_files_truncates_active_logs_and_removes_rotations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let rayload = dir.path().join("rayload.log");
        let aria2 = dir.path().join("aria2-next.log");
        let rotated = dir.path().join("aria2-next.1.log");
        let rayload_rotated = dir.path().join("rayload_2026-08-27_12-00-00.log");
        let other = dir.path().join("other.log");

        std::fs::write(&rayload, "rayload log").expect("rayload log");
        std::fs::write(&aria2, "aria2 log").expect("aria2 log");
        std::fs::write(&rotated, "rotated log").expect("rotated log");
        std::fs::write(&rayload_rotated, "rotated log").expect("rayload rotated log");
        std::fs::write(&other, "other log").expect("other log");

        clear_managed_log_files_in_dir(dir.path()).expect("clear logs");

        assert_eq!(
            std::fs::metadata(&rayload).expect("rayload metadata").len(),
            0
        );
        assert_eq!(std::fs::metadata(&aria2).expect("aria2 metadata").len(), 0);
        assert!(!rotated.exists());
        assert!(!rayload_rotated.exists());
        assert_eq!(
            std::fs::read_to_string(&other).expect("other content"),
            "other log"
        );
    }
}

/// Exports a validated theme pack JSON document to `save_path`.
#[tauri::command]
pub async fn export_theme_pack(save_path: String, content: String) -> Result<String, AppError> {
    const MAX_THEME_JSON_BYTES: usize = 64 * 1024;
    let trimmed_path = save_path.trim();
    if trimmed_path.is_empty() {
        return Err(AppError::InvalidInput("Export path is required".into()));
    }
    if !trimmed_path.to_ascii_lowercase().ends_with(".json") {
        return Err(AppError::InvalidInput(
            "Theme export path must end with .json".into(),
        ));
    }
    if content.len() > MAX_THEME_JSON_BYTES {
        return Err(AppError::InvalidInput(
            "Theme JSON exceeds maximum allowed size".into(),
        ));
    }
    serde_json::from_str::<serde_json::Value>(&content)
        .map_err(|_| AppError::InvalidInput("Theme export content must be valid JSON".into()))?;

    let target = PathBuf::from(trimmed_path);
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    tokio::fs::write(&target, content.as_bytes()).await?;
    Ok(target.to_string_lossy().to_string())
}

/// Checks whether a file or directory exists at the given path.
///
/// This command bypasses Tauri's frontend FS scope restrictions, which
/// fail to match Windows drive-root paths like `Z:\` due to glob pattern
/// limitations (see <https://github.com/tauri-apps/tauri/issues/11119>).
///
/// For a download manager that must verify user-chosen download targets on
/// any mounted volume, scope-free existence checks are essential.
#[tauri::command]
pub fn check_path_exists(path: String) -> bool {
    let result = std::path::Path::new(&path).exists();
    log::debug!("check_path_exists: path={path:?} result={result}");
    result
}

/// Returns `true` when the given path exists **and** is a directory.
///
/// Counterpart to [`check_path_exists`] — used by the frontend to decide
/// whether to call `openPath` (for a directory) or `revealItemInDir` (for
/// a file). Same scope-bypass rationale applies.
#[tauri::command]
pub fn check_path_is_dir(path: String) -> bool {
    let result = std::path::Path::new(&path).is_dir();
    log::debug!("check_path_is_dir: path={path:?} result={result}");
    result
}

/// Streams a local file through SHA-256 without loading it all into memory.
#[tauri::command]
pub async fn sha256_file(path: String) -> Result<String, AppError> {
    let normalized = normalize_path(&path);
    tauri::async_runtime::spawn_blocking(move || sha256_path(Path::new(&normalized)))
        .await
        .map_err(|error| AppError::Io(format!("SHA-256 worker failed: {error}")))?
}

fn sha256_path(path: &Path) -> Result<String, AppError> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "File is unavailable for SHA-256: {}",
            path.display()
        )));
    }
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Free bytes available to the user on the volume that holds `path`, or the
/// nearest existing folder above it (a download folder may not exist yet).
/// `None` when the path is relative or the system cannot tell.
#[tauri::command]
pub fn disk_free_space(path: String) -> Option<u64> {
    let path = match path.strip_prefix('~') {
        Some(rest) => dirs::home_dir()?.join(rest.trim_start_matches(['/', '\\'])),
        None => std::path::PathBuf::from(path),
    };
    if !path.is_absolute() {
        return None;
    }
    let folder = path.ancestors().find(|folder| folder.is_dir())?;
    free_space(folder)
}

#[cfg(windows)]
fn free_space(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0u64;
    // SAFETY: `wide` is NUL-terminated and outlives the call; the other
    // outputs are optional.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

#[cfg(unix)]
fn free_space(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs only writes the zero-initialized struct it is given.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0;
    #[allow(clippy::unnecessary_cast)] // the field types differ between platforms
    ok.then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// Reads a local file selected or referenced by the user.
///
/// This command keeps arbitrary user-path reads behind Rust IPC instead of
/// granting the frontend plugin a wildcard filesystem scope.
#[tauri::command]
pub fn read_local_file(path: String) -> Result<Vec<u8>, AppError> {
    std::fs::read(&path).map_err(|e| AppError::Io(format!("Failed to read file: {e}")))
}

/// Lists regular file names in a directory.
///
/// Used for aria2 metadata cleanup without exposing a wildcard frontend FS
/// scope. Directory traversal stays in Rust, and only file names are returned.
#[tauri::command]
pub fn list_dir_files(path: String) -> Result<Vec<String>, AppError> {
    let entries =
        std::fs::read_dir(&path).map_err(|e| AppError::Io(format!("Failed to read dir: {e}")))?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        if entry.path().is_file() {
            if let Some(name) = entry.file_name().to_str() {
                files.push(name.to_string());
            }
        }
    }
    Ok(files)
}

/// Normalizes a file-system path for safe use with OS shell APIs.
///
/// Handles three classes of path issues that cause "file not found" errors:
/// 1. **Mixed separators** — aria2 on Windows may return `Z:\\` while JS
///    joins with `/`, producing `Z:\\/file.exe`. `Path::new()` normalizes
///    this to the platform's native separator.
/// 2. **`\\?\\` prefix** — `std::fs::canonicalize()` on Windows may return
///    extended-length paths (`\\?\\C:\\...`). `dunce::simplified()` strips
///    this prefix when safe, since Win32 Shell APIs like `ILCreateFromPathW`
///    do not support it.
/// 3. **Trailing separators** — Ensures paths ending in `\\` or `/` do not
///    confuse shell APIs.
/// 4. **Forward-slash UNC shares** — task paths use `/`, so a file on
///    `\\server\share` arrives as `//server/share/file`. `Path` keeps a prefix
///    exactly as written, and the shell cannot open `//server/share\file`, so
///    on Windows every `/` becomes `\` first (#715).
pub(crate) fn normalize_path(raw: &str) -> String {
    use std::path::PathBuf;
    #[cfg(windows)]
    let native = raw.replace('/', "\\");
    #[cfg(windows)]
    let raw = native.as_str();
    // Step 1: Decompose into components and reassemble with native separators.
    // On Windows, `Path::new("Z:/file")` understands `/` but `to_string_lossy()`
    // returns the ORIGINAL string unchanged. `.components().collect::<PathBuf>()`
    // reconstructs with `\` on Windows, `/` on Unix.
    let reassembled: PathBuf = Path::new(raw).components().collect();
    // Step 2: Strip `\\?\` prefix if present (safe for Win32 Shell APIs).
    let normalized = dunce::simplified(&reassembled);
    log::debug!("normalize_path: raw={raw:?} normalized={normalized:?}");
    normalized.to_string_lossy().to_string()
}

/// Reveals a file or directory in the system file explorer.
///
/// ## Windows
///
/// Bypasses `tauri_plugin_opener::reveal_item_in_dir` because that plugin
/// calls `dunce::canonicalize()` internally (L13 of `reveal_item_in_dir.rs`),
/// which converts mapped-drive paths (e.g. `Z:\file`) to UNC format
/// (`\\?\UNC\server\share\file`). `ILCreateFromPathW` cannot handle the
/// `\\?\UNC\` prefix → returns NULL → os error 2.
/// See: <https://github.com/tauri-apps/plugins-workspace/issues/3304>
///
/// Instead, we call the Windows Shell APIs directly:
/// 1. Normalize separators via `components().collect()`
/// 2. Canonicalize via `dunce::canonicalize()` (strips `\\?\` for local drives)
/// 3. Strip residual `\\?\UNC\` prefix → `\\server\share\...` (for mapped drives)
/// 4. Call `ILCreateFromPathW` + `SHOpenFolderAndSelectItems`
/// 5. Fallback: `ShellExecuteExW` on `ERROR_FILE_NOT_FOUND` (Electron pattern)
///
/// ## macOS / Linux
///
/// Delegates to `tauri_plugin_opener::reveal_item_in_dir` (no UNC bug on these
/// platforms — macOS uses `NSWorkspace`, Linux uses D-Bus FileManager1).
#[tauri::command]
pub fn show_item_in_dir(path: String) -> Result<(), AppError> {
    let normalized = normalize_path(&path);
    log::debug!("show_item_in_dir: original={path:?} normalized={normalized:?}");
    reveal_in_explorer(&normalized)
}

/// Platform-dispatched implementation for revealing files in the explorer.
#[cfg(all(not(windows), not(target_os = "android")))]
fn reveal_in_explorer(path: &str) -> Result<(), AppError> {
    tauri_plugin_opener::reveal_item_in_dir(path)
        .map_err(|e| AppError::Io(format!("Failed to reveal: {e}")))
}

#[cfg(target_os = "android")]
fn reveal_in_explorer(path: &str) -> Result<(), AppError> {
    use jni::{
        objects::{JObject, JValue},
        JavaVM,
    };

    let context = ndk_context::android_context();
    // SAFETY: Tauri initializes ndk-context with the process-wide JavaVM and
    // application context before any file-reveal command runs.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }
        .map_err(|error| AppError::Io(format!("Failed to access Android JavaVM: {error}")))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|error| AppError::Io(format!("Failed to attach Android JNI thread: {error}")))?;
    // SAFETY: The context local reference belongs to the Tauri Android runtime.
    let application = unsafe { JObject::from_raw(context.context() as jni::sys::jobject) };
    let activity = env
        .find_class("com/shiwushuifeng/rayload/MainActivity")
        .map_err(|error| AppError::Io(format!("Failed to find Android activity: {error}")))?;
    let path_object = env
        .new_string(path)
        .map_err(|error| AppError::Io(format!("Failed to encode Android file path: {error}")))?;
    let opened = env
        .call_static_method(
            activity,
            "showItemInFolder",
            "(Landroid/content/Context;Ljava/lang/String;)Z",
            &[JValue::Object(&application), JValue::Object(&path_object)],
        )
        .and_then(|value| value.z())
        .map_err(|error| {
            AppError::Io(format!("Failed to launch an Android file manager: {error}"))
        })?;

    if opened {
        Ok(())
    } else {
        Err(AppError::NotFound(format!(
            "No Android file manager can open the folder containing {path}"
        )))
    }
}

/// Copies an Android `content://` picker URI into the app cache through the
/// MainActivity bridge and returns the staged absolute file path.
#[cfg(target_os = "android")]
pub(crate) fn copy_content_uri_to_cache(uri: &str) -> Result<PathBuf, AppError> {
    use jni::{
        objects::{JObject, JString, JValue},
        JavaVM,
    };

    let context = ndk_context::android_context();
    // SAFETY: Tauri initializes ndk-context with the process-wide JavaVM and
    // application context before any Web Transfer command runs.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }
        .map_err(|error| AppError::Io(format!("Failed to access Android JavaVM: {error}")))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|error| AppError::Io(format!("Failed to attach Android JNI thread: {error}")))?;
    // SAFETY: The context local reference belongs to the Tauri Android runtime.
    let application = unsafe { JObject::from_raw(context.context() as jni::sys::jobject) };
    let activity = env
        .find_class("com/shiwushuifeng/rayload/MainActivity")
        .map_err(|error| AppError::Io(format!("Failed to find Android activity: {error}")))?;
    let uri_object = env
        .new_string(uri)
        .map_err(|error| AppError::Io(format!("Failed to encode Android URI: {error}")))?;
    let staged = env
        .call_static_method(
            activity,
            "copyContentUriToCache",
            "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&application), JValue::Object(&uri_object)],
        )
        .and_then(|value| value.l())
        .map_err(|error| AppError::Io(format!("Failed to copy Android file: {error}")))?;
    if staged.is_null() {
        return Err(AppError::Io(
            "Failed to read the selected Android file".into(),
        ));
    }
    let staged: String = env
        .get_string(&JString::from(staged))
        .map_err(|error| AppError::Io(format!("Failed to decode staged Android path: {error}")))?
        .into();
    Ok(PathBuf::from(staged))
}

/// Windows implementation: direct Shell API calls with UNC prefix stripping.
///
/// Mirrors the approach used by:
/// - Electron: `shell/common/platform_util_win.cc` L282-310
/// - tauri-plugin-opener: `reveal_item_in_dir.rs` L99-160 (but with UNC fix)
#[cfg(windows)]
fn reveal_in_explorer(path: &str) -> Result<(), AppError> {
    use std::path::PathBuf;
    use windows_sys::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Com::CoInitializeEx,
        UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
    };

    // Step 1: Best-effort canonicalization.
    // `dunce::canonicalize` resolves symlinks and strips `\\?\` for local drives.
    // However, some virtual file system drivers (RAM disks like ImDisk, Ruanmei Mofang)
    // do not support `GetFinalPathNameByHandleW` — the API that `canonicalize()`
    // relies on — and return ERROR_FILE_NOT_FOUND even though the file exists.
    // See: https://github.com/rust-lang/rust/issues/99608
    // Fallback: use the already-normalized path from `normalize_path()`.
    let canonical = dunce::canonicalize(path).unwrap_or_else(|e| {
        log::debug!("canonicalize failed (virtual FS?), using normalized path: {e}");
        PathBuf::from(path)
    });

    // Step 2: Strip `\\?\UNC\` prefix for mapped drives.
    // `\\?\UNC\server\share\file` → `\\server\share\file`
    // This is the fix for GitHub issue #3304.
    let path_str = canonical.to_string_lossy();
    let fixed: PathBuf = if let Some(suffix) = path_str.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{suffix}"))
    } else if let Some(suffix) = path_str.strip_prefix(r"\\?\") {
        // Shouldn't happen (dunce handles this), but defensive
        PathBuf::from(suffix)
    } else {
        canonical.clone()
    };

    log::debug!("reveal_in_explorer: canonical={canonical:?} fixed={fixed:?}");

    // Step 3: Get the parent directory for SHOpenFolderAndSelectItems.
    let parent = fixed
        .parent()
        .ok_or_else(|| AppError::Io(format!("No parent directory for {path:?}")))?;

    // Step 4: Convert paths to wide strings (null-terminated UTF-16).
    let parent_wide = to_wide(parent.to_string_lossy().as_ref());
    let file_wide = to_wide(fixed.to_string_lossy().as_ref());

    unsafe {
        // Initialize COM (required for Shell APIs, idempotent).
        let _ = CoInitializeEx(std::ptr::null(), 0);

        // Convert parent directory to ITEMIDLIST.
        let parent_pidl = ILCreateFromPathW(parent_wide.as_ptr());
        if parent_pidl.is_null() {
            // Fallback: open the parent directory directly.
            return shell_execute_open(parent.to_string_lossy().as_ref());
        }

        // Convert target file to ITEMIDLIST.
        let file_pidl = ILCreateFromPathW(file_wide.as_ptr());
        if file_pidl.is_null() {
            ILFree(parent_pidl);
            return shell_execute_open(parent.to_string_lossy().as_ref());
        }

        // Open folder and select the file.
        let items: [*const _; 1] = [file_pidl as *const _];
        let result = SHOpenFolderAndSelectItems(parent_pidl, 1, items.as_ptr(), 0);

        // Electron-style fallback: on ERROR_FILE_NOT_FOUND, use ShellExecuteW.
        // "On some systems, the above call mysteriously fails with 'file not found'
        //  even though the file is there." — Electron source
        if result != 0 && (result as u32) == ERROR_FILE_NOT_FOUND {
            ILFree(file_pidl);
            ILFree(parent_pidl);
            return shell_execute_open(parent.to_string_lossy().as_ref());
        }

        ILFree(file_pidl);
        ILFree(parent_pidl);

        if result != 0 {
            return Err(AppError::Io(format!(
                "SHOpenFolderAndSelectItems failed: HRESULT 0x{result:08X}"
            )));
        }
    }

    Ok(())
}

/// Fallback: open a directory with `ShellExecuteW("explore")`.
#[cfg(windows)]
fn shell_execute_open(dir: &str) -> Result<(), AppError> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let dir_wide = to_wide(dir);
    let verb_wide = to_wide("explore");

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(), // hwnd
            verb_wide.as_ptr(),   // lpOperation: "explore"
            dir_wide.as_ptr(),    // lpFile: directory path
            std::ptr::null(),     // lpParameters
            std::ptr::null(),     // lpDirectory
            SW_SHOWNORMAL,        // nShowCmd
        )
    };
    // ShellExecuteW returns HINSTANCE > 32 on success.
    if (result as isize) <= 32 {
        Err(AppError::Io(format!("ShellExecuteW failed for {dir:?}")))
    } else {
        Ok(())
    }
}

/// Convert a &str to a null-terminated Vec<u16> for Win32 wide-string APIs.
#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Opens a file or directory with the system's default application.
///
/// Normalizes the path before calling the opener to handle mixed separators.
/// Counterpart to [`show_item_in_dir`] — used when the target is a directory
/// (opens in file manager) or a file (opens with default app).
#[tauri::command]
pub fn open_path_normalized(app: AppHandle, path: String) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    log::debug!("file:open path={path:?}");
    let normalized = normalize_path(&path);
    app.opener()
        .open_path(&normalized, None::<&str>)
        .map_err(|e| AppError::Io(format!("Failed to open {}: {}", path, e)))
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileDeletionMode {
    Trash,
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub path: String,
    pub original_path: String,
    pub name: String,
    pub trashed_at: Option<u64>,
    pub size: u64,
    pub is_dir: bool,
}

/// Lists entries held by Rayload's Android-style `.trash` directories.
///
/// The frontend passes the configured download roots because trashed paths can
/// live beside files in nested category or BitTorrent folders.
#[tauri::command]
pub fn list_trash_items(roots: Vec<String>) -> Result<Vec<TrashItem>, AppError> {
    let mut trash_dirs = Vec::new();
    let mut seen_roots = std::collections::HashSet::new();

    for root in roots {
        let trimmed = root.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        if !seen_roots.insert(path.clone()) || !path.is_dir() {
            continue;
        }
        collect_trash_directories(&path, 0, &mut trash_dirs);
    }

    let mut items = Vec::new();
    for trash_dir in trash_dirs {
        let Some(parent) = trash_dir.parent() else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&trash_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let raw_name = entry.file_name().to_string_lossy().into_owned();
            let (name, trashed_at) = parse_trash_entry_name(&raw_name);
            if name.is_empty() {
                continue;
            }
            items.push(TrashItem {
                original_path: parent.join(&name).to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
                name,
                trashed_at,
                size: if metadata.file_type().is_dir() {
                    directory_size(&path)
                } else {
                    metadata.len()
                },
                is_dir: metadata.file_type().is_dir(),
            });
        }
    }

    items.sort_by(|left, right| {
        right
            .trashed_at
            .cmp(&left.trashed_at)
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(items)
}

/// Restores a `.trash` entry beside the directory it was removed from.
#[tauri::command]
pub fn restore_trash_item(path: String) -> Result<String, AppError> {
    let target = Path::new(&path);
    validate_trash_entry(target)?;
    let trash_dir = target
        .parent()
        .ok_or_else(|| AppError::InvalidInput("Invalid trash entry".into()))?;
    let parent = trash_dir
        .parent()
        .ok_or_else(|| AppError::InvalidInput("Invalid trash directory".into()))?;
    let raw_name = target
        .file_name()
        .ok_or_else(|| AppError::InvalidInput("Invalid trash entry".into()))?
        .to_string_lossy();
    let (name, _) = parse_trash_entry_name(&raw_name);
    if name.is_empty() {
        return Err(AppError::InvalidInput("Invalid trash entry name".into()));
    }

    let destination = available_restore_path(parent, &name);
    std::fs::rename(target, &destination).map_err(|error| {
        AppError::Io(format!(
            "Failed to restore '{}' to '{}': {error}",
            target.display(),
            destination.display()
        ))
    })?;
    Ok(destination.to_string_lossy().into_owned())
}

/// Permanently removes one entry from Rayload's trash.
#[tauri::command]
pub fn delete_trash_item(path: String) -> Result<bool, AppError> {
    let target = Path::new(&path);
    validate_trash_entry(target)?;
    let metadata = std::fs::symlink_metadata(target)?;
    if metadata.file_type().is_dir() {
        std::fs::remove_dir_all(target)?;
    } else {
        std::fs::remove_file(target)?;
    }
    Ok(true)
}

#[tauri::command]
pub fn delete_path(path: String, mode: FileDeletionMode) -> Result<bool, AppError> {
    if path.trim().is_empty() {
        return Ok(false);
    }

    let target = Path::new(&path);
    let metadata = match std::fs::symlink_metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(AppError::Io(error.to_string())),
    };

    log::info!("file:delete mode={mode:?} path={path:?}");
    match mode {
        #[cfg(not(target_os = "android"))]
        FileDeletionMode::Trash => {
            trash::delete(target).map_err(|error| AppError::Io(error.to_string()))?
        }
        #[cfg(target_os = "android")]
        FileDeletionMode::Trash => move_to_android_trash(target, &metadata)?,
        FileDeletionMode::Permanent if metadata.file_type().is_dir() => {
            std::fs::remove_dir_all(target).map_err(|error| AppError::Io(error.to_string()))?;
        }
        FileDeletionMode::Permanent => {
            std::fs::remove_file(target).map_err(|error| AppError::Io(error.to_string()))?;
        }
    }

    Ok(true)
}

fn collect_trash_directories(root: &Path, depth: usize, output: &mut Vec<PathBuf>) {
    const MAX_TRASH_SCAN_DEPTH: usize = 8;
    if depth > MAX_TRASH_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if name == ".trash" {
            output.push(entry.path());
            continue;
        }
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        collect_trash_directories(&entry.path(), depth + 1, output);
    }
}

fn parse_trash_entry_name(raw_name: &str) -> (String, Option<u64>) {
    let Some((timestamp, remainder)) = raw_name.split_once('-') else {
        return (raw_name.to_owned(), None);
    };
    if timestamp.len() < 10 || !timestamp.bytes().all(|byte| byte.is_ascii_digit()) {
        return (raw_name.to_owned(), None);
    }
    let trashed_at = timestamp.parse::<u64>().ok();
    let mut name = remainder;
    if let Some((suffix, rest)) = remainder.split_once('-') {
        if !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()) {
            name = rest;
        }
    }
    (name.to_owned(), trashed_at)
}

fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            entry
                .file_type()
                .ok()
                .filter(|file_type| !file_type.is_symlink())
                .map(|file_type| {
                    if file_type.is_dir() {
                        directory_size(&entry.path())
                    } else {
                        entry.metadata().map(|metadata| metadata.len()).unwrap_or(0)
                    }
                })
                .unwrap_or(0)
        })
        .sum()
}

fn validate_trash_entry(path: &Path) -> Result<(), AppError> {
    let Some(trash_dir) = path.parent() else {
        return Err(AppError::InvalidInput("Invalid trash entry".into()));
    };
    if trash_dir.file_name().and_then(|name| name.to_str()) != Some(".trash") {
        return Err(AppError::InvalidInput(
            "Only Rayload trash entries can be managed here".into(),
        ));
    }
    Ok(())
}

fn available_restore_path(parent: &Path, name: &str) -> PathBuf {
    let original = parent.join(name);
    if !original.exists() {
        return original;
    }

    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("restored");
    let extension = path.extension().and_then(|value| value.to_str());
    for suffix in 1_u32.. {
        let candidate_name = match (suffix, extension) {
            (1, Some(extension)) => format!("{stem} (restored).{extension}"),
            (1, None) => format!("{stem} (restored)"),
            (_, Some(extension)) => format!("{stem} (restored {suffix}).{extension}"),
            (_, None) => format!("{stem} (restored {suffix})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("u32 restore suffixes exhaust available paths")
}

/// Android has no portable desktop-trash API. Keep deleted paths recoverable
/// beside their parent in a hidden `.trash` directory instead of deleting them
/// irreversibly.
#[cfg(target_os = "android")]
fn move_to_android_trash(target: &Path, metadata: &std::fs::Metadata) -> Result<(), AppError> {
    let parent = target
        .parent()
        .ok_or_else(|| AppError::Io("Cannot trash a filesystem root".into()))?;
    let trash_dir = parent.join(".trash");
    std::fs::create_dir_all(&trash_dir)?;

    let file_name = target
        .file_name()
        .ok_or_else(|| AppError::Io("Cannot trash a path without a file name".into()))?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| AppError::Io(error.to_string()))?
        .as_millis();
    let mut destination = trash_dir.join(format!("{timestamp}-{}", file_name.to_string_lossy()));
    let mut suffix = 1_u32;
    while destination.exists() {
        destination = trash_dir.join(format!(
            "{timestamp}-{suffix}-{}",
            file_name.to_string_lossy()
        ));
        suffix += 1;
    }

    std::fs::rename(target, &destination).map_err(|error| {
        AppError::Io(format!(
            "Failed to move '{}' to '{}': {error}",
            target.display(),
            destination.display()
        ))
    })?;
    log::info!(
        "file:trash moved={:?} directory={} is_dir={}",
        destination,
        trash_dir.display(),
        metadata.file_type().is_dir()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_is_read_from_the_nearest_existing_folder() {
        let temp = std::env::temp_dir();
        let existing = disk_free_space(temp.to_string_lossy().into_owned());
        assert!(existing.is_some_and(|bytes| bytes > 0));
        let planned = temp.join("rayburst-not-created-yet").join("sub");
        assert!(disk_free_space(planned.to_string_lossy().into_owned()).is_some());
        assert_eq!(disk_free_space("relative/folder".into()), None);
    }

    // ── normalize_path ─────────────────────────────────────────────────

    #[test]
    fn normalize_path_preserves_simple_unix_path() {
        let result = normalize_path("/home/user/downloads/file.txt");
        assert_eq!(
            result,
            if cfg!(windows) {
                r"\home\user\downloads\file.txt"
            } else {
                "/home/user/downloads/file.txt"
            }
        );
    }

    #[test]
    fn normalize_path_preserves_path_with_spaces() {
        let result = normalize_path("/home/user/my downloads/file name.txt");
        assert_eq!(
            result,
            if cfg!(windows) {
                r"\home\user\my downloads\file name.txt"
            } else {
                "/home/user/my downloads/file name.txt"
            }
        );
    }

    #[test]
    fn normalize_path_handles_empty_string() {
        let result = normalize_path("");
        assert_eq!(result, "");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_path_fixes_mixed_separators_windows() {
        // aria2 returns `Z:\\` + JS joins with `/` → `Z:\\/file.exe`
        let result = normalize_path("Z:\\/Rayburst_setup.exe");
        assert_eq!(result, "Z:\\Rayburst_setup.exe");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_path_fixes_double_backslash_forward_slash() {
        let result = normalize_path("D:\\/downloads/subfolder/file.zip");
        assert_eq!(result, "D:\\downloads\\subfolder\\file.zip");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_path_strips_extended_length_prefix() {
        // std::fs::canonicalize adds \\?\\
        let result = normalize_path("\\\\?\\C:\\Users\\test\\file.txt");
        assert_eq!(result, "C:\\Users\\test\\file.txt");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_path_handles_windows_unc_path() {
        let result = normalize_path("\\\\server\\share\\file.txt");
        assert_eq!(result, "\\\\server\\share\\file.txt");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_path_handles_forward_slash_unc_path() {
        let result = normalize_path("//server/share/dir/file.txt");
        assert_eq!(result, "\\\\server\\share\\dir\\file.txt");
    }

    #[test]
    fn normalize_path_handles_forward_slash_only() {
        // Pure forward-slash paths (cross-platform compatible)
        let result = normalize_path("/var/log/app.log");
        assert_eq!(
            result,
            if cfg!(windows) {
                r"\var\log\app.log"
            } else {
                "/var/log/app.log"
            }
        );
    }

    // ── delete_path ─────────────────────────────────────────────────

    #[test]
    fn delete_path_permanently_deletes_existing_file() {
        let dir = tempfile::tempdir().expect("create temp dir");
        let file = dir.path().join("test.bin");
        std::fs::write(&file, "data").expect("write test file");

        let result = delete_path(
            file.to_string_lossy().to_string(),
            FileDeletionMode::Permanent,
        );
        assert!(result.expect("delete file"));
        assert!(!file.exists(), "file must be permanently deleted");
    }

    #[test]
    fn delete_path_permanently_deletes_directory_tree() {
        let root = tempfile::tempdir().expect("create temp dir");
        let directory = root.path().join("download");
        std::fs::create_dir_all(directory.join("nested")).expect("create directory tree");
        std::fs::write(directory.join("nested/file.bin"), "data").expect("write file");

        let result = delete_path(
            directory.to_string_lossy().to_string(),
            FileDeletionMode::Permanent,
        );
        assert!(result.expect("delete directory"));
        assert!(
            !directory.exists(),
            "directory tree must be permanently deleted"
        );
    }

    #[test]
    fn delete_path_returns_false_for_nonexistent_path() {
        let result = delete_path(
            "/definitely/does/not/exist/file.bin".to_string(),
            FileDeletionMode::Permanent,
        );
        assert!(!result.expect("missing path is a no-op"));
    }

    #[test]
    fn delete_path_returns_false_for_empty_path() {
        let result = delete_path(String::new(), FileDeletionMode::Permanent);
        assert!(!result.expect("empty path is a no-op"));
    }

    #[test]
    fn sha256_file_matches_known_digest() {
        let dir = tempfile::tempdir().expect("create temp dir");
        let file = dir.path().join("checksum.txt");
        std::fs::write(&file, "hello").expect("write checksum file");
        assert_eq!(
            sha256_path(&file).expect("hash file"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn trash_items_expose_original_names_and_can_be_restored() {
        let root = tempfile::tempdir().expect("create download root");
        let trash = root.path().join(".trash");
        std::fs::create_dir_all(&trash).expect("create trash directory");
        let trashed = trash.join("1700000000000-report.pdf");
        std::fs::write(&trashed, "recover me").expect("write trashed file");

        let items =
            list_trash_items(vec![root.path().to_string_lossy().into_owned()]).expect("list trash");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "report.pdf");
        assert_eq!(items[0].trashed_at, Some(1_700_000_000_000));
        assert_eq!(
            items[0].original_path,
            root.path().join("report.pdf").to_string_lossy()
        );
        assert_eq!(items[0].size, 10);

        let restored = restore_trash_item(items[0].path.clone()).expect("restore trash item");
        assert_eq!(restored, root.path().join("report.pdf").to_string_lossy());
        assert!(root.path().join("report.pdf").is_file());
        assert!(!trashed.exists());
    }

    #[test]
    fn restored_names_do_not_overwrite_existing_files() {
        let root = tempfile::tempdir().expect("create download root");
        let trash = root.path().join(".trash");
        std::fs::create_dir_all(&trash).expect("create trash directory");
        std::fs::write(root.path().join("archive.zip"), "existing").expect("write existing file");
        let trashed = trash.join("1700000000000-2-archive.zip");
        std::fs::write(&trashed, "restored").expect("write trashed file");

        let restored =
            restore_trash_item(trashed.to_string_lossy().into_owned()).expect("restore trash item");
        assert_eq!(
            Path::new(&restored)
                .file_name()
                .and_then(|name| name.to_str()),
            Some("archive (restored).zip")
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("archive.zip")).expect("read original"),
            "existing"
        );
    }

    #[test]
    fn trash_items_can_be_permanently_deleted() {
        let root = tempfile::tempdir().expect("create download root");
        let trash = root.path().join(".trash");
        let directory = trash.join("1700000000000-folder");
        std::fs::create_dir_all(&directory).expect("create trashed directory");
        std::fs::write(directory.join("nested.bin"), "data").expect("write nested file");

        assert!(
            delete_trash_item(directory.to_string_lossy().into_owned()).expect("delete trash item")
        );
        assert!(!directory.exists());
    }

    #[test]
    fn trash_management_rejects_paths_outside_rayload_trash() {
        let root = tempfile::tempdir().expect("create download root");
        let file = root.path().join("ordinary.bin");
        std::fs::write(&file, "data").expect("write file");

        assert!(restore_trash_item(file.to_string_lossy().into_owned()).is_err());
        assert!(delete_trash_item(file.to_string_lossy().into_owned()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn delete_path_removes_symlink_without_following_target() {
        let root = tempfile::tempdir().expect("create temp dir");
        let target = root.path().join("target");
        let link = root.path().join("link");
        std::fs::create_dir_all(&target).expect("create target");
        std::fs::write(target.join("file.bin"), "data").expect("write target file");
        std::os::unix::fs::symlink(&target, &link).expect("create symlink");

        let result = delete_path(
            link.to_string_lossy().to_string(),
            FileDeletionMode::Permanent,
        );
        assert!(result.expect("delete symlink"));
        assert!(!link.exists(), "symlink must be deleted");
        assert!(
            target.join("file.bin").exists(),
            "symlink target must remain"
        );
    }
}

/// One storage location shown in the space analysis.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsageEntry {
    /// Stable identifier the UI translates: `downloads`, `cache`, `data`, `temp`.
    pub key: String,
    pub path: String,
    pub bytes: u64,
    pub exists: bool,
}

/// Reports how much space the downloads, the app cache, app data and the engine
/// temp directory occupy. Missing directories report zero instead of failing.
#[tauri::command]
pub async fn storage_usage(
    app: AppHandle,
    download_dir: String,
    temp_dir: String,
) -> Result<Vec<StorageUsageEntry>, AppError> {
    let cache_dir = app.path().app_cache_dir().ok();
    let data_dir = app.path().app_data_dir().ok();
    let mut entries = Vec::new();
    let candidates = [
        ("downloads", Some(PathBuf::from(download_dir))),
        ("cache", cache_dir.clone()),
        ("data", data_dir),
        (
            "temp",
            if temp_dir.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(temp_dir))
            },
        ),
    ];
    for (key, path) in candidates {
        let Some(path) = path else { continue };
        let exists = path.is_dir();
        let bytes = if exists {
            tauri::async_runtime::spawn_blocking({
                let path = path.clone();
                move || directory_size(&path)
            })
            .await
            .unwrap_or(0)
        } else {
            0
        };
        entries.push(StorageUsageEntry {
            key: key.to_string(),
            path: path.display().to_string(),
            bytes,
            exists,
        });
    }
    Ok(entries)
}

/// Result of clearing the download cache.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedDownloadCache {
    pub files: usize,
    pub bytes: u64,
}

/// Removes orphaned `.aria2` control files whose data file is gone and empties
/// the app cache directory. Active downloads are never touched: their control
/// file still has its data file next to it.
#[tauri::command]
pub async fn clear_download_cache(
    app: AppHandle,
    download_dir: String,
) -> Result<ClearedDownloadCache, AppError> {
    let cache_dir = app.path().app_cache_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let mut cleared = ClearedDownloadCache { files: 0, bytes: 0 };
        let download_root = PathBuf::from(download_dir);
        if let Ok(entries) = std::fs::read_dir(&download_root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|value| value.to_str()) != Some("aria2") {
                    continue;
                }
                let data_path = path.with_extension("");
                if data_path.exists() {
                    continue;
                }
                let bytes = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
                if std::fs::remove_file(&path).is_ok() {
                    cleared.files += 1;
                    cleared.bytes += bytes;
                }
            }
        }
        if let Some(cache_dir) = cache_dir {
            if let Ok(entries) = std::fs::read_dir(&cache_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let bytes = if path.is_dir() {
                        directory_size(&path)
                    } else {
                        entry.metadata().map(|metadata| metadata.len()).unwrap_or(0)
                    };
                    let removed = if path.is_dir() {
                        std::fs::remove_dir_all(&path).is_ok()
                    } else {
                        std::fs::remove_file(&path).is_ok()
                    };
                    if removed {
                        cleared.files += 1;
                        cleared.bytes += bytes;
                    }
                }
            }
        }
        Ok(cleared)
    })
    .await
    .map_err(|error| AppError::Io(format!("Cache cleanup worker failed: {error}")))?
}
