//! Publishes aggregate download state for the Android floating orb.
//!
//! The orb is a native overlay service, so it cannot read Tauri state through
//! JavaScript. The pump writes a tiny JSON file into the app's private
//! `files/` directory; `FloatOrbService` polls it once a second. The file is
//! rewritten atomically and becomes stale within five seconds if the process
//! dies, which makes the orb hide itself.

use crate::aria2::types::Aria2Task;
use crate::services::config::RuntimeConfig;
#[cfg(target_os = "android")]
use crate::services::config::RuntimeConfigState;
use crate::services::stat::StatUpdate;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
#[cfg(target_os = "android")]
use tauri::{Emitter, Manager};

/// Completed-download totals, refreshed at most once a minute by the pump.
#[derive(Debug, Clone, Copy, Default)]
struct HistorySnapshot {
    today_bytes: u64,
    total_bytes: u64,
    tasks: u64,
}

static HISTORY: OnceLock<Mutex<Option<(Instant, HistorySnapshot)>>> = OnceLock::new();
const HISTORY_TTL: Duration = Duration::from_secs(60);
static LAN_PEERS: OnceLock<Mutex<Option<(Instant, Vec<OrbLanPeer>)>>> = OnceLock::new();
#[cfg(target_os = "android")]
const LAN_TTL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbLanPeer {
    id: String,
    name: String,
    download_speed: u64,
    active_tasks: u32,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbTask {
    gid: String,
    name: String,
    status: String,
    progress: u64,
    speed: u64,
    completed: u64,
    total: u64,
    remaining: u64,
    eta: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbStatus {
    version: u32,
    visible: bool,
    active: bool,
    paused: bool,
    waiting: bool,
    count: usize,
    active_count: usize,
    waiting_count: usize,
    progress: u64,
    speed: u64,
    upload_speed: u64,
    downloaded: u64,
    total: u64,
    remaining: u64,
    history_today_bytes: u64,
    history_total_bytes: u64,
    history_tasks: u64,
    speed_limit_enabled: bool,
    speed_schedule_enabled: bool,
    shutdown_when_complete: bool,
    download_limit: String,
    upload_limit: String,
    lan_peers: Vec<OrbLanPeer>,
    tasks: Vec<OrbTask>,
    updated_at: u64,
}

fn non_zero_limit(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed != "0"
}

fn normalize_limit_display(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn sanitize_speed_limit(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return Some("0".to_string());
    }
    let upper = trimmed.to_ascii_uppercase();
    let (digits, unit) = match upper.as_bytes().last().copied() {
        Some(b'K' | b'M' | b'G') => (&upper[..upper.len() - 1], Some(&upper[upper.len() - 1..])),
        _ => (upper.as_str(), None),
    };
    if digits.is_empty() || digits.len() > 5 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num = digits.parse::<u64>().ok()?;
    if num == 0 {
        return Some("0".to_string());
    }
    Some(match unit {
        Some(u) => format!("{num}{u}"),
        None => format!("{num}K"),
    })
}

/// Builds the serializable snapshot published to the native overlay.
fn build_status(
    stat: &StatUpdate,
    tasks: &[Aria2Task],
    config: &RuntimeConfig,
    history: HistorySnapshot,
    lan_peers: Vec<OrbLanPeer>,
    updated_at: u64,
) -> OrbStatus {
    let active = stat.num_active > 0;
    let paused = !tasks.is_empty() && tasks.iter().all(|task| task.status == "paused");
    let waiting = !active && stat.num_waiting > 0;
    let progress = crate::services::stat::task_progress(tasks).unwrap_or(0);

    let (total, downloaded) = tasks.iter().fold((0u64, 0u64), |(total, done), task| {
        (
            total.saturating_add(parse_u64(&task.total_length)),
            done.saturating_add(parse_u64(&task.completed_length)),
        )
    });

    // Compute counts across the full queue before truncating the preview list.
    let count = tasks.len();
    let active_count = tasks.iter().filter(|task| task.status == "active").count();
    let waiting_count = tasks
        .iter()
        .filter(|task| matches!(task.status.as_str(), "waiting" | "paused"))
        .count();
    let preview_tasks = tasks.iter().map(orb_task).take(8).collect::<Vec<_>>();

    OrbStatus {
        version: 5,
        // The service only runs while the user has the orb enabled. Keep it
        // visible even with an empty queue so the switch has immediate,
        // discoverable feedback; the Kotlin side renders an idle glyph.
        visible: true,
        active,
        paused,
        waiting,
        count,
        active_count,
        waiting_count,
        progress,
        speed: if active { stat.download_speed } else { 0 },
        upload_speed: if active { stat.upload_speed } else { 0 },
        downloaded,
        total,
        remaining: total.saturating_sub(downloaded),
        history_today_bytes: history.today_bytes,
        history_total_bytes: history.total_bytes,
        history_tasks: history.tasks,
        speed_limit_enabled: config.speed_limit_enabled,
        speed_schedule_enabled: config.speed_schedule_enabled,
        shutdown_when_complete: config.shutdown_when_complete,
        download_limit: normalize_limit_display(&config.max_overall_download_limit),
        upload_limit: normalize_limit_display(&config.max_overall_upload_limit),
        lan_peers,
        tasks: preview_tasks,
        updated_at,
    }
}

/// Writes the current aggregate status; a no-op outside Android.
pub fn publish(app: &AppHandle, stat: &StatUpdate, tasks: &[Aria2Task], config: &RuntimeConfig) {
    #[cfg(target_os = "android")]
    publish_android(app, stat, tasks, config);
    #[cfg(not(target_os = "android"))]
    let _ = (app, stat, tasks, config);
}

#[cfg(target_os = "android")]
fn publish_android(
    app: &AppHandle,
    stat: &StatUpdate,
    tasks: &[Aria2Task],
    config: &RuntimeConfig,
) {
    use std::time::{SystemTime, UNIX_EPOCH};

    let updated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let status = build_status(
        stat,
        tasks,
        config,
        history_snapshot(),
        lan_peers_snapshot(),
        updated_at,
    );

    let Ok(base) = app.path().app_local_data_dir() else {
        return;
    };
    // Tauri on Android resolves local data to `Context.getDataDir()`; the
    // Kotlin service reads the same private `files/` directory.
    let dir = base.join("files");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(json) = serde_json::to_vec(&status) else {
        return;
    };
    let path = dir.join("float-orb.json");
    let temporary = dir.join("float-orb.json.tmp");
    if std::fs::write(&temporary, json).is_err() {
        return;
    }
    let _ = std::fs::rename(&temporary, &path);
}

fn lan_peers_snapshot() -> Vec<OrbLanPeer> {
    LAN_PEERS
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|guard| {
            guard
                .as_ref()
                .map(|(_, peers)| peers.clone())
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

pub async fn refresh_lan_peers(app: &AppHandle) {
    #[cfg(target_os = "android")]
    refresh_lan_peers_android(app).await;
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

#[cfg(target_os = "android")]
async fn refresh_lan_peers_android(app: &AppHandle) {
    let slot = LAN_PEERS.get_or_init(|| Mutex::new(None));
    let fresh = slot
        .lock()
        .map(|guard| {
            guard
                .as_ref()
                .map(|(at, _)| at.elapsed() < LAN_TTL)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if fresh {
        return;
    }

    let Ok(base) = app.path().app_local_data_dir() else {
        return;
    };
    let peers_path = base.join("lan").join("peers.json");
    let peers = if peers_path.is_file() {
        match tokio::time::timeout(
            Duration::from_secs(3),
            crate::lan_client::device_statuses(&peers_path),
        )
        .await
        {
            Ok(Ok(list)) => list
                .into_iter()
                .filter(|peer| peer.online)
                .map(|peer| OrbLanPeer {
                    id: peer.id,
                    name: peer.name,
                    download_speed: peer.download_speed,
                    active_tasks: peer.active_tasks,
                })
                .collect(),
            _ => lan_peers_snapshot(),
        }
    } else {
        Vec::new()
    };

    if let Ok(mut guard) = slot.lock() {
        *guard = Some((Instant::now(), peers));
    }
}

fn history_snapshot() -> HistorySnapshot {
    HISTORY
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|guard| {
            guard
                .as_ref()
                .map(|(_, snapshot)| *snapshot)
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

/// Refreshes the completed-download totals used by the overlay history block.
///
/// The pump runs once a second; querying SQLite every tick would be wasteful,
/// so the aggregate is cached for [`HISTORY_TTL`].
pub async fn refresh_history(app: &AppHandle) {
    #[cfg(target_os = "android")]
    refresh_history_android(app).await;
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

#[cfg(target_os = "android")]
async fn refresh_history_android(app: &AppHandle) {
    use tauri::Manager;

    let slot = HISTORY.get_or_init(|| Mutex::new(None));
    let fresh = slot
        .lock()
        .map(|guard| {
            guard
                .as_ref()
                .map(|(at, _)| at.elapsed() < HISTORY_TTL)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if fresh {
        return;
    }

    let Some(state) = app.try_state::<crate::database::DatabaseState>() else {
        return;
    };
    let Ok(records) = state.0.get_records(Some("complete")).await else {
        return;
    };
    let stats = crate::services::lan_api::aggregate_history(records);
    let snapshot = HistorySnapshot {
        today_bytes: stats.days.last().map(|day| day.bytes).unwrap_or(0),
        total_bytes: stats.total_bytes,
        tasks: stats.total_tasks,
    };
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((Instant::now(), snapshot));
    }
}

fn parse_u64(value: &str) -> u64 {
    value.parse::<u64>().unwrap_or(0)
}

fn orb_task(task: &Aria2Task) -> OrbTask {
    let total = parse_u64(&task.total_length);
    let completed = parse_u64(&task.completed_length);
    let remaining = total.saturating_sub(completed);
    let speed = parse_u64(&task.download_speed);
    let progress = if total > 0 {
        completed.saturating_mul(100) / total
    } else {
        0
    };
    OrbTask {
        gid: task.gid.clone(),
        name: task_name(task),
        status: task.status.clone(),
        progress: progress.min(100),
        speed,
        completed,
        total,
        remaining,
        eta: if speed > 0 { remaining / speed } else { 0 },
    }
}

fn task_name(task: &Aria2Task) -> String {
    if let Some(name) = task
        .bittorrent
        .as_ref()
        .and_then(|info| info.info.as_ref())
        .map(|info| info.name.trim())
        .filter(|name| !name.is_empty())
    {
        return name.to_string();
    }
    for file in &task.files {
        if file.selected != "true" {
            continue;
        }
        if let Some(name) = Path::new(&file.path).file_name() {
            let name = name.to_string_lossy();
            if !name.is_empty() {
                return name.into_owned();
            }
        }
    }
    task.gid.clone()
}

/// Resolves which task GIDs should receive a pause/resume command.
///
/// For bulk pause, waiting tasks are ordered before active ones so aria2 does
/// not promote a queued download into an active slot while pausing.
fn resolve_command_gids<'a>(
    action: &str,
    requested: &'a [String],
    tasks: &'a [Aria2Task],
) -> Vec<&'a str> {
    if requested.is_empty() {
        return match action {
            "pause" => tasks
                .iter()
                .filter(|task| task.status == "waiting")
                .chain(tasks.iter().filter(|task| task.status == "active"))
                .map(|task| task.gid.as_str())
                .collect(),
            "resume" => tasks
                .iter()
                .filter(|task| task.status == "paused")
                .map(|task| task.gid.as_str())
                .collect(),
            _ => Vec::new(),
        };
    }

    requested
        .iter()
        .map(String::as_str)
        .filter(|gid| tasks.iter().any(|task| task.gid == *gid))
        .collect()
}

/// Applies pause/resume commands queued by the native overlay.
///
/// The overlay only gets a read-only JSON snapshot, so actions are written to
/// a second file and drained here. Only GIDs from the current queue are
/// accepted, which keeps a stale overlay from pausing an unrelated task.
pub async fn drain_commands(
    app: &AppHandle,
    aria2: &crate::services::tasks::TaskService,
    tasks: &[Aria2Task],
) {
    #[cfg(target_os = "android")]
    drain_android(app, aria2, tasks).await;
    #[cfg(not(target_os = "android"))]
    let _ = (app, aria2, tasks);
}

#[cfg(target_os = "android")]
async fn update_preferences_from_orb(
    app: &AppHandle,
    mutator: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) {
    use tauri_plugin_store::StoreExt;

    let Ok(store) = app.store("config.json") else {
        return;
    };
    let mut prefs = match store.get("preferences") {
        Some(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    mutator(&mut prefs);
    let next = serde_json::Value::Object(prefs);
    store.set("preferences", next.clone());
    let _ = store.save();
    if let Some(state) = app.try_state::<RuntimeConfigState>() {
        let _ = state.refresh_from_json(&next).await;
    }
    let _ = app.emit("float-orb:config-changed", ());
}

#[cfg(target_os = "android")]
async fn push_global_limits(aria2: &crate::services::tasks::TaskService, dl: &str, ul: &str) {
    let mut opts = serde_json::Map::new();
    opts.insert(
        "max-overall-download-limit".to_string(),
        serde_json::Value::String(normalize_limit_display(dl)),
    );
    opts.insert(
        "max-overall-upload-limit".to_string(),
        serde_json::Value::String(normalize_limit_display(ul)),
    );
    if let Err(error) = aria2.change_global_option(opts).await {
        log::warn!("float orb: speed limit update failed: {error}");
    }
}

#[cfg(target_os = "android")]
async fn drain_android(
    app: &AppHandle,
    aria2: &crate::services::tasks::TaskService,
    tasks: &[Aria2Task],
) {
    use crate::engine::supervisor::{EngineOperationCause, EngineSupervisor};

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Command {
        action: String,
        #[serde(default)]
        gids: Vec<String>,
        #[serde(default)]
        download_limit: Option<String>,
        #[serde(default)]
        upload_limit: Option<String>,
    }

    let Ok(base) = app.path().app_local_data_dir() else {
        return;
    };
    let dir = base.join("files");
    let path = dir.join("float-orb-command.json");
    let draining = dir.join("float-orb-command.json.draining");
    if std::fs::rename(&path, &draining).is_err() {
        return;
    }
    let Ok(raw) = std::fs::read(&draining) else {
        let _ = std::fs::remove_file(&draining);
        return;
    };
    let _ = std::fs::remove_file(&draining);
    let Ok(command) = serde_json::from_slice::<Command>(&raw) else {
        return;
    };
    match command.action.as_str() {
        "pause" | "resume" => {
            let gids = resolve_command_gids(command.action.as_str(), &command.gids, tasks);
            for gid in gids {
                let result = match command.action.as_str() {
                    "pause" => aria2.pause(gid).await,
                    "resume" => aria2.unpause(gid).await,
                    _ => return,
                };
                if let Err(error) = result {
                    log::warn!("float orb: {gid} {} failed: {error}", command.action);
                }
            }
        }
        "toggle_limit" => {
            let current = match app.try_state::<RuntimeConfigState>() {
                Some(state) => state.snapshot().await,
                None => RuntimeConfig::default(),
            };
            if current.speed_limit_enabled {
                push_global_limits(aria2, "0", "0").await;
                update_preferences_from_orb(app, |prefs| {
                    prefs.insert(
                        "speedLimitEnabled".to_string(),
                        serde_json::Value::Bool(false),
                    );
                })
                .await;
            } else {
                let dl = if non_zero_limit(&current.max_overall_download_limit)
                    || non_zero_limit(&current.max_overall_upload_limit)
                {
                    normalize_limit_display(&current.max_overall_download_limit)
                } else {
                    "2M".to_string()
                };
                let ul = normalize_limit_display(&current.max_overall_upload_limit);
                push_global_limits(aria2, &dl, &ul).await;
                update_preferences_from_orb(app, |prefs| {
                    prefs.insert(
                        "maxOverallDownloadLimit".to_string(),
                        serde_json::Value::String(dl),
                    );
                    prefs.insert(
                        "maxOverallUploadLimit".to_string(),
                        serde_json::Value::String(ul),
                    );
                    prefs.insert(
                        "speedLimitEnabled".to_string(),
                        serde_json::Value::Bool(true),
                    );
                })
                .await;
            }
        }
        "set_limit" => {
            let current = match app.try_state::<RuntimeConfigState>() {
                Some(state) => state.snapshot().await,
                None => RuntimeConfig::default(),
            };
            let dl = command
                .download_limit
                .as_deref()
                .and_then(sanitize_speed_limit)
                .unwrap_or_else(|| normalize_limit_display(&current.max_overall_download_limit));
            let ul = command
                .upload_limit
                .as_deref()
                .and_then(sanitize_speed_limit)
                .unwrap_or_else(|| normalize_limit_display(&current.max_overall_upload_limit));
            let enabled = non_zero_limit(&dl) || non_zero_limit(&ul);
            if enabled {
                push_global_limits(aria2, &dl, &ul).await;
            } else {
                push_global_limits(aria2, "0", "0").await;
            }
            update_preferences_from_orb(app, |prefs| {
                prefs.insert(
                    "maxOverallDownloadLimit".to_string(),
                    serde_json::Value::String(dl),
                );
                prefs.insert(
                    "maxOverallUploadLimit".to_string(),
                    serde_json::Value::String(ul),
                );
                prefs.insert(
                    "speedLimitEnabled".to_string(),
                    serde_json::Value::Bool(enabled),
                );
            })
            .await;
        }
        "toggle_schedule" => {
            let current = match app.try_state::<RuntimeConfigState>() {
                Some(state) => state.snapshot().await,
                None => RuntimeConfig::default(),
            };
            let next_enabled = !current.speed_schedule_enabled;
            update_preferences_from_orb(app, |prefs| {
                prefs.insert(
                    "speedScheduleEnabled".to_string(),
                    serde_json::Value::Bool(next_enabled),
                );
            })
            .await;
        }
        "toggle_shutdown" => {
            let current = match app.try_state::<RuntimeConfigState>() {
                Some(state) => state.snapshot().await,
                None => RuntimeConfig::default(),
            };
            let next_enabled = !current.shutdown_when_complete;
            update_preferences_from_orb(app, |prefs| {
                prefs.insert(
                    "shutdownWhenComplete".to_string(),
                    serde_json::Value::Bool(next_enabled),
                );
            })
            .await;
        }
        "restart_engine" => {
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(supervisor) = app_handle.try_state::<EngineSupervisor>() {
                    if let Err(error) = supervisor
                        .restart(&app_handle, EngineOperationCause::ManualRestart)
                        .await
                    {
                        log::warn!("float orb: engine restart failed: {error}");
                    }
                }
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(gid: &str, status: &str, total: u64, completed: u64) -> Aria2Task {
        Aria2Task {
            gid: gid.to_string(),
            status: status.to_string(),
            total_length: total.to_string(),
            completed_length: completed.to_string(),
            download_speed: "100".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn build_status_preserves_full_counts_when_queue_exceeds_preview_limit() {
        let mut tasks = Vec::new();
        for idx in 0..4 {
            tasks.push(sample_task(&format!("a{idx}"), "active", 1000, 500));
        }
        for idx in 0..5 {
            tasks.push(sample_task(&format!("w{idx}"), "waiting", 1000, 0));
        }
        for idx in 0..3 {
            tasks.push(sample_task(&format!("p{idx}"), "paused", 1000, 200));
        }
        let stat = StatUpdate {
            download_speed: 4096,
            upload_speed: 512,
            num_active: 4,
            num_waiting: 8,
            ..Default::default()
        };

        let status = build_status(
            &stat,
            &tasks,
            &RuntimeConfig::default(),
            HistorySnapshot::default(),
            Vec::new(),
            12345,
        );
        assert_eq!(status.count, 12);
        assert_eq!(status.active_count, 4);
        assert_eq!(status.waiting_count, 8);
        assert_eq!(status.tasks.len(), 8);
        assert!(!status.speed_limit_enabled);
        assert_eq!(status.download_limit, "0");
    }

    #[test]
    fn sanitize_speed_limit_accepts_valid_values_and_rejects_garbage() {
        assert!(non_zero_limit("2M"));
        assert!(!non_zero_limit("0"));
        assert_eq!(sanitize_speed_limit("0"), Some("0".to_string()));
        assert_eq!(sanitize_speed_limit("2m"), Some("2M".to_string()));
        assert_eq!(sanitize_speed_limit(" 512k "), Some("512K".to_string()));
        assert_eq!(sanitize_speed_limit("1024"), Some("1024K".to_string()));
        assert_eq!(sanitize_speed_limit("abc"), None);
        assert_eq!(sanitize_speed_limit("10M;rm"), None);
    }

    #[test]
    fn resolve_command_gids_pauses_waiting_before_active_on_pause_all() {
        let tasks = vec![
            sample_task("a1", "active", 100, 50),
            sample_task("w1", "waiting", 100, 0),
            sample_task("p1", "paused", 100, 20),
            sample_task("a2", "active", 100, 10),
        ];

        let gids = resolve_command_gids("pause", &[], &tasks);
        assert_eq!(gids, vec!["w1", "a1", "a2"]);
    }

    #[test]
    fn resolve_command_gids_resumes_paused_and_filters_unknown_gids() {
        let tasks = vec![
            sample_task("a1", "active", 100, 50),
            sample_task("p1", "paused", 100, 20),
        ];

        assert_eq!(resolve_command_gids("resume", &[], &tasks), vec!["p1"]);
        let requested = vec!["p1".to_string(), "stale-gid".to_string()];
        assert_eq!(
            resolve_command_gids("resume", &requested, &tasks),
            vec!["p1"]
        );
        assert!(resolve_command_gids("remove", &[], &tasks).is_empty());
    }
}
