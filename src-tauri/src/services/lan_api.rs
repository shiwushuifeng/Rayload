//! Wires the LAN control API to the task service and the auth layer.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;

use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;
use tokio::sync::{watch, Mutex};

use crate::api_auth::{AuthService, PairingRequestView, PendingPairData, HEARTBEAT_TTL};
use crate::api_server::{
    self, Backend, BackendFuture, DeviceStatus, HandoffFile, HandoffRequest, HandoffResult,
    HandoffTask, HandoffTaskFile, HistoryDay, HistoryExtension, HistoryStats, TaskAction,
    TaskChecksum, WebCompletedFile,
};
use crate::database::{Database, HistoryRecord};
use crate::lan_client;
use crate::services::tasks::TaskService;
use crate::services::web_transfer::WebTransferState;

/// Loads the persistent server identity and the admin credentials.
///
/// Credentials come from `preferences.lanApiUsername` / `lanApiPassword`
/// (written by the LAN settings UI) with environment fallbacks for headless
/// runs. Empty credentials lock every protected endpoint.
pub struct LanAuthState(pub Arc<AuthService>);

pub fn init_auth(app: &tauri::AppHandle) -> Arc<AuthService> {
    let username = read_pref(app, "lanApiUsername")
        .or_else(|| std::env::var("RAYLOAD_LAN_USERNAME").ok())
        .unwrap_or_default();
    let password = read_pref(app, "lanApiPassword")
        .or_else(|| std::env::var("RAYLOAD_LAN_PASSWORD").ok())
        .unwrap_or_default();
    if username.is_empty() || password.is_empty() {
        log::warn!(
            "lan_api: admin credentials are not configured; protected endpoints reject requests"
        );
    }

    let identity = app
        .path()
        .app_local_data_dir()
        .ok()
        .map(|directory| directory.join("lan").join("identity.key"));
    let mut service = match identity {
        Some(path) => match AuthService::load_or_create(&path, &username, &password, HEARTBEAT_TTL)
        {
            Ok(service) => service,
            Err(error) => {
                log::warn!(
                    target: "lan_api",
                    event = "lan_identity_load_failed",
                    error:% = error;
                    "lan_identity_load_failed"
                );
                AuthService::new(&username, &password, HEARTBEAT_TTL)
            }
        },
        None => AuthService::new(&username, &password, HEARTBEAT_TTL),
    };
    let device_name =
        read_pref(app, "lanDeviceName").unwrap_or_else(crate::api_server::device_name);
    service.set_device_name(&device_name);
    crate::lan_discovery::set_device_name(&device_name);
    crate::lan_discovery::set_fingerprint(&service.fingerprint());
    Arc::new(service)
}

struct ActiveListeners {
    shutdown: watch::Sender<bool>,
    handles: Vec<tauri::async_runtime::JoinHandle<()>>,
}

/// Manages the live LAN/Web HTTP listener so its port can be rebound at runtime.
pub struct LanApiServerState {
    port: AtomicU16,
    backend: Arc<dyn Backend>,
    auth: Arc<AuthService>,
    web: Arc<WebTransferState>,
    active: Mutex<Option<ActiveListeners>>,
}

impl LanApiServerState {
    pub fn current_port(&self) -> u16 {
        self.port.load(Ordering::SeqCst)
    }

    pub async fn rebind(&self, app: &AppHandle, new_port: u16) -> Result<u16, String> {
        validate_lan_port(app, new_port).await?;
        let current = self.current_port();
        if current == new_port && self.active.lock().await.is_some() {
            save_pref_u16(app, "lanApiPort", new_port)?;
            return Ok(new_port);
        }

        self.bind_port_internal(new_port).await?;
        save_pref_u16(app, "lanApiPort", new_port)?;
        self.web.on_port_changed();
        Ok(new_port)
    }

