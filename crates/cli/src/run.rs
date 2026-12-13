//! `sendrook run`: a workspace, collection, folder or request run through the engine's
//! collection runner, printed as it goes, with JUnit / JSON report files.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use clap::ValueEnum;
use sendrook_engine::i18n::Translator;
use sendrook_engine::report::{self, ReportKind};
use sendrook_engine::{Engine, EngineError, load_run_data, mpsc};
use sendrook_model::{
    Diagnostic, EnvironmentSelection, RunEvent, RunItem, RunOptions, RunReport, RunTarget,
    SendContext, UntrustedScripts, Variables,
};

use super::{CLI_IO, Format, MANIFEST, cancel_on_ctrlc, cli_engine, print_warnings, test_line};

/// Folder, under the working directory, of report files without an export path.
pub(crate) const REPORTS_DIR: &str = "sendrook-reports";
/// Events buffered between the runner and the printer.
const EVENT_BUFFER: usize = 64;

#[derive(clap::Args)]
pub struct RunArgs {
    path: PathBuf,
    #[arg(long, value_name = "NAME_OR_ID")]
    env: Option<String>,
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    iterations: Option<u32>,
    #[arg(long, value_name = "FILE")]
    data: Option<PathBuf>,
    #[arg(long, value_name = "MS", default_value_t = 0)]
    delay_request: u64,
    #[arg(long)]
    bail: bool,
    #[arg(long, value_name = "NAME")]
    folder: Vec<String>,
    #[arg(long)]
    trust: bool,
    #[arg(long, value_enum, value_delimiter = ',')]
    reporter: Vec<Reporter>,
    #[arg(long, value_name = "FILE")]
    reporter_junit_export: Option<PathBuf>,
    #[arg(long, value_name = "FILE")]
    reporter_json_export: Option<PathBuf>,
    #[arg(long, value_name = "FILE")]
    reporter_html_export: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Reporter {
    Junit,
    Json,
    Html,
}

/// Exit codes of `run`.
const EXIT_FAILED: u8 = 1;
const EXIT_ERROR: u8 = 2;
const EXIT_CANCELLED: u8 = 130;

pub fn run(t: &Translator, args: RunArgs) -> ExitCode {
    let cancel = cancel_on_ctrlc();
    let json = args.format == Format::Json;
    let (engine, options, target) = match prepare(&args) {
        Ok(ready) => ready,
        Err(e) => return setup_error(t, json, &e),
    };
    let count = options
        .iterations
        .or(options.data.as_ref().map(|d| d.rows.len() as u32))
        .unwrap_or(1);
    let (progress, mut events) = mpsc::channel(EVENT_BUFFER);
    let result = thread::scope(|s| {
        let runner = s.spawn(|| engine.run_collection_blocking(target, options, progress, cancel));
        let mut iteration = None;
        while let Some(event) = events.blocking_recv() {
            let RunEvent::RequestDone {
                iteration: i, item, ..
            } = event
            else {
                continue;
            };
            if json {
                continue;
            }
            if count > 1 && iteration != Some(i) {
                iteration = Some(i);
                let args = BTreeMap::from([
                    ("index".to_owned(), (i + 1).to_string()),
                    ("count".to_owned(), count.to_string()),
                ]);
                out_line(t.message("cli-run-iteration", &args));
            }
            print_item(t, &item);
        }
        runner.join().expect("runner thread panicked")
    });
    let report = match result {
        Ok(report) => report,
        Err(e) => return setup_error(t, json, &e),
    };
    if json {
        out_line(report::run_json(&report));
    } else {
        if let Some(e) = &report.error {
            print_error(t, e);
        }
        out_line(summary(t, &report));
    }
    let written = write_reports(t, &args, &report);
    if report.cancelled {
        if !json {
            eprintln!("{}", t.message("cli-cancelled", &BTreeMap::new()));
        }
        ExitCode::from(EXIT_CANCELLED)
    } else if written.is_err() || report.error.is_some() || report.totals.errors > 0 {
        ExitCode::from(EXIT_ERROR)
    } else if report.totals.tests_failed > 0 {
        ExitCode::from(EXIT_FAILED)
    } else {
        ExitCode::SUCCESS
    }
}

/// The engine with the target open, and the run options of `args`.
fn prepare(args: &RunArgs) -> Result<(Engine, RunOptions, RunTarget), EngineError> {
    // The secret store goes by the workspace holding a file; inside `path` finds a
    // workspace root given as `path` itself.
    let (engine, unlock) = cli_engine(&args.path.join(MANIFEST), Vec::new())?;
    let target = engine.open_run_path(&args.path)?;
    if let Some(passphrase) = unlock {
        engine.secret_unlock_blocking(passphrase)?;
    }
    let environment = match &args.env {
        Some(name) => EnvironmentSelection::Id(engine.find_environment_blocking(name)?),
        None => EnvironmentSelection::Active,
    };
    let data = args.data.as_deref().map(load_run_data).transpose()?;
    let options = RunOptions {
        context: SendContext {
            environment,
            env_file_vars: Variables::new(),
            overrides: Variables::new(),
            prompt_answers: Variables::new(),
            strict: false,
            untrusted_scripts: if args.trust {
                UntrustedScripts::Run
            } else {
                UntrustedScripts::Skip
            },
            data: Variables::new(),
            iteration: None,
        },
        iterations: args.iterations,
        data,
        delay_ms: args.delay_request,
        stop_on_failure: args.bail,
        folders: args.folder.clone(),
        requests: None,
    };
    Ok((engine, options, target))
}

/// A failure before anything was sent: the `sendrook.run/1` error document on stdout
/// with `--format json`, else `error[<code>]` on stderr.
fn setup_error(t: &Translator, json: bool, e: &EngineError) -> ExitCode {
    if json {
        out_line(report::run_error_json(e));
    } else {
        eprintln!("error[{}]: {}", e.code(), t.error(e.code(), &e.args()));
    }
    ExitCode::from(EXIT_ERROR)
}

/// `line` on stdout. A closed stdout must not stop the run (or panic), so write
/// errors are ignored.
pub(crate) fn out_line(line: impl std::fmt::Display) {
    let _ = writeln!(io::stdout().lock(), "{line}");
}

fn print_error(t: &Translator, e: &Diagnostic) {
    eprintln!("error[{}]: {}", e.code, t.diagnostic(e));
}

/// The request line of `item` and its test lines on stdout; its warnings and error on
/// stderr.
fn print_item(t: &Translator, item: &RunItem) {
    print_warnings(t, &item.warnings);
    let mut args = BTreeMap::from([
        ("name".to_owned(), item.name.clone()),
        ("method".to_owned(), item.method.clone()),
    ]);
    let line = match item.status {
        Some(status) => {
            args.insert("status".into(), status.to_string());
            args.insert("reason".into(), item.reason.clone().unwrap_or_default());
            args.insert("ms".into(), millis(item.elapsed_us));
            t.message("cli-run-item", &args)
        }
        None => t.message("cli-run-item-error", &args),
    };
    let mut out = io::stdout().lock();
    // A closed stdout must not stop the run, so write errors are ignored.
    let _ = writeln!(out, "{line}");
    for test in &item.tests {
        let _ = writeln!(out, "{}", test_line(t, test));
    }
    drop(out);
    if let Some(e) = &item.error {
        print_error(t, e);
    }
}

fn summary(t: &Translator, report: &RunReport) -> String {
    let totals = &report.totals;
    let args = BTreeMap::from([
        ("requests".to_owned(), totals.requests.to_string()),
        ("passed".to_owned(), totals.passed.to_string()),
        ("failed".to_owned(), totals.failed.to_string()),
        ("errors".to_owned(), totals.errors.to_string()),
        ("skipped".to_owned(), totals.skipped.to_string()),
        ("tests".to_owned(), totals.tests.to_string()),
        ("tests_failed".to_owned(), totals.tests_failed.to_string()),
        ("ms".to_owned(), millis(report.duration_us)),
    ]);
    t.message("cli-run-summary", &args)
}

fn millis(us: u64) -> String {
    (us / 1000).to_string()
}

/// Writes the requested report files; `Err` when one could not be written (each
/// failure is on stderr as `error[cli.io]`).
fn write_reports(t: &Translator, args: &RunArgs, report: &RunReport) -> Result<(), ()> {
    let mut result = Ok(());
    for (kind, reporter, export) in [
        (
            ReportKind::Junit,
            Reporter::Junit,
            &args.reporter_junit_export,
        ),
        (ReportKind::Json, Reporter::Json, &args.reporter_json_export),
        (ReportKind::Html, Reporter::Html, &args.reporter_html_export),
    ] {
        if export.is_none() && !args.reporter.contains(&reporter) {
            continue;
        }
        let path = export.clone().unwrap_or_else(|| {
            report::default_report_path(
                Path::new(REPORTS_DIR),
                &report.target.name,
                report.started_unix_ms,
                kind,
            )
        });
        match report::write_run_report(report, kind, &path, t) {
            Ok(()) if args.format == Format::Human => report_written(t, &path),
            Ok(()) => {}
            Err(e) => {
                report_write_failed(t, e);
                result = Err(());
            }
        }
    }
    result
}

/// `cli-run-report-written {path}` on stderr.
pub(crate) fn report_written(t: &Translator, path: &Path) {
    let args = BTreeMap::from([("path".to_owned(), path.display().to_string())]);
    eprintln!("{}", t.message("cli-run-report-written", &args));
}

/// `error[cli.io]` on stderr for a report file that could not be written.
pub(crate) fn report_write_failed(t: &Translator, e: EngineError) {
    let message = match e {
        EngineError::RunReportWrite { path, message } => format!("{path}: {message}"),
        e => e.to_string(),
    };
    let args = BTreeMap::from([("message".to_owned(), message)]);
    eprintln!("error[{CLI_IO}]: {}", t.error(CLI_IO, &args));
}
