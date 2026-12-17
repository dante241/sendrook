//! The monitor scheduler: while the app is open, one loop runs the saved monitors of every
//! workspace on their wall-clock schedule, records each run, announces it as
//! `monitor://ran` and alerts on failures (`monitor://failed` to one window, a system
//! notification when no window has focus).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{Id, Monitor, MonitorFailed, MonitorRan};
use sendrook_monitor::{MonitorEngine, MonitorRun, next_fire};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::Notify;

use crate::{AppState, error_info, windows};

/// Longest sleep of the loop, so a sleeping machine that wakes up runs what is due soon.
const MAX_SLEEP_MS: u64 = 60_000;

/// Shows a failure alert to the user outside the app's windows.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

/// The system notification center.
pub struct OsNotifier<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> Notifier for OsNotifier<R> {
    fn notify(&self, title: &str, body: &str) {
        use tauri_plugin_notification::NotificationExt;
        let _ = self
            .0
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show();
    }
}

struct Entry {
    monitor: Monitor,
    /// Next fire time; `None` when disabled.
    next: Option<u64>,
    running: bool,
}

/// Monitors of every workspace with their next fire time (`AppState.monitors`).
#[derive(Default)]
pub struct Scheduler {
    entries: Mutex<HashMap<Id, Entry>>,
    notifier: Mutex<Option<Arc<dyn Notifier>>>,
    wake: Notify,
    stop: CancellationToken,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

impl Scheduler {
    pub fn set_notifier(&self, notifier: Arc<dyn Notifier>) {
        *lock(&self.notifier) = Some(notifier);
    }

    /// The notifier in use; `None` before the app's setup installs one.
    pub(crate) fn notifier(&self) -> Option<Arc<dyn Notifier>> {
        lock(&self.notifier).clone()
    }

    /// When monitor `id` runs next; `None` when it is disabled or unknown.
    pub fn next_of(&self, id: Id) -> Option<u64> {
        lock(&self.entries).get(&id).and_then(|e| e.next)
    }

    /// Replaces the monitor list: a monitor already scheduled with the same schedule keeps
    /// its next time, a new (or newly enabled, or rescheduled) one fires next after `now`.
    pub fn reload(&self, monitors: Vec<Monitor>, now_unix_ms: u64) {
        let mut entries = lock(&self.entries);
        let mut old = std::mem::take(&mut *entries);
        for monitor in monitors {
            let prev = old.remove(&monitor.id);
            let running = prev.as_ref().is_some_and(|e| e.running);
            let kept = prev
                .filter(|e| e.monitor.enabled && e.monitor.schedule == monitor.schedule)
                .and_then(|e| e.next);
            let next = match monitor.enabled {
                true => kept.or_else(|| next_fire(&monitor.schedule, now_unix_ms).ok()),
                false => None,
            };
            let entry = Entry {
                monitor,
                next,
                running,
            };
            entries.insert(entry.monitor.id, entry);
        }
        drop(entries);
        self.wake.notify_one();
    }

    /// Runs every enabled monitor due at `now_unix_ms` that is not running yet, in fire
    /// order, and waits for the runs; the ids that ran. Each one fires next after `now`.
    pub async fn fire_due<R: Runtime>(&self, app: &AppHandle<R>, now_unix_ms: u64) -> Vec<Id> {
        let due = self.take_due(now_unix_ms);
        for m in &due {
            self.run(app, m, now_unix_ms).await;
            if let Some(e) = lock(&self.entries).get_mut(&m.id) {
                e.running = false;
                let enabled = e.monitor.enabled;
                e.next = enabled
                    .then(|| next_fire(&e.monitor.schedule, now_unix_ms).ok())
                    .flatten();
            }
        }
        due.into_iter().map(|m| m.id).collect()
    }

    /// Marks the due monitors running and returns them, earliest first.
    fn take_due(&self, now: u64) -> Vec<Monitor> {
        let mut entries = lock(&self.entries);
        let mut due: Vec<&mut Entry> = entries
            .values_mut()
            .filter(|e| !e.running && e.monitor.enabled && e.next.is_some_and(|n| n <= now))
            .collect();
        due.sort_by_key(|e| (e.next, e.monitor.id));
        due.into_iter()
            .map(|e| {
                e.running = true;
                e.monitor.clone()
            })
            .collect()
    }

