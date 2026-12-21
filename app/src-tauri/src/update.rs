//! The in-app updater over `tauri-plugin-updater`: the daily check when the app opens
//! (`update-check.json` in the data folder holds when it last ran), the manual check, the
//! update found kept as the pending one, and its install with download progress.
//!
//! The plugin is initialized only when the configuration has `plugins.updater`; without
//! it every check fails with `update.check_failed` and nothing is ever pending. Its
//! JavaScript commands are never exposed: only the app's own commands drive it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_engine::EngineError;
use sendrook_model::ErrorInfo;
use tauri::ipc::{Channel, Invoke};
use tauri::plugin::{Plugin, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use crate::{AppState, error_info, windows};

/// Event sent to the `main` window when the launch check finds a version to offer.
pub const UPDATE_AVAILABLE: &str = "update://available";

/// The file in the data folder holding the time of the last automatic check.
const MARK_FILE: &str = "update-check.json";

/// A newer release than the running app.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    /// `pub_date` of the release manifest.
    pub date: Option<String>,
}

/// Bytes of the update downloaded so far, of `total` when the server tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// Replaces installing the verified update and restarting: managed by tests to receive
/// the bytes instead.
pub struct InstallOverride(pub Box<dyn Fn(Vec<u8>) -> Result<(), String> + Send + Sync>);

/// The update found by the last check, waiting to be installed.
#[derive(Default)]
pub(crate) struct Pending(Mutex<Option<Update>>);

impl Pending {
    fn get(&self) -> Option<Update> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, update: Option<Update>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = update;
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Mark {
    last_check_ms: i64,
}

/// The configuration has `plugins.updater`, so the updater plugin is initialized.
pub(crate) fn configured<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.config().plugins.0.contains_key("updater")
}

/// `tauri-plugin-updater`, whose initialization (it needs its configuration) is skipped
/// when the configuration has no `plugins.updater`. Plugins are initialized when the app
/// is built, before its setup hook, so this is the one place the choice can be made.
pub(crate) struct OptionalUpdater<R: Runtime>(TauriPlugin<R, tauri_plugin_updater::Config>);

impl<R: Runtime> OptionalUpdater<R> {
    pub(crate) fn new() -> Self {
        Self(tauri_plugin_updater::Builder::new().build())
    }
}

impl<R: Runtime> Plugin<R> for OptionalUpdater<R> {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn initialize(
        &mut self,
        app: &AppHandle<R>,
        config: serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if config.is_null() {
            return Ok(());
        }
        self.0.initialize(app, config)
    }

    fn extend_api(&mut self, _invoke: Invoke<R>) -> bool {
        false
    }
}

fn check_failed(reason: impl ToString) -> ErrorInfo {
    error_info(EngineError::UpdateCheckFailed {
        reason: reason.to_string(),
    })
}

fn install_error(e: UpdaterError) -> ErrorInfo {
    match e {
        UpdaterError::Minisign(_)
        | UpdaterError::Base64(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::SignedVersionMismatch { .. }
        | UpdaterError::MissingSignedVersion => error_info(EngineError::UpdateSignatureInvalid),
        e => error_info(EngineError::UpdateInstallFailed {
            reason: e.to_string(),
        }),
    }
}

fn info(update: &Update) -> UpdateInfo {
    UpdateInfo {
        version: update.version.clone(),
        current_version: update.current_version.clone(),
        notes: update.body.clone(),
        date: update
            .raw_json
            .get("pub_date")
            .and_then(|d| d.as_str())
            .map(str::to_owned),
    }
}

/// Asks the release server; `None` when its release is not newer than the running app.
async fn fetch<R: Runtime>(app: &AppHandle<R>) -> Result<Option<Update>, ErrorInfo> {
    if !configured(app) {
        return Err(check_failed("the updater is not configured"));
    }
    let updater = app.updater().map_err(check_failed)?;
    updater.check().await.map_err(check_failed)
}

/// The manual check: asks now whatever the switch, the mark or the skipped version say;
/// the release found becomes the pending update.
pub(crate) async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<Option<UpdateInfo>, ErrorInfo> {
    let found = fetch(app).await?;
    let out = found.as_ref().map(info);
    app.state::<Pending>().set(found);
    Ok(out)
}

/// The update found by the last check, if any; never asks the server.
pub(crate) fn pending<R: Runtime>(app: &AppHandle<R>) -> Option<UpdateInfo> {
    app.state::<Pending>().get().as_ref().map(info)
}

/// Downloads the pending update, reporting progress on `on_progress`, checks its
/// signature with the configured key, then installs it and restarts the app (or hands
/// the bytes to the managed [`InstallOverride`]).
pub async fn install<R: Runtime>(
    app: &AppHandle<R>,
    on_progress: Channel<UpdateProgress>,
) -> Result<(), ErrorInfo> {
    if !configured(app) {
        return Err(check_failed("the updater is not configured"));
    }
    let update = app
        .state::<Pending>()
        .get()
        .ok_or_else(|| error_info(EngineError::UpdateNotPending))?;
    let mut downloaded = 0u64;
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = on_progress.send(UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(install_error)?;
    if let Some(hook) = app.try_state::<InstallOverride>() {
        return (hook.0)(bytes)
            .map_err(|reason| error_info(EngineError::UpdateInstallFailed { reason }));
    }
    update.install(&bytes).map_err(install_error)?;
    app.restart()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn mark_path(data_dir: &Path) -> PathBuf {
    data_dir.join(MARK_FILE)
}

fn read_mark(data_dir: &Path) -> Option<i64> {
    let text = std::fs::read(mark_path(data_dir)).ok()?;
    serde_json::from_slice::<Mark>(&text)
        .ok()
        .map(|m| m.last_check_ms)
}

fn write_mark(data_dir: &Path, last_check_ms: i64) {
    if let Ok(text) = serde_json::to_vec(&Mark { last_check_ms }) {
        let _ = std::fs::write(mark_path(data_dir), text);
    }
}

/// The automatic check when the app opens: at most once a day and only while the switch
/// is on. A newer release the user did not skip becomes the pending update and is sent
/// to `main` as [`UPDATE_AVAILABLE`]; a failure stays silent.
pub fn check_on_launch<R: Runtime>(app: &AppHandle<R>) -> tauri::async_runtime::JoinHandle<()> {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if !configured(&app) {
            return;
        }
        let state = app.state::<AppState>();
        let settings = state.idle.user_settings().updates;
        let data_dir = state.data_dir().to_path_buf();
        let now = now_ms();
        if !settings.check_due(read_mark(&data_dir), now) {
            return;
        }
        write_mark(&data_dir, now);
        let Ok(Some(update)) = fetch(&app).await else {
            return;
        };
        if !settings.offers(&update.version) {
            return;
        }
        let found = info(&update);
        app.state::<Pending>().set(Some(update));
        let _ = windows::emit_to(&app, "main", UPDATE_AVAILABLE, found);
    })
}
