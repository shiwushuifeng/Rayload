//! Tauri commands for the LAN devices page.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{stream, StreamExt};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_store::StoreExt;

use crate::api_auth::{AuthService, PairingRequestView};
use crate::api_server::TaskChecksum;
use crate::error::AppError;
use crate::lan_client::{
    self, LanDiagnosticCode, LanProbe, PairResult, PeerHistoryStats, PeerStatus, PeerView,
    RemoteTaskView,
};
use crate::lan_discovery::DiscoveredPeer;
use crate::services::lan_api::{LanApiServerState, LanAuthState};

const PAIR_APPROVAL_WINDOW_SECS: u64 = crate::api_auth::PAIR_TTL.as_secs();
const FINISHED_JOB_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PairJobPhase {
    Pending,
    Paired,
    Rejected,
    TimedOut,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairJobStatus {
    pub job_id: String,
    pub state: PairJobPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<LanDiagnosticCode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<PairResult>,
    pub remaining_secs: u64,
}

struct PairJobEntry {
    ticket: String,
    started_at: Instant,
    finished_at: Option<Instant>,
    status: PairJobStatus,
    cancelled: Arc<AtomicBool>,
    join_handle: Option<tauri::async_runtime::JoinHandle<()>>,
}

#[derive(Default)]
pub struct LanPairJobState {
    jobs: Arc<Mutex<HashMap<String, PairJobEntry>>>,
}

impl LanPairJobState {
    pub fn new() -> Self {
        Self::default()
    }
}

fn store_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| AppError::Io(error.to_string()))?
        .join("lan")
        .join("peers.json"))
}

#[tauri::command]
pub async fn lan_probe(
    address: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<LanProbe, AppError> {
    Ok(lan_client::probe(&address, username.as_deref(), password.as_deref()).await)
}

pub fn start_pair_job(
    jobs: &LanPairJobState,
    auth: Arc<AuthService>,
    store_path: PathBuf,
    address: String,
    username: String,
    password: String,
    expected_fingerprint: Option<String>,
) -> String {
    let job_id = uuid::Uuid::new_v4().to_string();
    let ticket = auth.create_ticket();
    let cancelled = Arc::new(AtomicBool::new(false));
    let jobs_map = Arc::clone(&jobs.jobs);

    {
        let mut guard = jobs_map
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|_, entry| {
            entry
                .finished_at
                .is_none_or(|finished| finished.elapsed() <= FINISHED_JOB_TTL)
        });
        guard.insert(
            job_id.clone(),
            PairJobEntry {
                ticket: ticket.clone(),
                started_at: Instant::now(),
                finished_at: None,
                status: PairJobStatus {
                    job_id: job_id.clone(),
                    state: PairJobPhase::Pending,
                    diagnostic: None,
                    detail: None,
                    result: None,
                    remaining_secs: PAIR_APPROVAL_WINDOW_SECS,
                },
                cancelled: Arc::clone(&cancelled),
                join_handle: None,
            },
        );
    }

    let task_job_id = job_id.clone();
    let task_jobs = Arc::clone(&jobs.jobs);
    let task_ticket = ticket;
    let task_cancelled = cancelled;
    let join_handle = tauri::async_runtime::spawn(async move {
        let outcome = lan_client::pair_request(
            &address,
            &username,
            &password,
            &auth.device_name(),
            &task_ticket,
            &auth.server_public_key(),
            expected_fingerprint.as_deref(),
        )
        .await;

        let mut guard = task_jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let is_cancelled = task_cancelled.load(Ordering::SeqCst)
            || guard
                .get(&task_job_id)
                .is_some_and(|entry| entry.status.state == PairJobPhase::Cancelled);
        if is_cancelled {
            auth.discard_ticket(&task_ticket);
            if let Some(entry) = guard.get_mut(&task_job_id) {
                entry.status.state = PairJobPhase::Cancelled;
                entry.status.diagnostic = Some(LanDiagnosticCode::Cancelled);
                entry.status.remaining_secs = 0;
                entry.finished_at.get_or_insert_with(Instant::now);
                entry.join_handle = None;
            }
            return;
        }

        let Some(entry) = guard.get_mut(&task_job_id) else {
            auth.discard_ticket(&task_ticket);
            return;
        };

        match outcome {
            Ok(prepared) => match lan_client::commit_peer(&store_path, prepared) {
                Ok(result) => {
                    entry.status.state = PairJobPhase::Paired;
                    entry.status.diagnostic = Some(LanDiagnosticCode::Ok);
                    entry.status.detail = None;
                    entry.status.result = Some(result);
                }
                Err(error) => {
                    auth.discard_ticket(&task_ticket);
                    entry.status.state = PairJobPhase::Failed;
                    entry.status.diagnostic = Some(LanDiagnosticCode::ServiceUnreachable);
                    entry.status.detail = Some(error);
                }
            },
            Err(failure) => {
                auth.discard_ticket(&task_ticket);
                entry.status.state = match failure.diagnostic {
                    LanDiagnosticCode::Rejected => PairJobPhase::Rejected,
                    LanDiagnosticCode::TimedOut => PairJobPhase::TimedOut,
                    _ => PairJobPhase::Failed,
                };
                entry.status.diagnostic = Some(failure.diagnostic);
                entry.status.detail = Some(failure.message);
            }
        }
        entry.status.remaining_secs = 0;
        entry.finished_at = Some(Instant::now());
        entry.join_handle = None;
    });

    let mut guard = jobs_map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(entry) = guard.get_mut(&job_id) {
        if entry.status.state == PairJobPhase::Pending {
            entry.join_handle = Some(join_handle);
        } else {
            join_handle.abort();
        }
    }

    job_id
}