    async fn bind_port_internal(&self, new_port: u16) -> Result<(), String> {
        let listeners = api_server::bind_listeners(new_port)
            .await
            .map_err(|error| format!("port {new_port} could not be bound: {error}"))?;

        let mut active = self.active.lock().await;
        if let Some(previous) = active.take() {
            let _ = previous.shutdown.send(true);
            for handle in previous.handles {
                handle.abort();
            }
        }

        let (shutdown, _) = watch::channel(false);
        let handles = spawn_listener_tasks(
            listeners,
            Arc::clone(&self.backend),
            Arc::clone(&self.auth),
            Arc::clone(&self.web),
            &shutdown,
        );
        *active = Some(ActiveListeners { shutdown, handles });
        drop(active);

        self.port.store(new_port, Ordering::SeqCst);
        crate::lan_discovery::set_api_port(new_port);
        Ok(())
    }
}

pub fn read_lan_port(app: &AppHandle) -> u16 {
    let port = app
        .store("config.json")
        .ok()
        .and_then(|s| s.get("preferences"))
        .and_then(|p| p.get("lanApiPort")?.as_u64())
        .and_then(|value| u16::try_from(value).ok())
        .filter(|port| *port >= 1024);
    port.unwrap_or(lan_client::API_PORT)
}

async fn validate_lan_port(app: &AppHandle, port: u16) -> Result<(), String> {
    if port < 1024 {
        return Err("port must be between 1024 and 65535".into());
    }
    if port == crate::lan_discovery::DISCOVERY_PORT {
        return Err(format!("port {port} is reserved for LAN discovery"));
    }
    let ext_port = crate::services::http_api::read_extension_api_port(app).await;
    if port == ext_port {
        return Err(format!("port {port} conflicts with extension API port"));
    }
    let rpc_port = app
        .store("config.json")
        .ok()
        .and_then(|s| s.get("preferences"))
        .and_then(|p| p.get("rpcListenPort")?.as_u64())
        .and_then(|value| u16::try_from(value).ok())
        .unwrap_or(crate::engine::DEFAULT_RPC_PORT);
    if port == rpc_port {
        return Err(format!("port {port} conflicts with Aria2 RPC port"));
    }
    Ok(())
}

fn spawn_listener_tasks(
    listeners: Vec<tokio::net::TcpListener>,
    backend: Arc<dyn Backend>,
    auth: Arc<AuthService>,
    web: Arc<WebTransferState>,
    shutdown: &watch::Sender<bool>,
) -> Vec<tauri::async_runtime::JoinHandle<()>> {
    listeners
        .into_iter()
        .map(|listener| {
            let backend = Arc::clone(&backend);
            let auth = Arc::clone(&auth);
            let web = Arc::clone(&web);
            let rx = shutdown.subscribe();
            tauri::async_runtime::spawn(async move {
                if let Err(error) =
                    api_server::serve_with_shutdown(listener, backend, auth, Some(web), rx).await
                {
                    log::warn!(
                        target: "lan_api",
                        event = "lan_api_serve_failed",
                        error:% = error;
                        "lan_api_serve_failed"
                    );
                }
            })
        })
        .collect()
}

