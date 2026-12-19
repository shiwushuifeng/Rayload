//! The single reader of engine state.
//!
//! Each tick reads the global statistics and every task queue with one
//! multicall and feeds the native surfaces (tray, Dock, taskbar, keep-awake),
//! the floating window, the lifecycle monitor and, while a window exists, the
//! frontend. Engine
//! notifications and task actions request an immediate tick, so the interval
//! only bounds how stale speeds and progress may get.

use super::config::RuntimeConfigState;
use super::float_window::FloatWindow;
use super::monitor::Monitor;
use super::stat::{StatEffects, StatUpdate};
use crate::aria2::types::{Aria2GlobalStat, Aria2Task};
use crate::error::AppError;
use crate::services::tasks::TaskService;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{watch, Notify};

/// Tick interval while a window shows live speeds and progress.
const VISIBLE_INTERVAL: Duration = Duration::from_millis(500);
/// Tick interval otherwise: the tray and taskbar need no more, and engine
/// notifications still wake the pump at once.
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(2);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(10);

pub const SNAPSHOT_EVENT: &str = "tasks:snapshot";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(skip)]
    wire: std::sync::OnceLock<String>,
    pub sequence: u64,
    pub stat: StatUpdate,
    /// Active, waiting and stopped tasks without internal ones.
    pub tasks: Vec<TaskListRow>,
}

#[derive(Default)]
struct Published {
    sequence: u64,
    snapshot: Option<Arc<Snapshot>>,
}

struct Running {
    stop: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

/// Managed for the whole app lifetime; reads run only between
/// [`Pump::start`] and [`Pump::stop`], i.e. while an engine is up.
pub struct Pump {
    reset: std::sync::atomic::AtomicBool,
    wake: Notify,
    published: watch::Sender<Published>,
    running: Mutex<Option<Running>>,
    /// The task whose details are open; it keeps its whole file list.
    detailed: Mutex<Option<String>>,
    last_detail: Mutex<Option<std::time::Instant>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskListRow(Aria2Task);

impl From<Aria2Task> for TaskListRow {
    fn from(mut task: Aria2Task) -> Self {
        if task.files.len() > 1 {
            task.files_total = Some(task.files.len());
            let index = task
                .files
                .iter()
                .position(|f| f.selected == "true")
                .unwrap_or(0);
            task.files = vec![task.files.swap_remove(index)];
        }
        if let Some(file) = task.files.first_mut() {
            file.uris = Vec::new();
        }
        task.bitfield = None;
        task.num_pieces = None;
        task.piece_length = None;
        task.bittorrent = task.bittorrent.map(|bt| crate::aria2::types::Aria2BtInfo {
            info: bt.info,
            state: bt.state,
            file_selection_state: bt.file_selection_state,
            error: bt.error,
            num_peers: bt.num_peers,
            num_seeds: bt.num_seeds,
            progress: bt.progress,
            ..Default::default()
        });
        task.ed2k = task.ed2k.map(|e| crate::aria2::types::Aria2Ed2kInfo {
            name: e.name,
            search_active: e.search_active,
            hash: e.hash,
            peer_count: e.peer_count,
            connected_server_count: e.connected_server_count,
            queued_peer_count: e.queued_peer_count,
            ..Default::default()
        });
        if let Some(m) = task.media.as_mut() {
            m.tracks = Vec::new();
        }
        Self(task)
    }
}

// Only changed rows cross the serializer on normal ticks.
impl serde::Serialize for TaskListRow {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(&self.0).map_err(serde::ser::Error::custom)?;
        if let Some(obj) = value.as_object_mut() {
            obj.retain(|_, v| !v.is_null());
            for key in ["bittorrent", "ed2k", "media"] {
                if let Some(info) = obj.get_mut(key).and_then(|v| v.as_object_mut()) {
                    info.retain(|k, v| !v.is_null() && k != "tracks" && k != "webSeeds");
                }
            }
        }
        if let Some(file) = value
            .pointer_mut("/files/0")
            .and_then(|v| v.as_object_mut())
        {
            file.remove("uris");
        }
        value.serialize(s)
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskDelta<'a> {
    sequence: u64,
    stat: &'a StatUpdate,
    upserts: Vec<&'a TaskListRow>,
    removed: Vec<&'a str>,
}
impl Snapshot {
    pub fn encoded(&self) -> Result<String, AppError> {
        if let Some(wire) = self.wire.get() {
            return Ok(wire.clone());
        }
        let start = std::time::Instant::now();
        let wire = serde_json::to_string(self).map_err(|e| AppError::Engine(e.to_string()))?;
        log::trace!(
            "pump full bytes={} encode_us={}",
            wire.len(),
            start.elapsed().as_micros()
        );
        let _ = self.wire.set(wire.clone());
        Ok(wire)
    }
    fn delta<'a>(&'a self, previous: &'a Self) -> TaskDelta<'a> {
        let mut before: std::collections::HashMap<_, _> = previous
            .tasks
            .iter()
            .map(|row| (row.0.gid.as_str(), row))
            .collect();
        let upserts = self
            .tasks
            .iter()
            .filter(|row| before.remove(row.0.gid.as_str()) != Some(*row))
            .collect();
        TaskDelta {
            sequence: self.sequence,
            stat: &self.stat,
            upserts,
            removed: before.into_keys().collect(),
        }
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TaskDetail<'a> {
    sequence: u64,
    task: &'a Aria2Task,
    peers: serde_json::Value,
}

impl Pump {
    pub fn new() -> Self {
        Self {
            reset: true.into(),
            wake: Notify::new(),
            published: watch::Sender::new(Published::default()),
            running: Mutex::new(None),
            detailed: Mutex::new(None),
            last_detail: Mutex::new(None),
        }
    }

