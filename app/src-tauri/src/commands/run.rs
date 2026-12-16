//! Runs of a collection, folder or request from the runner window. Progress of a run
//! arrives as `run://<run_id>` events carrying `RunProgress`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, load_run_data, mpsc};
use sendrook_model::{
    ErrorInfo, ReportKind, RunData, RunDataPreview, RunOptions, RunPlan, RunProgress, RunReport,
    RunStartOptions, RunTarget, SendContext, UntrustedScripts,
};
use sendrook_report as report;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::windows::{emit_to, engine};
use crate::{AppState, check_tab, error_info, internal};

/// Folder of the workspace that `run_export` and `load_export` write to without a path, as the CLI does.
pub(super) const REPORTS_DIR: &str = "sendrook-reports";

/// What a run of `target` would send, in run order.
#[tauri::command]
#[specta::specta]
pub async fn run_plan<R: Runtime>(
    window: WebviewWindow<R>,
    target: RunTarget,
) -> Result<RunPlan, ErrorInfo> {
    engine(&window)?.run_plan(target).await.map_err(error_info)
}

/// File name and row count of the data file at `path`.
#[tauri::command]
#[specta::specta]
pub async fn run_data_load(path: String) -> Result<RunDataPreview, ErrorInfo> {
    let data = load_data(path).await?;
    let rows = u32::try_from(data.rows.len()).unwrap_or(u32::MAX);
    Ok(RunDataPreview {
        name: data.name,
        rows,
    })
}

// A run of the window still running (`run.busy`), the data file, prompt variables
// without an answer and scripts of a workspace not trusted yet fail here, before any
// event; the progress goes to the calling window only.
/// Starts a run of `target`; progress goes to `run://<run_id>`.
#[tauri::command]
#[specta::specta]
pub async fn run_start<R: Runtime>(
    window: WebviewWindow<R>,
    run_id: String,
    target: RunTarget,
    options: RunStartOptions,
) -> Result<(), ErrorInfo> {
    check_tab(&run_id)?;
    let run = Run::reserve(&window, run_id)?;
    let options = run.prepare(&target, options).await?;
    tauri::async_runtime::spawn(run.finish(target, options));
    Ok(())
}

/// Cancels the run of the calling window; `false` when none runs.
#[tauri::command]
#[specta::specta]
pub async fn run_cancel<R: Runtime>(window: WebviewWindow<R>) -> Result<bool, ErrorInfo> {
    Ok(window.state::<AppState>().cancel_run(window.label()))
}

/// File name of the `kind` report of the last run.
#[tauri::command]
#[specta::specta]
pub async fn run_report_name<R: Runtime>(
    window: WebviewWindow<R>,
    kind: ReportKind,
) -> Result<String, ErrorInfo> {
    let last = window.state::<AppState>().last_run(window.label())?;
    Ok(report_name(&last, kind))
}

/// Writes the `kind` report of the last run to `path` (default location when `None`)
/// and returns the path written.
#[tauri::command]
#[specta::specta]
pub async fn run_export<R: Runtime>(
    window: WebviewWindow<R>,
    kind: ReportKind,
    path: Option<String>,
) -> Result<String, ErrorInfo> {
    let last = window.state::<AppState>().last_run(window.label())?;
    let engine = engine(&window)?;
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => default_path(&engine, &last, kind).await?,
    };
    write_report(&engine, last, kind, path).await
}

/// The data file at `path`, read off the async runtime.
async fn load_data(path: String) -> Result<RunData, ErrorInfo> {
    tauri::async_runtime::spawn_blocking(move || load_run_data(Path::new(&path)))
        .await
        .map_err(internal)?
        .map_err(error_info)
}

/// The engine options of a run (scripts of a workspace not trusted yet ask, remembered
/// prompt answers added), after every check that must fail before the run starts.
async fn prepare_run(
    engine: &Engine,
    target: &RunTarget,
    options: RunStartOptions,
) -> Result<RunOptions, ErrorInfo> {
    let data = match options.data_path {
        Some(path) => Some(load_data(path).await?),
        None => None,
    };
    let prompt_answers = (engine.prompt_answers(options.prompt_answers, options.remember))
        .await
        .map_err(error_info)?;
    let run = RunOptions {
        context: SendContext {
            environment: options.environment,
            prompt_answers,
            untrusted_scripts: UntrustedScripts::Ask,
            ..SendContext::default()
        },
        iterations: Some(options.iterations),
        data,
        delay_ms: options.delay_ms,
        stop_on_failure: options.stop_on_failure,
        folders: Vec::new(),
        requests: Some(options.requests),
    };
    engine
        .run_preflight(target, &run)
        .await
        .map_err(error_info)?;
    Ok(run)
}