/// Starts the LAN/Web HTTP listener on the configured port once per process.
/// A bind failure is logged and never blocks startup.
pub fn spawn(
    app: &AppHandle,
    tasks: Arc<TaskService>,
    auth: Arc<AuthService>,
    database: Arc<Database>,
    web: Arc<WebTransferState>,
) -> Arc<LanApiServerState> {
    let store_path = app
        .path()
        .app_local_data_dir()
        .map(|directory| directory.join("lan").join("peers.json"))
        .unwrap_or_default();
    let backend: Arc<dyn Backend> = Arc::new(TaskBackend {
        tasks,
        database,
        auth: Arc::clone(&auth),
        app: app.clone(),
        store_path,
    });
    web.attach(app.clone(), Arc::clone(&backend));

    let initial_port = read_lan_port(app);
    crate::lan_discovery::set_api_port(initial_port);

    let state = Arc::new(LanApiServerState {
        port: AtomicU16::new(initial_port),
        backend: Arc::clone(&backend),
        auth: Arc::clone(&auth),
        web: Arc::clone(&web),
        active: Mutex::new(None),
    });

    let state_bg = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        let listeners = match api_server::bind_listeners(initial_port).await {
            Ok(listeners) => listeners,
            Err(error) => {
                log::warn!(
                    target: "lan_api",
                    event = "lan_api_bind_failed",
                    port = initial_port,
                    error:% = error;
                    "lan_api_bind_failed"
                );
                return;
            }
        };
        let (shutdown, _) = watch::channel(false);
        let handles = spawn_listener_tasks(
            listeners,
            Arc::clone(&state_bg.backend),
            Arc::clone(&state_bg.auth),
            Arc::clone(&state_bg.web),
            &shutdown,
        );
        *state_bg.active.lock().await = Some(ActiveListeners { shutdown, handles });
    });

    state
}

struct TaskBackend {
    tasks: Arc<TaskService>,
    database: Arc<Database>,
    auth: Arc<AuthService>,
    app: AppHandle,
    store_path: PathBuf,
}

