//! Web file transfer service: session auth, safe file index, and chunked disk uploads.

pub mod routes;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand_core::{OsRng, RngCore};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tauri_plugin_store::StoreExt;

use crate::api_server::Backend;

pub const CODE_TTL: Duration = Duration::from_secs(600);
pub const SESSION_TTL: Duration = Duration::from_secs(1800);
pub const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
pub const MAX_AUTH_FAILURES: u32 = 5;
pub const DISK_FREE_BUFFER_BYTES: u64 = 64 * 1024 * 1024;
const STALE_TEMP_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WebFileSource {
    Task,
    Received,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebFileView {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub source: WebFileSource,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebUploadView {
    pub id: String,
    pub name: String,
    pub total_size: u64,
    pub received_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct AllowedWebFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub source: WebFileSource,
    pub path: PathBuf,
    pub allowed_root: PathBuf,
}

impl AllowedWebFile {
    pub fn view(&self) -> WebFileView {
        WebFileView {
            id: self.id.clone(),
            name: self.name.clone(),
            size: self.size,
            source: self.source,
        }
    }
}

pub struct ActiveUpload {
    pub id: String,
    pub name: String,
    pub temp_path: PathBuf,
    pub total_size: u64,
    pub received_bytes: u64,
    pub created_at: Instant,
    pub writing: bool,
}

struct PairingCodeState {
    code: String,
    expires_at: Instant,
    expires_unix_ms: u64,
}

struct WebSession {
    id_digest: String,
    last_active: Instant,
}

struct RateLimitEntry {
    failures: u32,
    blocked_until: Option<Instant>,
}

pub struct WebTransferState {
    enabled: AtomicBool,
    pairing: Mutex<Option<PairingCodeState>>,
    sessions: Mutex<HashMap<String, WebSession>>,
    rate_limits: Mutex<HashMap<IpAddr, RateLimitEntry>>,
    pub(crate) uploads: Mutex<HashMap<String, ActiveUpload>>,
    file_index: Mutex<HashMap<String, AllowedWebFile>>,
    path_ids: Mutex<HashMap<(String, String), String>>,
    backend: RwLock<Option<Arc<dyn Backend>>>,
    app: RwLock<Option<AppHandle>>,
    receive_dir_override: RwLock<Option<PathBuf>>,
    last_emit_ms: AtomicU64,
}

impl Default for WebTransferState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl WebTransferState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
            pairing: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            rate_limits: Mutex::new(HashMap::new()),
            uploads: Mutex::new(HashMap::new()),
            file_index: Mutex::new(HashMap::new()),
            path_ids: Mutex::new(HashMap::new()),
            backend: RwLock::new(None),
            app: RwLock::new(None),
            receive_dir_override: RwLock::new(None),
            last_emit_ms: AtomicU64::new(0),
        }
    }

    pub fn attach(&self, app: AppHandle, backend: Arc<dyn Backend>) {
        *self
            .app
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(app.clone());
        *self
            .backend
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(backend);
        let enabled = read_pref_bool(&app, "webTransferEnabled", false);
        self.enabled.store(enabled, Ordering::SeqCst);
        if enabled {
            self.rotate_code();
        }
        let receive = self.receive_dir();
        tauri::async_runtime::spawn(async move {
            cleanup_stale_temps(&receive).await;
        });
    }

    #[cfg(test)]
    pub fn set_test_backend(&self, backend: Arc<dyn Backend>, receive_dir: PathBuf) {
        *self
            .backend
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(backend);
        *self
            .receive_dir_override
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(receive_dir);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
        if enabled {
            self.rotate_code();
        } else {
            self.revoke_all_sessions();
            *self
                .pairing
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            self.cleanup_active_uploads();
        }
        if let Some(app) = self.app_handle() {
            let _ = save_pref_bool(&app, "webTransferEnabled", enabled);
        }
        self.emit_updated(true);
    }

    /// Called after the LAN/Web port changes: clears sessions whose Origin changed.
    pub fn on_port_changed(&self) {
        self.revoke_all_sessions();
        if self.is_enabled() {
            self.rotate_code();
        }
        self.emit_updated(true);
    }

    pub fn current_pairing_code(&self) -> (String, u64) {
        if !self.is_enabled() {
            return (String::new(), 0);
        }
        let mut guard = self
            .pairing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let expired = guard
            .as_ref()
            .is_none_or(|state| Instant::now() >= state.expires_at);
        if expired {
            let fresh = generate_pairing_state();
            let tuple = (fresh.code.clone(), fresh.expires_unix_ms);
            *guard = Some(fresh);
            return tuple;
        }
        match guard.as_ref() {
            Some(state) => (state.code.clone(), state.expires_unix_ms),
            None => (String::new(), 0),
        }
    }

    pub fn rotate_code(&self) -> (String, u64) {
        let next = generate_pairing_state();
        let tuple = (next.code.clone(), next.expires_unix_ms);
        *self
            .pairing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(next);
        tuple
    }

    pub fn active_session_count(&self) -> usize {
        let mut guard = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|_, session| session.last_active.elapsed() <= SESSION_TTL);
        guard.len()
    }

    pub fn revoke_all_sessions(&self) {
        let mut guard = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.clear();
    }

    pub fn active_uploads(&self) -> Vec<WebUploadView> {
        self.uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .map(|entry| WebUploadView {
                id: entry.id.clone(),
                name: entry.name.clone(),
                total_size: entry.total_size,
                received_bytes: entry.received_bytes,
            })
            .collect()
    }

    pub fn receive_dir(&self) -> PathBuf {
        if let Some(dir) = self
            .receive_dir_override
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
        {
            return dir;
        }
        let base = self
            .app_handle()
            .and_then(|app| read_pref_string(&app, "dir"))
            .map(|dir| expand_tilde(&dir))
            .filter(|path| !path.as_os_str().is_empty())
            .or_else(dirs::download_dir)
            .unwrap_or_else(std::env::temp_dir);
        base.join("WebTransfer")
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.receive_dir().join(".web-transfer")
    }

    pub fn check_rate_limited(&self, ip: IpAddr) -> bool {
        let mut guard = self
            .rate_limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(entry) = guard.get_mut(&ip) else {
            return false;
        };
        if let Some(until) = entry.blocked_until {
            if Instant::now() < until {
                return true;
            }
            entry.failures = 0;
            entry.blocked_until = None;
        }
        false
    }

    pub fn record_auth_failure(&self, ip: IpAddr) {
        let mut guard = self
            .rate_limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.entry(ip).or_insert(RateLimitEntry {
            failures: 0,
            blocked_until: None,
        });
        entry.failures += 1;
        if entry.failures >= MAX_AUTH_FAILURES {
            entry.blocked_until = Some(Instant::now() + RATE_LIMIT_WINDOW);
        }
    }

    pub fn reset_rate_limit(&self, ip: IpAddr) {
        self.rate_limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&ip);
    }

    pub fn redeem_pairing_code(&self, submitted: &str) -> Option<String> {
        let normalized = submitted.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return None;
        }
        let mut guard = self
            .pairing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let valid = guard.as_ref().is_some_and(|state| {
            Instant::now() < state.expires_at && constant_time_eq(&state.code, &normalized)
        });
        if !valid {
            return None;
        }
        *guard = Some(generate_pairing_state());
        drop(guard);

        let token = generate_session_token();
        let digest = short_digest(&token);
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                token.clone(),
                WebSession {
                    id_digest: digest.clone(),
                    last_active: Instant::now(),
                },
            );
        log::info!(target: "web_transfer", "web session created id={digest}");
        self.emit_updated(true);
        Some(token)
    }

    pub fn validate_session(&self, token: &str) -> Option<String> {
        let mut guard = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|_, session| session.last_active.elapsed() <= SESSION_TTL);
        let session = guard.get_mut(token)?;
        session.last_active = Instant::now();
        Some(session.id_digest.clone())
    }

    pub fn remove_session(&self, token: &str) {
        if let Some(removed) = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(token)
        {
            log::info!(
                target: "web_transfer",
                "web session signed out id={}",
                removed.id_digest
            );
            self.emit_updated(true);
        }
    }

    pub async fn list_files(&self) -> Vec<AllowedWebFile> {
        let mut entries = Vec::new();
        let backend = self
            .backend
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(backend) = backend {
            if let Ok(completed) = backend.completed_single_files().await {
                for item in completed {
                    if let Some(root) = item.path.parent() {
                        let id = self.stable_file_id("task", &item.path);
                        entries.push(AllowedWebFile {
                            id,
                            name: item.filename,
                            size: item.size,
                            source: WebFileSource::Task,
                            allowed_root: root.to_path_buf(),
                            path: item.path,
                        });
                    }
                }
            }
        }

        let receive = self.receive_dir();
        if let Ok(mut read_dir) = tokio::fs::read_dir(&receive).await {
            while let Ok(Some(entry)) = read_dir.next_entry().await {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(file_type) = entry.file_type().await else {
                    continue;
                };
                if !file_type.is_file() {
                    continue;
                }
                let Ok(metadata) = entry.metadata().await else {
                    continue;
                };
                let path = entry.path();
                let id = self.stable_file_id("received", &path);
                entries.push(AllowedWebFile {
                    id,
                    name,
                    size: metadata.len(),
                    source: WebFileSource::Received,
                    path,
                    allowed_root: receive.clone(),
                });
            }
        }

        entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let mut index = self
            .file_index
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        index.clear();
        for item in &entries {
            index.insert(item.id.clone(), item.clone());
        }
        entries
    }

    pub fn lookup_file(&self, id: &str) -> Option<AllowedWebFile> {
        self.file_index
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    pub fn resolve_contained_file(&self, id: &str) -> Option<(PathBuf, String, u64)> {
        let entry = self.lookup_file(id)?;
        let canonical_root = std::fs::canonicalize(&entry.allowed_root).ok()?;
        let canonical_file = std::fs::canonicalize(&entry.path).ok()?;
        if !canonical_file.starts_with(&canonical_root) || !canonical_file.is_file() {
            return None;
        }
        let size = std::fs::metadata(&canonical_file).ok()?.len();
        Some((canonical_file, entry.name, size))
    }

    pub fn emit_updated(&self, force: bool) {
        let now_ms = unix_now_ms();
        if !force {
            let prev = self.last_emit_ms.load(Ordering::Relaxed);
            if now_ms.saturating_sub(prev) < 250 {
                return;
            }
        }
        self.last_emit_ms.store(now_ms, Ordering::Relaxed);
        if let Some(app) = self.app_handle() {
            let _ = app.emit("web-transfer:updated", ());
        }
    }

    fn app_handle(&self) -> Option<AppHandle> {
        self.app
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn stable_file_id(&self, source: &str, path: &Path) -> String {
        let key = (source.to_string(), path.to_string_lossy().to_string());
        let mut guard = self
            .path_ids
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(existing) = guard.get(&key) {
            return existing.clone();
        }
        let id = uuid::Uuid::new_v4().to_string();
        guard.insert(key, id.clone());
        id
    }

    fn cleanup_active_uploads(&self) {
        let drained: Vec<ActiveUpload> = self
            .uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain()
            .map(|(_, entry)| entry)
            .collect();
        for upload in drained {
            let _ = std::fs::remove_file(upload.temp_path);
        }
    }
}

pub fn validate_transfer_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("filename is empty".into());
    }
    if trimmed.contains(['/', '\\']) || trimmed.contains("..") {
        return Err("invalid filename".into());
    }
    crate::services::downloads::validate_filename(trimmed).map_err(|error| error.to_string())?;
    Ok(trimmed.to_string())
}