    /// One run of `m` on the engine of its root (released after the run); a root that
    /// does not open is recorded as a failed run.
    async fn run<R: Runtime>(&self, app: &AppHandle<R>, m: &Monitor, now: u64) {
        let state = app.state::<AppState>();
        let ran = match engine_of(&state, Path::new(&m.root)).await {
            Ok(engine) => engine.run_monitor(m, now).await,
            Err(e) => {
                let error = e.diagnostic();
                state.idle.record_monitor_failure(m, error, now).await
            }
        };
        // An internal error leaves no record to announce.
        let Ok(ran) = ran else { return };
        let payload = MonitorRan {
            monitor_id: m.id,
            run: ran.summary.clone(),
        };
        let _ = windows::emit(app, "monitor://ran", payload);
        let muted = m.mute_until_ms.is_some_and(|until| until > now);
        if ran.failed && m.notify && !muted {
            self.alert(app, m, &ran);
        }
    }

    /// The failure card to one window, and the system notification when no window of
    /// the app has focus.
    fn alert<R: Runtime>(&self, app: &AppHandle<R>, m: &Monitor, ran: &MonitorRun) {
        let failure = EngineError::MonitorFailed {
            target: ran.summary.target_name.clone(),
            environment: ran.summary.environment_name.clone().unwrap_or_default(),
            cause: ran.cause.clone(),
            streak: ran.streak.to_string(),
        };
        let mut error = error_info(failure);
        // The messages select on these: no environment drops the parentheses, and a
        // `tests_failed` cause reads as the count of failed tests.
        let has_environment = if ran.summary.environment_name.is_some() {
            "yes"
        } else {
            "no"
        };
        let detail = &mut error.detail;
        detail.insert("has_environment".into(), has_environment.into());
        detail.insert("failed_tests".into(), ran.summary.failed.to_string());
        let body_args = error.detail.clone();
        if let Some(label) = windows::alert_target(app) {
            let card = MonitorFailed {
                monitor_id: m.id,
                run_id: ran.summary.id,
                name: m.name.clone(),
                error,
            };
            let _ = windows::emit_to(app, &label, "monitor://failed", card);
        }
        let notifier = lock(&self.notifier).clone();
        let Some(notifier) = notifier.filter(|_| !windows::any_focused(app)) else {
            return;
        };
        let tr = Translator::new(&app.state::<AppState>().idle.user_lang());
        let name = BTreeMap::from([("name".to_owned(), m.name.clone())]);
        let title = tr.message("monitor-notify-title", &name);
        notifier.notify(&title, &tr.message("monitor-notify-body", &body_args));
    }

    /// Time until the earliest next run, at most [`MAX_SLEEP_MS`].
    fn sleep_for(&self, now: u64) -> Duration {
        let entries = lock(&self.entries);
        let next = entries.values().filter_map(|e| e.next).min();
        let ms = next.map_or(MAX_SLEEP_MS, |n| n.saturating_sub(now));
        Duration::from_millis(ms.clamp(1, MAX_SLEEP_MS))
    }

    /// Ends the loop started by [`start`].
    pub fn stop(&self) {
        self.stop.cancel();
    }
}

/// The engine of the workspace at `root`; a root gone from disk fails as opening it
/// does, even while a window still shows it.
async fn engine_of(state: &AppState, root: &Path) -> Result<Arc<Engine>, EngineError> {
    if !root.is_dir() {
        let probe = Engine::with_shared(Arc::clone(state.idle.shared()));
        probe.open_workspace(root).await?;
    }
    Ok(state.registry.open(root).await?.0)
}

/// Notifies through the OS and starts the one loop that runs the monitors: it wakes at
/// the earliest next run, at least once a minute, and on reload.
pub(crate) fn start<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let scheduler = &state.monitors;
    scheduler.set_notifier(Arc::new(OsNotifier(app.clone())));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let scheduler = &state.monitors;
        loop {
            scheduler.fire_due(&app, now_ms()).await;
            tokio::select! {
                _ = scheduler.stop.cancelled() => break,
                _ = scheduler.wake.notified() => {}
                _ = tokio::time::sleep(scheduler.sleep_for(now_ms())) => {}
            }
        }
    });
}