impl Backend for TaskBackend {
    fn status(&self) -> BackendFuture<DeviceStatus> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            let stat = tasks
                .get_global_stat()
                .await
                .map_err(|error| error.to_string())?;
            Ok(DeviceStatus {
                download_speed: stat.download_speed.parse().unwrap_or(0),
                active_tasks: stat.num_active.parse().unwrap_or(0),
            })
        })
    }

    fn history_stats(&self) -> BackendFuture<HistoryStats> {
        let database = Arc::clone(&self.database);
        Box::pin(async move {
            let records = database
                .get_records(Some("complete"))
                .await
                .map_err(|error| error.to_string())?;
            Ok(aggregate_history(records))
        })
    }

    fn handoff(&self, request: HandoffRequest) -> BackendFuture<HandoffResult> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            if let Some(name) = request.filename.as_deref() {
                crate::services::downloads::validate_filename(name)
                    .map_err(|error| error.to_string())?;
            }
            let options = match request.filename {
                Some(name) => serde_json::json!({ "out": name }),
                None => serde_json::json!({}),
            };
            let gid = tasks
                .add_uri(vec![request.url], options)
                .await
                .map_err(|error| error.to_string())?;
            Ok(HandoffResult { gid })
        })
    }

    fn task(&self, gid: String) -> BackendFuture<HandoffTask> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            let task = tasks
                .tell_status(&gid)
                .await
                .map_err(|error| error.to_string())?;
            let files = task
                .files
                .iter()
                .map(|file| HandoffTaskFile {
                    index: file.index.clone(),
                    path: file.path.clone(),
                    length: file.length.parse().unwrap_or(0),
                    completed_length: file.completed_length.parse().unwrap_or(0),
                    selected: file.selected != "false",
                })
                .collect::<Vec<_>>();
            let filename = task
                .files
                .first()
                .map(|file| {
                    file.path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or_default()
                        .to_string()
                })
                .unwrap_or_default();
            Ok(HandoffTask {
                gid: task.gid,
                status: task.status,
                total_length: task.total_length.parse().unwrap_or(0),
                completed_length: task.completed_length.parse().unwrap_or(0),
                download_speed: task.download_speed.parse().unwrap_or(0),
                filename,
                dir: task.dir,
                files,
                seeder: task.seeder.as_deref() == Some("true"),
                bittorrent: task.bittorrent.is_some(),
                ed2k: task.ed2k.is_some(),
            })
        })
    }

    fn task_file(&self, gid: String) -> BackendFuture<HandoffFile> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            let task = tasks
                .tell_status(&gid)
                .await
                .map_err(|error| error.to_string())?;
            if task.status != "complete" && task.seeder.as_deref() != Some("true") {
                return Err("task is not complete".into());
            }
            let file = task
                .files
                .iter()
                .find(|file| file.selected != "false")
                .or_else(|| task.files.first())
                .ok_or("task has no file")?;
            let path = PathBuf::from(&file.path);
            let metadata = tokio::fs::metadata(&path)
                .await
                .map_err(|error| format!("cannot read task file: {error}"))?;
            if !metadata.is_file() {
                return Err("only single-file tasks can be sent to another device".into());
            }
            let filename = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("download")
                .to_string();
            Ok(HandoffFile {
                path,
                filename,
                length: metadata.len(),
            })
        })
    }

    fn task_checksum(&self, gid: String) -> BackendFuture<TaskChecksum> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            let task = tasks
                .tell_status(&gid)
                .await
                .map_err(|error| error.to_string())?;
            if task.status != "complete" && task.seeder.as_deref() != Some("true") {
                return Err("task is not complete".into());
            }
            let path = task
                .files
                .iter()
                .find(|file| file.selected != "false")
                .or_else(|| task.files.first())
                .map(|file| PathBuf::from(&file.path))
                .ok_or("task has no file")?;
            let digests = tauri::async_runtime::spawn_blocking(move || {
                crate::commands::checksum::file_digests_sync(&path)
            })
            .await
            .map_err(|error| format!("checksum worker failed: {error}"))?
            .map_err(|error| error.to_string())?;
            Ok(TaskChecksum {
                md5: digests.md5,
                sha1: digests.sha1,
                sha256: digests.sha256,
                sha512: digests.sha512,
                size: digests.size,
            })
        })
    }

    fn task_action(&self, gid: String, action: TaskAction) -> BackendFuture<()> {
        let tasks = Arc::clone(&self.tasks);
        let database = Arc::clone(&self.database);
        Box::pin(async move {
            if matches!(action, TaskAction::StopSeeding) {
                let task = tasks
                    .tell_status(&gid)
                    .await
                    .map_err(|error| error.to_string())?;
                if !crate::commands::aria2::is_p2p_sharing_task(&task) {
                    return Err("task is not seeding".into());
                }
                let event = crate::services::monitor::TaskEvent::from_aria2(&task);
                let record = crate::services::monitor::build_history_record_with_added_at(
                    &event,
                    crate::services::monitor::events::P2P_DOWNLOAD_COMPLETE,
                    database
                        .get_task_birth(&gid)
                        .await
                        .map_err(|error| error.to_string())?,
                );
                database
                    .add_record(&record)
                    .await
                    .map_err(|error| error.to_string())?;
                crate::commands::aria2::remove_engine_task(&tasks, &gid)
                    .await
                    .map_err(|error| error.to_string())?;
                return Ok(());
            }
            let result = match action {
                TaskAction::Pause => tasks.pause(&gid).await,
                TaskAction::Unpause => tasks.unpause(&gid).await,
                TaskAction::Remove => match tasks.force_remove(&gid).await {
                    // Completed downloads have no active entry to cancel, so
                    // fall back to dropping the stored result from the list.
                    Ok(value) => Ok(value),
                    Err(error) => tasks.remove_download_result(&gid).await.map_err(|_| error),
                },
                TaskAction::StopSeeding => unreachable!(),
            };
            result.map_err(|error| error.to_string())?;
            Ok(())
        })
    }

    fn requires_pair_approval(&self) -> bool {
        true
    }

    fn notify_pair_request(&self, request: &PairingRequestView) {
        if let Err(error) = self.app.emit("lan:pair-request", request) {
            log::warn!(target: "lan_api", "pair request event failed: {error}");
        }
    }

    fn complete_pair(&self, data: PendingPairData) -> BackendFuture<String> {
        let auth = Arc::clone(&self.auth);
        let app = self.app.clone();
        let store_path = self.store_path.clone();
        Box::pin(async move {
            let device_id = lan_client::complete_pair(&store_path, &data, &auth).await?;
            if let Err(error) = app.emit("lan:paired", &data.name) {
                log::warn!(target: "lan_api", "paired event failed: {error}");
            }
            Ok(device_id)
        })
    }

    fn forget_device(&self, device_id: &str) -> BackendFuture<()> {
        let app = self.app.clone();
        let store_path = self.store_path.clone();
        let device_id = device_id.to_string();
        Box::pin(async move {
            lan_client::remove_device(&store_path, &device_id)?;
            if let Err(error) = app.emit("lan:unpaired", &device_id) {
                log::warn!(target: "lan_api", "unpaired event failed: {error}");
            }
            Ok(())
        })
    }

    fn completed_single_files(&self) -> BackendFuture<Vec<WebCompletedFile>> {
        let tasks = Arc::clone(&self.tasks);
        Box::pin(async move {
            let mut candidates = tasks.tell_all_stopped().await.unwrap_or_default();
            if let Ok(active) = tasks.tell_active().await {
                candidates.extend(
                    active
                        .into_iter()
                        .filter(|task| task.seeder.as_deref() == Some("true")),
                );
            }
            let mut results = Vec::new();
            for task in candidates {
                if task.status != "complete" && task.seeder.as_deref() != Some("true") {
                    continue;
                }
                let selected: Vec<_> = task
                    .files
                    .iter()
                    .filter(|file| file.selected != "false")
                    .collect();
                let picked = if selected.len() == 1 {
                    selected[0]
                } else if task.files.len() == 1 {
                    &task.files[0]
                } else {
                    continue;
                };
                if picked.path.is_empty() {
                    continue;
                }
                let path = PathBuf::from(&picked.path);
                let Ok(metadata) = tokio::fs::metadata(&path).await else {
                    continue;
                };
                if !metadata.is_file() {
                    continue;
                }
                let filename = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("download")
                    .to_string();
                results.push(WebCompletedFile {
                    gid: task.gid,
                    path,
                    filename,
                    size: metadata.len(),
                });
            }
            Ok(results)
        })
    }
}

