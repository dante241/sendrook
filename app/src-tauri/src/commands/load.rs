//! Load test commands of the LoadTest window: check, start, cancel, export, saved
//! load tests. Progress of a load test arrives as `load://<run_id>` events carrying
//! `LoadProgress`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, EngineError, chart, mpsc};
use sendrook_load::{self as load, LoadEngine as _};
use sendrook_model::{
    EnvironmentSelection, ErrorInfo, Id, LoadEvent, LoadOptions, LoadPlan, LoadProgress,
    LoadReport, LoadSpec, ReportFile, ReportKind, RunTarget, SavedLoadTest, SendContext,
    UntrustedScripts,
};
use sendrook_report as report;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use super::run::REPORTS_DIR;
use crate::windows::{emit, emit_to, engine};
use crate::{AppState, check_tab, error_info, internal};

/// The plan `spec` gives for `target` (configuration and caps checked).
#[tauri::command]
#[specta::specta]
pub async fn load_check<R: Runtime>(
    window: WebviewWindow<R>,
    target: RunTarget,
    spec: LoadSpec,
) -> Result<LoadPlan, ErrorInfo> {
    let engine = engine(&window)?;
    let options = load_options(&engine, &spec).await?;
    engine.load_plan(target, &options).await.map_err(error_info)
}

// A load test of the window still running (`load.busy`), a spec that does not parse or
// exceeds the caps, an unknown environment and prompt variables fail here, before any
// event; the progress goes to the calling window only.
/// Starts a load test of `target`; progress goes to `load://<run_id>`.
#[tauri::command]
#[specta::specta]
pub async fn load_start<R: Runtime>(
    window: WebviewWindow<R>,
    run_id: String,
    target: RunTarget,
    spec: LoadSpec,
) -> Result<(), ErrorInfo> {
    check_tab(&run_id)?;
    let run = Load::reserve(&window, run_id)?;
    let options = run.prepare(target, &spec).await?;
    tauri::async_runtime::spawn(run.finish(target, options));
    Ok(())
}

/// Cancels the load test of the calling window; `false` when none runs.
#[tauri::command]
#[specta::specta]
pub async fn load_cancel<R: Runtime>(window: WebviewWindow<R>) -> Result<bool, ErrorInfo> {
    Ok(window.state::<AppState>().cancel_load(window.label()))
}

/// File name of the `kind` report of the last load test.
#[tauri::command]
#[specta::specta]
pub async fn load_report_name<R: Runtime>(
    window: WebviewWindow<R>,
    kind: ReportKind,
) -> Result<String, ErrorInfo> {
    let last = window.state::<AppState>().last_load(window.label())?;
    Ok(report_name(&last, kind))
}

/// Writes the `kind` report of the last load test to `path` (default location when
/// `None`) and returns the path written.
#[tauri::command]
#[specta::specta]
pub async fn load_export<R: Runtime>(
    window: WebviewWindow<R>,
    kind: ReportKind,
    path: Option<String>,
) -> Result<String, ErrorInfo> {
    let last = window.state::<AppState>().last_load(window.label())?;
    let engine = engine(&window)?;
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => reports_dir(&engine).await?.join(report_name(&last, kind)),
    };
    write_report(&engine, last, kind, path).await
}

/// Load reports saved in the workspace.
#[tauri::command]
#[specta::specta]
pub async fn load_report_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Vec<ReportFile>, ErrorInfo> {
    let dir = reports_dir(&*engine(&window)?).await?;
    tauri::async_runtime::spawn_blocking(move || list_reports(&dir))
        .await
        .map_err(internal)?
}

/// Opens the saved load report `name`.
#[tauri::command]
#[specta::specta]
pub async fn load_report_open<R: Runtime>(
    window: WebviewWindow<R>,
    name: String,
) -> Result<(), ErrorInfo> {
    let path = saved_report(&reports_dir(&*engine(&window)?).await?, &name)?;
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(internal)
}