pub fn get_pair_job_status(jobs: &LanPairJobState, job_id: &str) -> Result<PairJobStatus, String> {
    let mut guard = jobs
        .jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = guard
        .get_mut(job_id)
        .ok_or_else(|| "pairing job not found".to_string())?;
    if entry.status.state == PairJobPhase::Pending {
        entry.status.remaining_secs =
            PAIR_APPROVAL_WINDOW_SECS.saturating_sub(entry.started_at.elapsed().as_secs());
    } else {
        entry.status.remaining_secs = 0;
    }
    Ok(entry.status.clone())
}

pub fn cancel_pair_job(
    jobs: &LanPairJobState,
    auth: &AuthService,
    job_id: &str,
) -> Result<(), String> {
    let (ticket, join_handle) = {
        let mut guard = jobs
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(entry) = guard.get_mut(job_id) else {
            return Ok(());
        };
        entry.cancelled.store(true, Ordering::SeqCst);
        let join_handle = entry.join_handle.take();
        let ticket = if entry.status.state == PairJobPhase::Pending {
            entry.status.state = PairJobPhase::Cancelled;
            entry.status.diagnostic = Some(LanDiagnosticCode::Cancelled);
            entry.status.remaining_secs = 0;
            entry.finished_at = Some(Instant::now());
            Some(entry.ticket.clone())
        } else {
            None
        };
        (ticket, join_handle)
    };
    if let Some(handle) = join_handle {
        handle.abort();
    }
    if let Some(ticket) = ticket {
        auth.discard_ticket(&ticket);
    }
    Ok(())
}

#[tauri::command]
pub async fn lan_pair_start(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    jobs: State<'_, LanPairJobState>,
    address: String,
    username: String,
    password: String,
    expected_fingerprint: Option<String>,
) -> Result<String, AppError> {
    let path = store_path(&app)?;
    Ok(start_pair_job(
        &jobs,
        Arc::clone(&state.0),
        path,
        address,
        username,
        password,
        expected_fingerprint,
    ))
}

#[tauri::command]
pub fn lan_pair_status(
    jobs: State<'_, LanPairJobState>,
    job_id: String,
) -> Result<PairJobStatus, AppError> {
    get_pair_job_status(&jobs, &job_id).map_err(AppError::Lan)
}