pub fn unique_target_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("file");
    let ext = path.extension().and_then(|e| e.to_str());
    for index in 1..10_000 {
        let numbered = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem} ({index}).{ext}"),
            _ => format!("{stem} ({index})"),
        };
        let path = dir.join(numbered);
        if !path.exists() {
            return path;
        }
    }
    dir.join(format!("{stem}-{}", uuid::Uuid::new_v4()))
}

/// Atomically moves `temp_path` into `dir` under a non-colliding filename
/// without ever replacing an existing file.
///
/// Uses `hard_link` (atomic `EEXIST`/`ERROR_ALREADY_EXISTS` on both POSIX and
/// Windows NTFS) followed by removing `temp_path`. On filesystems that reject
/// hard links (e.g. Android FUSE/sdcard or cross-device mounts), falls back to
/// `OpenOptions::create_new(true)` + copy + remove, which is also atomic
/// no-replace.
pub fn finalize_unique_no_replace(
    temp_path: &Path,
    dir: &Path,
    filename: &str,
) -> std::io::Result<PathBuf> {
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("file");
    let ext = path.extension().and_then(|e| e.to_str());

    for index in 0..10_000usize {
        let candidate_name = if index == 0 {
            filename.to_string()
        } else {
            match ext {
                Some(ext) if !ext.is_empty() => format!("{stem} ({index}).{ext}"),
                _ => format!("{stem} ({index})"),
            }
        };
        let candidate = dir.join(candidate_name);
        match std::fs::hard_link(temp_path, &candidate) {
            Ok(()) => {
                let _ = std::fs::remove_file(temp_path);
                return Ok(candidate);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::Unsupported
                        | std::io::ErrorKind::PermissionDenied
                        | std::io::ErrorKind::Other
                ) =>
            {
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&candidate)
                {
                    Ok(mut dst) => {
                        let copy_res = (|| -> std::io::Result<()> {
                            let mut src = std::fs::File::open(temp_path)?;
                            std::io::copy(&mut src, &mut dst)?;
                            dst.sync_all()?;
                            Ok(())
                        })();
                        if let Err(copy_err) = copy_res {
                            drop(dst);
                            let _ = std::fs::remove_file(&candidate);
                            return Err(copy_err);
                        }
                        let _ = std::fs::remove_file(temp_path);
                        return Ok(candidate);
                    }
                    Err(open_err) if open_err.kind() == std::io::ErrorKind::AlreadyExists => {
                        continue;
                    }
                    Err(open_err) => return Err(open_err),
                }
            }
            Err(err) => return Err(err),
        }
    }

    let fallback = dir.join(format!("{stem}-{}", uuid::Uuid::new_v4()));
    std::fs::hard_link(temp_path, &fallback)?;
    let _ = std::fs::remove_file(temp_path);
    Ok(fallback)
}

