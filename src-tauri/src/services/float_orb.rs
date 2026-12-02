//! Publishes aggregate download state for the Android floating orb.
//!
//! The orb is a native overlay service, so it cannot read Tauri state through
//! JavaScript. The pump writes a tiny JSON file into the app's private
//! `files/` directory; `FloatOrbService` polls it once a second. The file is
//! rewritten atomically and becomes stale within five seconds if the process
//! dies, which makes the orb hide itself.

use crate::aria2::types::Aria2Task;
use crate::services::stat::StatUpdate;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// Completed-download totals, refreshed at most once a minute by the pump.
#[derive(Debug, Clone, Copy, Default)]
struct HistorySnapshot {
    today_bytes: u64,
    total_bytes: u64,
    tasks: u64,
}

static HISTORY: OnceLock<Mutex<Option<(Instant, HistorySnapshot)>>> = OnceLock::new();
const HISTORY_TTL: Duration = Duration::from_secs(60);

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
    progress: u64,
    speed: u64,
    upload_speed: u64,
    downloaded: u64,
    total: u64,
    remaining: u64,
    history_today_bytes: u64,
    history_total_bytes: u64,
    history_tasks: u64,
    tasks: Vec<OrbTask>,
    updated_at: u64,
}

/// Writes the current aggregate status; a no-op outside Android.
pub fn publish(app: &AppHandle, stat: &StatUpdate, tasks: &[Aria2Task]) {
    #[cfg(target_os = "android")]
    publish_android(app, stat, tasks);
    #[cfg(not(target_os = "android"))]
    let _ = (app, stat, tasks);
}

#[cfg(target_os = "android")]
fn publish_android(app: &AppHandle, stat: &StatUpdate, tasks: &[Aria2Task]) {
    use std::time::{SystemTime, UNIX_EPOCH};
    use tauri::Manager;

    let active = stat.num_active > 0;
    let paused = !tasks.is_empty() && tasks.iter().all(|task| task.status == "paused");
    let waiting = !active && stat.num_waiting > 0;
    let progress = crate::services::stat::task_progress(tasks).unwrap_or(0);
    let updated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);

    let (total, downloaded) = tasks.iter().fold((0u64, 0u64), |(total, done), task| {
        (
            total.saturating_add(parse_u64(&task.total_length)),
            done.saturating_add(parse_u64(&task.completed_length)),
        )
    });
    let history = history_snapshot();

    let tasks = tasks.iter().map(orb_task).take(8).collect::<Vec<_>>();

    let status = OrbStatus {
        version: 3,
        // The service only runs while the user has the orb enabled. Keep it
        // visible even with an empty queue so the switch has immediate,
        // discoverable feedback; the Kotlin side renders an idle glyph.
        visible: true,
        active,
        paused,
        waiting,
        count: tasks.len(),
        progress,
        speed: if active { stat.download_speed } else { 0 },
        upload_speed: if active { stat.upload_speed } else { 0 },
        downloaded,
        total,
        remaining: total.saturating_sub(downloaded),
        history_today_bytes: history.today_bytes,
        history_total_bytes: history.total_bytes,
        history_tasks: history.tasks,
        tasks,
        updated_at,
    };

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
async fn drain_android(
    app: &AppHandle,
    aria2: &crate::services::tasks::TaskService,
    tasks: &[Aria2Task],
) {
    use tauri::Manager;

    #[derive(serde::Deserialize)]
    struct Command {
        action: String,
        #[serde(default)]
        gids: Vec<String>,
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
    let paused: Vec<&str> = tasks
        .iter()
        .filter(|task| task.status == "paused")
        .map(|task| task.gid.as_str())
        .collect();
    let active: Vec<&str> = tasks
        .iter()
        .filter(|task| task.status == "active")
        .map(|task| task.gid.as_str())
        .collect();
    let gids = if command.gids.is_empty() {
        match command.action.as_str() {
            "pause" => active,
            "resume" => paused,
            _ => return,
        }
    } else {
        command
            .gids
            .iter()
            .map(String::as_str)
            .filter(|gid| tasks.iter().any(|task| task.gid == *gid))
            .collect()
    };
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