/// A run spawned for runner window `label`.
struct Run<R: Runtime> {
    app: AppHandle<R>,
    engine: Arc<Engine>,
    label: String,
    run_id: String,
    cancel: CancellationToken,
}

impl<R: Runtime> Run<R> {
    /// Reserves the run slot of `window` before anything is awaited.
    fn reserve(window: &WebviewWindow<R>, run_id: String) -> Result<Self, ErrorInfo> {
        let engine = engine(window)?;
        let (app, label) = (window.app_handle().clone(), window.label().to_owned());
        let cancel = CancellationToken::new();
        let state = app.state::<AppState>();
        state.reserve_run(&label, &run_id, cancel.clone())?;
        Ok(Self {
            app,
            engine,
            label,
            run_id,
            cancel,
        })
    }

    /// `prepare_run`; a failure frees the reserved slot.
    async fn prepare(
        &self,
        target: &RunTarget,
        options: RunStartOptions,
    ) -> Result<RunOptions, ErrorInfo> {
        let prepared = prepare_run(&self.engine, target, options).await;
        if prepared.is_err() {
            let state = self.app.state::<AppState>();
            state.end_run(&self.label, &self.run_id, None);
        }
        prepared
    }

    /// Runs to the end, forwarding each `RunEvent`, then frees the window's slot (keeping
    /// the report) and sends `Completed` or `Failed`.
    async fn finish(self, target: RunTarget, options: RunOptions) {
        let event = format!("run://{}", self.run_id);
        let (tx, mut rx) = mpsc::channel(64);
        let (engine, cancel) = (Arc::clone(&self.engine), self.cancel.clone());
        let run = tauri::async_runtime::spawn(async move {
            engine.run_collection(target, options, tx, cancel).await
        });
        while let Some(e) = rx.recv().await {
            let _ = emit_to(&self.app, &self.label, &event, RunProgress::Event(e));
        }
        let outcome = match run.await {
            Ok(result) => result.map_err(error_info),
            Err(e) => Err(internal(e)),
        };
        let state = self.app.state::<AppState>();
        let progress = match outcome {
            Ok(report) => {
                state.end_run(&self.label, &self.run_id, Some(report.clone()));
                RunProgress::Completed(report)
            }
            Err(e) => {
                state.end_run(&self.label, &self.run_id, None);
                RunProgress::Failed(e)
            }
        };
        let _ = emit_to(&self.app, &self.label, &event, progress);
    }
}

/// `<slug>-<YYYYMMDD-HHMMSS>.<xml|json|html>` of `last`, as the CLI names its reports.
fn report_name(last: &RunReport, kind: ReportKind) -> String {
    let path =
        report::default_report_path(Path::new(""), &last.target.name, last.started_unix_ms, kind);
    path.to_string_lossy().into_owned()
}

/// `<workspace root>/sendrook-reports/<report name>`.
async fn default_path(
    engine: &Engine,
    last: &RunReport,
    kind: ReportKind,
) -> Result<PathBuf, ErrorInfo> {
    let root = engine.tree().await.map_err(error_info)?.root;
    Ok(Path::new(&root)
        .join(REPORTS_DIR)
        .join(report_name(last, kind)))
}

/// Writes `last` as `kind` to `path` off the async runtime, labelled in the user's
/// language; returns `path`.
async fn write_report(
    engine: &Engine,
    last: RunReport,
    kind: ReportKind,
    path: PathBuf,
) -> Result<String, ErrorInfo> {
    let shown = path.to_string_lossy().into_owned();
    let lang = engine.user_lang();
    tauri::async_runtime::spawn_blocking(move || {
        report::write_run_report(&last, kind, &path, &Translator::new(&lang))
    })
    .await
    .map_err(internal)?
    .map_err(error_info)?;
    Ok(shown)
}