async fn cleanup_stale_temps(receive_dir: &Path) {
    let temp_dir = receive_dir.join(".web-transfer");
    let Ok(mut entries) = tokio::fs::read_dir(&temp_dir).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if modified.elapsed().is_ok_and(|age| age > STALE_TEMP_TTL) {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
}

fn generate_pairing_state() -> PairingCodeState {
    let mut random = [0u8; 8];
    OsRng.fill_bytes(&mut random);
    let code: String = random
        .iter()
        .map(|byte| CODE_ALPHABET[(*byte as usize) % CODE_ALPHABET.len()] as char)
        .collect();
    let expires_at = Instant::now() + CODE_TTL;
    let expires_unix_ms = unix_now_ms().saturating_add(CODE_TTL.as_millis() as u64);
    PairingCodeState {
        code,
        expires_at,
        expires_unix_ms,
    }
}

fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    for byte in bytes {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

fn short_digest(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3]
    )
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn expand_tilde(raw: &str) -> PathBuf {
    match raw.strip_prefix('~') {
        Some(rest) => dirs::home_dir()
            .unwrap_or_default()
            .join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(raw),
    }
}

fn read_pref_bool(app: &AppHandle, key: &str, default: bool) -> bool {
    app.store("config.json")
        .ok()
        .and_then(|s| s.get("preferences"))
        .and_then(|p| p.get(key)?.as_bool())
        .unwrap_or(default)
}

fn read_pref_string(app: &AppHandle, key: &str) -> Option<String> {
    app.store("config.json")
        .ok()
        .and_then(|s| s.get("preferences"))
        .and_then(|p| p.get(key)?.as_str().map(str::to_string))
}

fn save_pref_bool(app: &AppHandle, key: &str, value: bool) -> Result<(), String> {
    let store = app.store("config.json").map_err(|e| e.to_string())?;
    let mut preferences = store
        .get("preferences")
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = preferences.as_object_mut() {
        obj.insert(key.into(), serde_json::json!(value));
    }
    store.set("preferences", preferences);
    store.save().map_err(|e| e.to_string())
}