/// Saved load tests of the workspace.
#[tauri::command]
#[specta::specta]
pub async fn load_test_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Vec<SavedLoadTest>, ErrorInfo> {
    Ok(engine(&window)?.load_tests())
}

/// Saves `test` (new or replacing the one with its id) and returns it as stored; every
/// window gets the new settings as `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn load_test_save<R: Runtime>(
    window: WebviewWindow<R>,
    test: SavedLoadTest,
) -> Result<SavedLoadTest, ErrorInfo> {
    let engine = engine(&window)?;
    let saved = engine.save_load_test(test).await.map_err(error_info)?;
    settings_changed(window.app_handle(), &engine)?;
    Ok(saved)
}

/// Deletes the saved load test `id`; every window gets the new settings as
/// `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn load_test_delete<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<(), ErrorInfo> {
    let engine = engine(&window)?;
    engine.delete_load_test(id).await.map_err(error_info)?;
    settings_changed(window.app_handle(), &engine)
}

fn settings_changed<R: Runtime>(app: &AppHandle<R>, engine: &Engine) -> Result<(), ErrorInfo> {
    emit(app, "settings://changed", engine.user_settings_snapshot()).map_err(internal)
}

/// The engine options of `spec`: its parsed configuration and its environment (by name
/// or id; none without one). Scripts never run in a load test.
async fn load_options(engine: &Engine, spec: &LoadSpec) -> Result<LoadOptions, ErrorInfo> {
    let config = load::spec_config(spec).map_err(error_info)?;
    let environment = match &spec.environment {
        Some(name) => {
            let id = engine.find_environment(name).await;
            EnvironmentSelection::Id(id.map_err(error_info)?)
        }
        None => EnvironmentSelection::None,
    };
    Ok(LoadOptions {
        config,
        thresholds: Default::default(),
        folders: Vec::new(),
        context: SendContext {
            environment,
            untrusted_scripts: UntrustedScripts::Skip,
            ..SendContext::default()
        },
    })
}

/// A load test spawned for load test window `label`.
struct Load<R: Runtime> {
    app: AppHandle<R>,
    engine: Arc<Engine>,
    label: String,
    run_id: String,
    cancel: CancellationToken,
}

impl<R: Runtime> Load<R> {
    /// Reserves the load slot of `window` before anything is awaited.
    fn reserve(window: &WebviewWindow<R>, run_id: String) -> Result<Self, ErrorInfo> {
        let engine = engine(window)?;
        let (app, label) = (window.app_handle().clone(), window.label().to_owned());
        let cancel = CancellationToken::new();
        app.state::<AppState>()
            .reserve_load(&label, &run_id, cancel.clone())?;
        Ok(Self {
            app,
            engine,
            label,
            run_id,
            cancel,
        })
    }

    /// The options of `spec`, checked as the load test will check them; a failure frees
    /// the reserved slot.
    async fn prepare(&self, target: RunTarget, spec: &LoadSpec) -> Result<LoadOptions, ErrorInfo> {
        let prepared = async {
            let options = load_options(&self.engine, spec).await?;
            let plan = self.engine.load_plan(target, &options).await;
            plan.map_err(error_info).map(|_| options)
        }
        .await;
        if prepared.is_err() {
            let state = self.app.state::<AppState>();
            state.end_load(&self.label, &self.run_id, None);
        }
        prepared
    }