    /// Names the task whose details are open, or none.
    pub fn set_detailed(&self, gid: Option<String>) {
        *self
            .detailed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = gid;
        *self
            .last_detail
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.wake();
    }

    /// Requests a tick now; repeated requests before it runs coalesce.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Waits for a snapshot read after this call.
    pub async fn refresh(&self) -> Result<Arc<Snapshot>, AppError> {
        let mut published = self.published.subscribe();
        let requested = published.borrow_and_update().sequence;
        self.reset.store(true, std::sync::atomic::Ordering::Release);
        self.wake();
        let next = tokio::time::timeout(
            REFRESH_TIMEOUT,
            published.wait_for(|value| value.sequence > requested && value.snapshot.is_some()),
        )
        .await
        .map_err(|_| AppError::Engine("Download engine did not answer".into()))?
        .map_err(|_| AppError::Engine("Download engine is not running".into()))?;
        Ok(next.snapshot.clone().expect("checked by wait_for"))
    }

    pub fn start(self: &Arc<Self>, app: AppHandle, aria2: Arc<TaskService>) {
        let (stop, stopped) = watch::channel(false);
        let pump = Arc::clone(self);
        let task = tokio::spawn(async move { pump.run(app, aria2, stopped).await });
        let previous = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(Running { stop, task });
        if let Some(previous) = previous {
            let _ = previous.stop.send(true);
        }
    }

    pub async fn stop(&self) {
        let running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(running) = running {
            let _ = running.stop.send(true);
            if let Err(error) = running.task.await {
                log::warn!("pump: join failed: {error}");
            }
        }
    }

    async fn run(
        &self,
        app: AppHandle,
        aria2: Arc<TaskService>,
        mut stopped: watch::Receiver<bool>,
    ) {
        self.reset.store(true, std::sync::atomic::Ordering::Release);
        let mut effects = StatEffects::default();
        let float = FloatWindow::default();
        let mut monitor: Option<Monitor> = None;
        loop {
            let window = app.get_webview_window("main");
            let visible = window
                .as_ref()
                .is_some_and(|window| window.is_visible().unwrap_or(false))
                || super::float_window::exists(&app);
            let interval = match self
                .tick(
                    &app,
                    &aria2,
                    window.is_some(),
                    &mut effects,
                    &float,
                    &mut monitor,
                )
                .await
            {
                Ok(()) if visible => VISIBLE_INTERVAL,
                Ok(()) => BACKGROUND_INTERVAL,
                Err(error) => {
                    // A busy engine answers late; only a process exit restarts it.
                    log::debug!("pump: read failed: {error}");
                    BACKGROUND_INTERVAL
                }
            };
            tokio::select! {
                _ = tokio::time::sleep(interval) => {}
                _ = self.wake.notified() => {}
                _ = stopped.changed() => {
                    effects.release().await;
                    log::info!("pump: stopped");
                    return;
                }
            }
        }
    }