#[tauri::command]
pub fn lan_pair_cancel(
    state: State<'_, LanAuthState>,
    jobs: State<'_, LanPairJobState>,
    job_id: String,
) -> Result<(), AppError> {
    cancel_pair_job(&jobs, &state.0, &job_id).map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_pair(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    address: String,
    username: String,
    password: String,
) -> Result<PairResult, AppError> {
    let ticket = state.0.create_ticket();
    let result = lan_client::pair(
        &store_path(&app)?,
        &address,
        &username,
        &password,
        &state.0.device_name(),
        &ticket,
        &state.0.server_public_key(),
    )
    .await;
    if result.is_err() {
        // A rejected request must not leave a ticket the peer can redeem later.
        state.0.discard_ticket(&ticket);
    }
    result.map_err(AppError::Lan)
}

/// Pairs a discovered peer with this device's own admin credentials.
#[tauri::command]
pub async fn lan_pair_discovered(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    address: String,
) -> Result<PairResult, AppError> {
    let (username, password) = state
        .0
        .credentials()
        .ok_or_else(|| AppError::Lan("LAN credentials are not configured".into()))?;
    let ticket = state.0.create_ticket();
    let result = lan_client::pair(
        &store_path(&app)?,
        &address,
        &username,
        &password,
        &state.0.device_name(),
        &ticket,
        &state.0.server_public_key(),
    )
    .await;
    if result.is_err() {
        state.0.discard_ticket(&ticket);
    }
    result.map_err(AppError::Lan)
}

/// Incoming pairing requests waiting for this device's approval.
#[tauri::command]
pub fn lan_pair_requests(state: State<'_, LanAuthState>) -> Vec<PairingRequestView> {
    state.0.pending_requests()
}

#[tauri::command]
pub fn lan_pair_approve(state: State<'_, LanAuthState>, id: String) -> Result<(), AppError> {
    state
        .0
        .resolve_pair(&id, true)
        .map_err(|error| AppError::Lan(error.as_str().into()))
}

#[tauri::command]
pub fn lan_pair_reject(state: State<'_, LanAuthState>, id: String) -> Result<(), AppError> {
    state
        .0
        .resolve_pair(&id, false)
        .map_err(|error| AppError::Lan(error.as_str().into()))
}

#[tauri::command]
pub fn lan_confirm_device(app: AppHandle, id: String) -> Result<(), AppError> {
    lan_client::confirm(&store_path(&app)?, &id).map_err(AppError::Lan)
}

#[tauri::command]
pub fn lan_forget_device(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    id: String,
) -> Result<(), AppError> {
    lan_client::forget(&store_path(&app)?, &id, &state.0).map_err(AppError::Lan)
}

#[tauri::command]
pub fn lan_rename_device(app: AppHandle, id: String, name: String) -> Result<(), AppError> {
    lan_client::rename(&store_path(&app)?, &id, &name).map_err(AppError::Lan)
}

#[tauri::command]
pub fn lan_set_device_note(app: AppHandle, id: String, note: String) -> Result<(), AppError> {
    lan_client::set_note(&store_path(&app)?, &id, &note).map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_devices(app: AppHandle) -> Result<Vec<PeerView>, AppError> {
    lan_client::devices(&store_path(&app)?)
        .await
        .map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_device_statuses(app: AppHandle) -> Result<Vec<PeerStatus>, AppError> {
    lan_client::device_statuses(&store_path(&app)?)
        .await
        .map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_device_history_stats(app: AppHandle) -> Result<Vec<PeerHistoryStats>, AppError> {
    lan_client::device_history_stats(&store_path(&app)?)
        .await
        .map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_handoff(
    app: AppHandle,
    device_id: String,
    url: String,
    filename: Option<String>,
) -> Result<RemoteTaskView, AppError> {
    lan_client::handoff(&store_path(&app)?, &device_id, &url, filename)
        .await
        .map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_remote_tasks(app: AppHandle) -> Result<Vec<RemoteTaskView>, AppError> {
    lan_client::remote_tasks(&store_path(&app)?)
        .await
        .map_err(AppError::Lan)
}

#[tauri::command]
pub async fn lan_remote_action(
    app: AppHandle,
    device_id: String,
    gid: String,
    action: String,
) -> Result<(), AppError> {
    lan_client::remote_action(&store_path(&app)?, &device_id, &gid, &action)
        .await
        .map_err(AppError::Lan)
}

/// Starts a local task that pulls one completed file from a paired device.
#[tauri::command]
pub async fn lan_remote_fetch(
    app: AppHandle,
    device_id: String,
    gid: String,
) -> Result<String, AppError> {
    let request = lan_client::remote_file_request(&store_path(&app)?, &device_id, &gid)
        .map_err(AppError::Lan)?;
    let mut options = serde_json::Map::new();
    options.insert("header".into(), serde_json::json!(request.headers));
    options.insert("media".into(), serde_json::json!("file"));
    options.insert("all-proxy".into(), serde_json::json!(""));
    if !request.filename.is_empty() {
        options.insert("out".into(), serde_json::json!(request.filename));
    }
    crate::services::downloads::submit(
        &app,
        crate::services::downloads::TaskInput::Uris(vec![request.url]),
        serde_json::Value::Object(options),
        None,
    )
    .await
}

/// Calculates checksums on the paired device without transferring the file.
#[tauri::command]
pub async fn lan_remote_checksum(
    app: AppHandle,
    device_id: String,
    gid: String,
) -> Result<TaskChecksum, AppError> {
    lan_client::remote_checksum(&store_path(&app)?, &device_id, &gid)
        .await
        .map_err(AppError::Lan)
}

pub fn current_lan_port(app: &AppHandle) -> u16 {
    app.try_state::<Arc<LanApiServerState>>()
        .map(|server| server.current_port())
        .unwrap_or_else(|| crate::services::lan_api::read_lan_port(app))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanCredentials {
    pub username: String,
    pub configured: bool,
    pub name: String,
    pub port: u16,
}

#[tauri::command]
pub fn lan_credentials(app: AppHandle, state: State<'_, LanAuthState>) -> LanCredentials {
    let username = state.0.username();
    LanCredentials {
        configured: !username.is_empty() && state.0.is_configured(),
        username,
        name: state.0.device_name(),
        port: current_lan_port(&app),
    }
}

#[tauri::command]
pub async fn lan_set_port(app: AppHandle, port: u16) -> Result<u16, AppError> {
    let server = app
        .try_state::<Arc<LanApiServerState>>()
        .ok_or_else(|| AppError::Lan("LAN server is not running".into()))?;
    server.rebind(&app, port).await.map_err(AppError::Lan)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPairingInfo {
    pub addresses: Vec<String>,
    pub username: String,
    pub password: String,
    pub name: String,
    pub arch: String,
    pub fingerprint: String,
}

/// Connection details for the pairing QR. Only callers inside the app can ask.
#[tauri::command]
pub fn lan_pairing_info(
    app: AppHandle,
    state: State<'_, LanAuthState>,
) -> Result<LanPairingInfo, AppError> {
    let (username, password) = state
        .0
        .credentials()
        .ok_or_else(|| AppError::Lan("LAN credentials are not configured".into()))?;
    let port = current_lan_port(&app);
    let addresses = crate::lan_discovery::local_addresses()
        .into_iter()
        .map(|address| match address {
            std::net::IpAddr::V4(address) => format!("http://{address}:{port}"),
            std::net::IpAddr::V6(address) => format!("http://[{address}]:{port}"),
        })
        .collect::<Vec<_>>();
    if addresses.is_empty() {
        return Err(AppError::Lan("No LAN address detected".into()));
    }
    Ok(LanPairingInfo {
        addresses,
        username,
        password,
        name: state.0.device_name(),
        arch: std::env::consts::ARCH.to_string(),
        fingerprint: state.0.fingerprint(),
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanScanResult {
    pub address: String,
    pub name: String,
    pub arch: String,
    pub fingerprint: String,
}

/// Probes every host on each local IPv4 /24 for the public LAN ping endpoint.
/// Only runs when the user taps Scan network, never from status polling.
#[tauri::command]
pub async fn lan_scan(
    app: AppHandle,
    state: State<'_, LanAuthState>,
) -> Result<Vec<LanScanResult>, AppError> {
    let mut ports = vec![current_lan_port(&app)];
    if !ports.contains(&crate::lan_client::API_PORT) {
        ports.push(crate::lan_client::API_PORT);
    }
    scan_hosts(state.0.fingerprint(), ports).await
}

async fn scan_hosts(
    own_fingerprint: String,
    ports: Vec<u16>,
) -> Result<Vec<LanScanResult>, AppError> {
    // shortcut: IPv6 has no cheap /64 host scan; discovered or manual peers cover it.
    let prefixes = crate::lan_discovery::local_addresses()
        .into_iter()
        .filter_map(|address| match address {
            std::net::IpAddr::V4(address) => Some(address.octets()),
            std::net::IpAddr::V6(_) => None,
        })
        .map(|[a, b, c, _]| (a, b, c))
        .collect::<std::collections::HashSet<_>>();
    if prefixes.is_empty() {
        return Err(AppError::Lan("No LAN address detected".into()));
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(450))
        .no_proxy()
        .build()
        .map_err(|error| AppError::Lan(error.to_string()))?;
    let hosts = prefixes
        .into_iter()
        .flat_map(|(a, b, c)| {
            let ports = ports.clone();
            (1u8..=254).flat_map(move |host| {
                ports
                    .clone()
                    .into_iter()
                    .map(move |port| (a, b, c, host, port))
            })
        })
        .collect::<Vec<_>>();
    let results = stream::iter(hosts)
        .map(|(a, b, c, d, port)| {
            let client = client.clone();
            async move {
                let address = format!("http://{a}.{b}.{c}.{d}:{port}");
                let response = client
                    .get(format!("{address}/api/v1/ping"))
                    .send()
                    .await
                    .ok()?;
                if !response.status().is_success() {
                    return None;
                }
                let value: serde_json::Value = response.json().await.ok()?;
                Some(LanScanResult {
                    address,
                    name: value["name"].as_str().unwrap_or("Rayload").to_string(),
                    arch: value["arch"].as_str().unwrap_or_default().to_string(),
                    fingerprint: value["fingerprint"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                })
            }
        })
        .buffer_unordered(64)
        .filter_map(|result| async move { result })
        .collect::<Vec<_>>()
        .await;
    let mut seen = std::collections::HashSet::new();
    Ok(results
        .into_iter()
        .filter(|result| result.fingerprint.is_empty() || result.fingerprint != own_fingerprint)
        .filter(|result| {
            seen.insert(if result.fingerprint.is_empty() {
                result.address.clone()
            } else {
                result.fingerprint.clone()
            })
        })
        .collect())
}

/// Multicast peers that accept this device's admin credentials.
#[tauri::command]
pub async fn lan_discovered(
    state: State<'_, LanAuthState>,
) -> Result<Vec<DiscoveredPeer>, AppError> {
    let Some((username, password)) = state.0.credentials() else {
        return Ok(Vec::new());
    };
    let peers = crate::lan_discovery::current();
    let results = stream::iter(peers)
        .map(|peer| {
            let username = username.clone();
            let password = password.clone();
            async move {
                let mut candidates = peer.addresses.clone();
                if !candidates.contains(&peer.address) {
                    candidates.insert(0, peer.address.clone());
                }
                for address in candidates {
                    if lan_client::accepts_credentials(&address, &username, &password).await {
                        return Some(DiscoveredPeer { address, ..peer });
                    }
                }
                None
            }
        })
        .buffer_unordered(8)
        .filter_map(|result| async move { result })
        .collect::<Vec<_>>()
        .await;
    Ok(results)
}

/// Stores the host's admin credentials and applies them without a restart.
#[tauri::command]
pub fn lan_set_credentials(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    username: String,
    password: String,
) -> Result<(), AppError> {
    state.0.set_credentials(&username, &password);
    save_prefs(
        &app,
        [("lanApiUsername", username), ("lanApiPassword", password)],
    )
}

/// Renames this device for LAN discovery, pairing and the device list.
#[tauri::command]
pub fn lan_set_device_name(
    app: AppHandle,
    state: State<'_, LanAuthState>,
    name: String,
) -> Result<(), AppError> {
    let name: String = name.trim().chars().take(64).collect();
    state.0.set_device_name(&name);
    crate::lan_discovery::set_device_name(&name);
    save_prefs(&app, [("lanDeviceName", name)])
}

fn save_prefs<const N: usize>(
    app: &AppHandle,
    values: [(&str, String); N],
) -> Result<(), AppError> {
    let store = app
        .store("config.json")
        .map_err(|error| AppError::Store(error.to_string()))?;
    let mut preferences = store
        .get("preferences")
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(object) = preferences.as_object_mut() {
        for (key, value) in values {
            object.insert(key.into(), value.into());
        }
    }
    store.set("preferences", preferences);
    store
        .save()
        .map_err(|error| AppError::Store(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_auth::{AuthError, HEARTBEAT_TTL};
    use crate::api_server::{
        Backend, BackendFuture, DeviceStatus, HandoffRequest, HandoffResult, HandoffTask,
        TaskAction,
    };

    struct SlowRejectHost {
        approve: bool,
        delay: Duration,
        auth: Arc<AuthService>,
    }

    impl Backend for SlowRejectHost {
        fn status(&self) -> BackendFuture<DeviceStatus> {
            Box::pin(async {
                Ok(DeviceStatus {
                    download_speed: 0,
                    active_tasks: 0,
                })
            })
        }

        fn handoff(&self, _request: HandoffRequest) -> BackendFuture<HandoffResult> {
            Box::pin(async { Ok(HandoffResult { gid: "g1".into() }) })
        }

        fn task(&self, gid: String) -> BackendFuture<HandoffTask> {
            Box::pin(async move {
                Ok(HandoffTask {
                    gid,
                    ..Default::default()
                })
            })
        }

        fn task_action(&self, _gid: String, _action: TaskAction) -> BackendFuture<()> {
            Box::pin(async { Ok(()) })
        }

        fn requires_pair_approval(&self) -> bool {
            true
        }

        fn notify_pair_request(&self, request: &PairingRequestView) {
            let auth = Arc::clone(&self.auth);
            let id = request.id.clone();
            let approve = self.approve;
            let delay = self.delay;
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                let _ = auth.resolve_pair(&id, approve);
            });
        }
    }

    async fn spawn_test_peer(approve: bool, delay: Duration) -> (String, Arc<AuthService>) {
        let auth = Arc::new(AuthService::new("admin", "secret", HEARTBEAT_TTL));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let backend: Arc<dyn Backend> = Arc::new(SlowRejectHost {
            approve,
            delay,
            auth: Arc::clone(&auth),
        });
        tokio::spawn(async move {
            let _ = crate::api_server::serve(listener, backend, auth).await;
        });
        (
            format!("http://{addr}"),
            Arc::new(AuthService::new("admin", "secret", HEARTBEAT_TTL)),
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelling_pair_job_discards_ticket_and_skips_persisting_peer() {
        let (address, local_auth) = spawn_test_peer(true, Duration::from_millis(500)).await;
        let jobs = LanPairJobState::new();
        let dir = std::env::temp_dir().join(format!("rayload-job-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store_path = dir.join("peers.json");
        let _ = std::fs::remove_file(&store_path);

        let job_id = start_pair_job(
            &jobs,
            Arc::clone(&local_auth),
            store_path.clone(),
            address,
            "admin".into(),
            "secret".into(),
            None,
        );
        let ticket = {
            let guard = jobs.jobs.lock().unwrap();
            guard.get(&job_id).unwrap().ticket.clone()
        };

        cancel_pair_job(&jobs, &local_auth, &job_id).unwrap();
        let status = get_pair_job_status(&jobs, &job_id).unwrap();
        assert_eq!(status.state, PairJobPhase::Cancelled);
        assert_eq!(status.diagnostic, Some(LanDiagnosticCode::Cancelled));

        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(
            !store_path.exists(),
            "cancelled job must never write peers.json"
        );
        assert_eq!(
            local_auth.redeem_ticket(&ticket, "d1", "Peer", &[1u8; 32]),
            Err(AuthError::BadTicket)
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rejected_pair_job_discards_ticket_and_reports_rejected() {
        let (address, local_auth) = spawn_test_peer(false, Duration::from_millis(20)).await;
        let jobs = LanPairJobState::new();
        let dir = std::env::temp_dir().join(format!("rayload-job-reject-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store_path = dir.join("peers.json");
        let _ = std::fs::remove_file(&store_path);

        let job_id = start_pair_job(
            &jobs,
            Arc::clone(&local_auth),
            store_path.clone(),
            address,
            "admin".into(),
            "secret".into(),
            None,
        );
        let ticket = {
            let guard = jobs.jobs.lock().unwrap();
            guard.get(&job_id).unwrap().ticket.clone()
        };

        for _ in 0..40 {
            let status = get_pair_job_status(&jobs, &job_id).unwrap();
            if status.state != PairJobPhase::Pending {
                assert_eq!(status.state, PairJobPhase::Rejected);
                assert_eq!(status.diagnostic, Some(LanDiagnosticCode::Rejected));
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(
            local_auth.redeem_ticket(&ticket, "d1", "Peer", &[1u8; 32]),
            Err(AuthError::BadTicket)
        );
        assert!(!store_path.exists());
    }

    #[test]
    fn start_pair_job_succeeds_outside_tokio_runtime() {
        // Keep the connection open without answering the ping so cancellation
        // cannot race a connection-refused error on the runtime worker.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let local_auth = Arc::new(AuthService::new("admin", "secret", HEARTBEAT_TTL));
        let jobs = LanPairJobState::new();
        let store_path = std::env::temp_dir().join("rayload-job-sync-test-peers.json");

        let job_id = start_pair_job(
            &jobs,
            Arc::clone(&local_auth),
            store_path,
            format!("http://{}", listener.local_addr().unwrap()),
            "admin".into(),
            "secret".into(),
            None,
        );
        cancel_pair_job(&jobs, &local_auth, &job_id).unwrap();
        let status = get_pair_job_status(&jobs, &job_id).unwrap();
        assert_eq!(status.state, PairJobPhase::Cancelled);
    }
}