    /// Runs to the end, forwarding each `LoadEvent` with the chart axis so far (the
    /// largest p99 yet over the configured duration), then records the load, frees the
    /// window's slot (keeping the report) and sends `Completed` or `Failed`.
    async fn finish(self, target: RunTarget, options: LoadOptions) {
        let event = format!("load://{}", self.run_id);
        let duration_ms = options.config.duration_ms;
        let (tx, mut rx) = mpsc::channel(64);
        let (engine, cancel) = (Arc::clone(&self.engine), self.cancel.clone());
        let run = tauri::async_runtime::spawn(async move {
            engine.load_test(target, options, tx, cancel).await
        });
        let mut p99_us = 0;
        while let Some(e) = rx.recv().await {
            if let LoadEvent::Tick(bucket) = &e {
                p99_us = p99_us.max(bucket.p99_us);
            }
            let axis = chart::axis(f64::from(p99_us) / 1000.0, duration_ms);
            let progress = LoadProgress::Event { event: e, axis };
            let _ = emit_to(&self.app, &self.label, &event, progress);
        }
        let outcome = match run.await {
            Ok(result) => result.map_err(error_info),
            Err(e) => Err(internal(e)),
        };
        let state = self.app.state::<AppState>();
        let progress = match outcome {
            Ok(report) => {
                // The history is a convenience: a load it cannot record still ends normally.
                let _ = self.engine.record_load_run(&report).await;
                state.end_load(&self.label, &self.run_id, Some(report.clone()));
                LoadProgress::Completed(report)
            }
            Err(e) => {
                state.end_load(&self.label, &self.run_id, None);
                LoadProgress::Failed(e)
            }
        };
        let _ = emit_to(&self.app, &self.label, &event, progress);
    }
}

/// `<slug>-load-<YYYYMMDD-HHMMSS>.<json|html>` of `last`, as the CLI names its reports.
fn report_name(last: &LoadReport, kind: ReportKind) -> String {
    let path = report::default_load_report_path(
        Path::new(""),
        &last.target.name,
        last.started_unix_ms,
        kind,
    );
    path.to_string_lossy().into_owned()
}

/// `<workspace root>/sendrook-reports`.
async fn reports_dir(engine: &Engine) -> Result<PathBuf, ErrorInfo> {
    let root = engine.tree().await.map_err(error_info)?.root;
    Ok(Path::new(&root).join(REPORTS_DIR))
}

/// Writes `last` as `kind` to `path` off the async runtime, labelled in the user's
/// language; returns `path`.
async fn write_report(
    engine: &Engine,
    last: LoadReport,
    kind: ReportKind,
    path: PathBuf,
) -> Result<String, ErrorInfo> {
    let shown = path.to_string_lossy().into_owned();
    let lang = engine.user_lang();
    tauri::async_runtime::spawn_blocking(move || {
        report::write_load_report(&last, kind, &path, &Translator::new(&lang))
    })
    .await
    .map_err(internal)?
    .map_err(error_info)?;
    Ok(shown)
}

/// The `*.html` files directly in `dir` (symlinks and folders skipped), newest first;
/// none when `dir` does not exist.
fn list_reports(dir: &Path) -> Result<Vec<ReportFile>, ErrorInfo> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(internal(e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(internal)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".html") || !entry.file_type().map_err(internal)?.is_file() {
            continue;
        }
        let meta = entry.metadata().map_err(internal)?;
        let modified = meta.modified().map_err(internal)?;
        let since = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
        files.push(ReportFile {
            name,
            modified_unix_ms: u64::try_from(since.as_millis()).unwrap_or(u64::MAX),
            size: meta.len(),
        });
    }
    files.sort_by(|a, b| (b.modified_unix_ms, &a.name).cmp(&(a.modified_unix_ms, &b.name)));
    Ok(files)
}

/// The report `name` in `dir`: a bare file name (`workspace.path_outside` otherwise) of
/// an existing `*.html` file, not a link (`saved.not_found` otherwise).
fn saved_report(dir: &Path, name: &str) -> Result<PathBuf, ErrorInfo> {
    let path = dir.join(name);
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err(error_info(EngineError::PathOutside { path }));
    }
    let file = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
    if !name.ends_with(".html") || !file {
        let id = name.to_owned();
        return Err(error_info(EngineError::SavedNotFound { id }));
    }
    Ok(path)
}