    async fn tick(
        &self,
        app: &AppHandle,
        aria2: &TaskService,
        window: bool,
        effects: &mut StatEffects,
        float: &FloatWindow,
        monitor: &mut Option<Monitor>,
    ) -> Result<(), AppError> {
        // Stopped tasks matter only to the task list.
        let (stat, mut tasks) = aria2.snapshot(window).await?;
        let stat = stat_update(&stat);

        let config = match app.try_state::<RuntimeConfigState>() {
            Some(state) => state.snapshot().await,
            None => super::config::RuntimeConfig::default(),
        };
        let active: Vec<_> = tasks
            .iter()
            .filter(|task| task.status == "active")
            .cloned()
            .collect();
        effects.apply(app, &config, &stat, &active).await;

        let queued: Vec<_> = tasks
            .iter()
            .filter(|task| matches!(task.status.as_str(), "active" | "waiting" | "paused"))
            .cloned()
            .collect();
        float.sync(app, config.float_window, &stat, &queued);
        super::float_orb::drain_commands(app, aria2, &queued).await;
        super::float_orb::refresh_history(app).await;
        super::float_orb::refresh_lan_peers(app).await;
        let orb_config = match app.try_state::<RuntimeConfigState>() {
            Some(state) => state.snapshot().await,
            None => config.clone(),
        };
        super::float_orb::publish(app, &stat, &queued, &orb_config);
        match monitor {
            Some(monitor) => monitor.observe(app, aria2, &queued).await,
            None => *monitor = Some(Monitor::new(&queued)),
        }

        if window {
            if let Err(error) = super::tasks::bittorrent::decorate(app, &mut tasks).await {
                log::warn!("pump: selection state unavailable: {error}");
            }
        }
        let (sequence, previous) = {
            let last = self.published.borrow();
            (last.sequence + 1, last.snapshot.clone())
        };
        if window {
            let gid = self
                .detailed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            let due = self
                .last_detail
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none_or(|at| at.elapsed() >= VISIBLE_INTERVAL);
            if let Some(task) = tasks
                .iter()
                .filter(|_| due)
                .find(|t| Some(t.gid.as_str()) == gid.as_deref())
            {
                let peers = if task.bittorrent.is_some() {
                    aria2
                        .get_peers(&task.gid)
                        .await
                        .unwrap_or_else(|_| serde_json::json!([]))
                } else {
                    serde_json::json!([])
                };
                let current = self
                    .detailed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if *current == gid {
                    *self
                        .last_detail
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                        Some(std::time::Instant::now());
                    if let Err(e) = emit_measured(
                        app,
                        "task:detail",
                        &TaskDetail {
                            sequence,
                            task,
                            peers,
                        },
                    ) {
                        log::debug!("detail: {e}");
                    }
                }
            }
        }
        let snapshot = Arc::new(Snapshot {
            wire: Default::default(),
            sequence,
            stat,
            tasks: tasks.into_iter().map(TaskListRow::from).collect(),
        });
        let reset = self
            .reset
            .swap(!window, std::sync::atomic::Ordering::AcqRel);
        if window {
            let result = match previous.filter(|_| !reset) {
                Some(old) => emit_measured(app, "tasks:delta", &snapshot.delta(&old)),
                None => app
                    .emit_str(SNAPSHOT_EVENT, snapshot.encoded()?)
                    .map_err(|e| AppError::Engine(e.to_string())),
            };
            if let Err(e) = result {
                self.reset.store(true, std::sync::atomic::Ordering::Release);
                log::debug!("pump: {e}");
            }
        }
        self.published.send_modify(|published| {
            published.sequence = sequence;
            published.snapshot = Some(snapshot);
        });
        Ok(())
    }
}

fn emit_measured(
    app: &AppHandle,
    event: &str,
    payload: &impl serde::Serialize,
) -> Result<(), AppError> {
    let start = std::time::Instant::now();
    let wire = serde_json::to_string(payload).map_err(|e| AppError::Engine(e.to_string()))?;
    log::trace!(
        "pump {event} bytes={} encode_us={}",
        wire.len(),
        start.elapsed().as_micros()
    );
    app.emit_str(event, wire)
        .map_err(|e| AppError::Engine(e.to_string()))
}
fn stat_update(stat: &Aria2GlobalStat) -> StatUpdate {
    let number = |value: &str| value.parse::<u64>().unwrap_or(0);
    StatUpdate {
        download_speed: number(&stat.download_speed),
        upload_speed: number(&stat.upload_speed),
        num_active: number(&stat.num_active),
        num_waiting: number(&stat.num_waiting),
        num_stopped: number(&stat.num_stopped),
        num_stopped_total: number(&stat.num_stopped_total),
    }
}

/// Requests an immediate snapshot, e.g. after a task changed.
pub fn wake(app: &AppHandle) {
    if let Some(pump) = app.try_state::<Arc<Pump>>() {
        pump.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_file_lists_keep_selected_files_in_index_order() {
        let mut task = Aria2Task {
            files: (0..200)
                .map(|index| crate::aria2::types::Aria2File {
                    index: (index + 1).to_string(),
                    selected: if index >= 150 { "true" } else { "false" }.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        task.bitfield = Some("ff".into());
        let row = TaskListRow::from(task);
        let wire = serde_json::to_value(&row).unwrap();
        assert_eq!(wire["files"][0]["index"], "151");
        assert!(wire.get("bitfield").is_none() && wire["files"][0].get("uris").is_none());
        assert_eq!(row.0.files_total, Some(200));
    }
    #[test]
    fn payload_budget() {
        for count in [0usize, 1, 20] {
            let mut tasks: Vec<_> = (0..1000 + count)
                .map(|i| Aria2Task {
                    gid: i.to_string(),
                    status: if i < 1000 { "complete" } else { "active" }.into(),
                    dir: "/Download".into(),
                    total_length: "1000".into(),
                    completed_length: "500".into(),
                    files: vec![crate::aria2::types::Aria2File {
                        path: format!("/Download/file{i}"),
                        selected: "true".into(),
                        index: "1".into(),
                        length: "1000".into(),
                        completed_length: "500".into(),
                        uris: vec![crate::aria2::types::Aria2FileUri {
                            uri: format!("https://example.org/file{i}"),
                            status: "used".into(),
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect();
            let mut bt = tasks[0].clone();
            bt.gid = "bt".into();
            bt.num_pieces = Some("20000".into());
            bt.bitfield = Some("a".repeat(5000));
            bt.bittorrent = Some(Default::default());
            let detail = serde_json::to_vec(&TaskDetail {
                sequence: 2,
                task: &bt,
                peers: serde_json::json!([]),
            })
            .unwrap()
            .len();
            tasks.push(bt);
            let stat = StatUpdate::default();
            let baseline = serde_json::to_vec(&serde_json::json!({"stat":stat,"tasks":tasks}))
                .unwrap()
                .len();
            let first = Snapshot {
                sequence: 1,
                stat,
                tasks: tasks.into_iter().map(TaskListRow::from).collect(),
                wire: Default::default(),
            };
            let mut next = first.clone();
            next.sequence += 1;
            for row in &mut next.tasks[1000..1000 + count] {
                row.0.completed_length = "501".into();
            }
            let delta = serde_json::to_vec(&next.delta(&first)).unwrap().len();
            let cold = first.encoded().unwrap().len();
            println!("active={count} before={baseline} cold={cold} delta={delta} detail={detail}");
            assert!(detail <= 262144 && delta <= if count == 0 { 2048 } else { 32768 });
        }
    }
    #[test]
    fn diff_changes_only() {
        let make = |sequence, ids: Vec<(&str, &str)>| Snapshot {
            wire: Default::default(),
            sequence,
            stat: Default::default(),
            tasks: ids
                .into_iter()
                .map(|(id, status)| {
                    TaskListRow::from(Aria2Task {
                        gid: id.into(),
                        status: status.into(),
                        ..Default::default()
                    })
                })
                .collect(),
        };
        let a = make(1, vec![("a", "active"), ("b", "active")]);
        let b = make(2, vec![("a", "paused"), ("c", "active")]);
        let d = b.delta(&a);
        assert_eq!(d.sequence, 2);
        assert_eq!(d.upserts.len(), 2);
        assert_eq!(d.removed, vec!["b"]);
        assert!(b.delta(&b).upserts.is_empty());
        let pump = Pump::new();
        for gid in [Some("a".into()), Some("b".into()), None] {
            pump.set_detailed(gid.clone());
            assert_eq!(*pump.detailed.lock().unwrap(), gid);
        }
    }

    #[test]
    fn stat_strings_parse_and_garbage_reads_as_zero() {
        let stat = Aria2GlobalStat {
            download_speed: "1048576".into(),
            upload_speed: "x".into(),
            num_active: "2".into(),
            num_waiting: "1".into(),
            num_stopped: "3".into(),
            num_stopped_total: "4".into(),
        };
        let update = stat_update(&stat);
        assert_eq!(update.download_speed, 1_048_576);
        assert_eq!(update.upload_speed, 0);
        assert_eq!(update.num_active, 2);
        assert_eq!(update.num_stopped_total, 4);
    }

    #[tokio::test]
    async fn refresh_returns_the_next_published_snapshot() {
        let pump = Arc::new(Pump::new());
        let reader = Arc::clone(&pump);
        let refresh = tokio::spawn(async move { reader.refresh().await });
        tokio::task::yield_now().await;
        pump.wake.notified().await;
        pump.published.send_modify(|published| {
            published.sequence += 1;
            published.snapshot = Some(Arc::new(Snapshot {
                wire: Default::default(),
                sequence: 1,
                stat: StatUpdate::default(),
                tasks: Vec::new(),
            }));
        });
        assert!(refresh.await.unwrap().is_ok());
    }
}