fn completed_date(value: &str) -> Option<NaiveDate> {
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Some(parsed.with_timezone(&Local).date_naive());
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok()?;
    Some(
        Utc.from_utc_datetime(&naive)
            .with_timezone(&Local)
            .date_naive(),
    )
}

fn file_extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Builds compact aggregates so paired devices never need the full history.
pub(crate) fn aggregate_history(records: Vec<HistoryRecord>) -> HistoryStats {
    let today = Local::now().date_naive();
    let start = today - Duration::days(6);
    let mut days = (0..7)
        .map(|offset| HistoryDay {
            date: (start + Duration::days(offset))
                .format("%Y-%m-%d")
                .to_string(),
            bytes: 0,
        })
        .collect::<Vec<_>>();
    let mut extensions = std::collections::BTreeMap::<String, (u64, u64)>::new();
    let mut total_bytes = 0u64;
    let mut total_tasks = 0u64;

    for record in records {
        let bytes = record.total_length.unwrap_or_default().max(0) as u64;
        total_bytes = total_bytes.saturating_add(bytes);
        total_tasks = total_tasks.saturating_add(1);
        let entry = extensions.entry(file_extension(&record.name)).or_default();
        entry.0 = entry.0.saturating_add(bytes);
        entry.1 = entry.1.saturating_add(1);

        let stamp = record
            .completed_at
            .as_deref()
            .or(record.created_at.as_deref());
        let Some(date) = stamp.and_then(completed_date) else {
            continue;
        };
        let offset = (date - start).num_days();
        if (0..7).contains(&offset) {
            days[offset as usize].bytes = days[offset as usize].bytes.saturating_add(bytes);
        }
    }

    HistoryStats {
        total_bytes,
        total_tasks,
        days,
        extensions: extensions
            .into_iter()
            .map(|(extension, (bytes, tasks))| HistoryExtension {
                extension,
                bytes,
                tasks,
            })
            .collect(),
    }
}

fn read_pref(app: &tauri::AppHandle, key: &str) -> Option<String> {
    let store = app.store("config.json").ok()?;
    let preferences = store.get("preferences")?;
    Some(preferences.get(key)?.as_str()?.to_string()).filter(|value| !value.is_empty())
}

fn save_pref_u16(app: &tauri::AppHandle, key: &str, value: u16) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, bytes: i64, completed_at: String) -> HistoryRecord {
        HistoryRecord {
            id: None,
            gid: name.to_string(),
            name: name.to_string(),
            uri: None,
            dir: None,
            total_length: Some(bytes),
            status: "complete".into(),
            task_type: None,
            added_at: None,
            created_at: None,
            completed_at: Some(completed_at),
            meta: None,
        }
    }

    #[test]
    fn history_aggregates_extensions_and_recent_days() {
        let now = Local::now().to_rfc3339();
        let old = (Local::now() - Duration::days(30)).to_rfc3339();
        let stats = aggregate_history(vec![
            record("movie.MP4", 100, now.clone()),
            record("notes", 50, now),
            record("old.bin", 25, old),
        ]);

        assert_eq!(stats.total_bytes, 175);
        assert_eq!(stats.total_tasks, 3);
        assert!(stats.extensions.contains(&HistoryExtension {
            extension: "mp4".into(),
            bytes: 100,
            tasks: 1,
        }));
        assert!(stats.extensions.contains(&HistoryExtension {
            extension: String::new(),
            bytes: 50,
            tasks: 1,
        }));
        assert_eq!(stats.days.last().map(|day| day.bytes), Some(150));
    }

    #[tokio::test]
    async fn listener_recovers_when_occupied_port_is_released_and_reapplied() {
        struct PingStub;
        impl Backend for PingStub {
            fn status(&self) -> BackendFuture<DeviceStatus> {
                Box::pin(async {
                    Ok(DeviceStatus {
                        download_speed: 0,
                        active_tasks: 0,
                    })
                })
            }
            fn handoff(&self, _: HandoffRequest) -> BackendFuture<HandoffResult> {
                Box::pin(async { Err("unused".into()) })
            }
            fn task(&self, _: String) -> BackendFuture<HandoffTask> {
                Box::pin(async { Err("unused".into()) })
            }
            fn task_action(&self, _: String, _: TaskAction) -> BackendFuture<()> {
                Box::pin(async { Ok(()) })
            }
        }

        // Occupy a free ephemeral port on both IPv4 & IPv6 to simulate startup conflict.
        let blocker_v4 = tokio::net::TcpListener::bind("0.0.0.0:0").await.unwrap();
        let port = blocker_v4.local_addr().unwrap().port();
        let blocker_v6 = tokio::net::TcpListener::bind(format!("[::]:{port}"))
            .await
            .ok();

        let state = LanApiServerState {
            port: AtomicU16::new(port),
            backend: Arc::new(PingStub),
            auth: Arc::new(AuthService::new("admin", "secret", HEARTBEAT_TTL)),
            web: Arc::new(WebTransferState::new(false)),
            active: Mutex::new(None),
        };

        // Initial bind attempt fails while occupied, leaving `active == None`.
        assert!(state.bind_port_internal(port).await.is_err());
        assert!(state.active.lock().await.is_none());
        assert_eq!(state.current_port(), port);

        // Release the port and reapply the SAME port without restarting.
        drop(blocker_v4);
        drop(blocker_v6);
        state
            .bind_port_internal(port)
            .await
            .expect("reapplying the same port recovers listener");
        assert!(state.active.lock().await.is_some());

        let resp = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(format!("http://127.0.0.1:{port}/api/v1/ping"))
            .send()
            .await
            .expect("ping succeeds on recovered listener");
        assert!(resp.status().is_success());

        let prev = state.active.lock().await.take();
        if let Some(prev) = prev {
            let _ = prev.shutdown.send(true);
            for handle in prev.handles {
                handle.abort();
            }
        }
    }
}
