//! `sendrook load`: virtual users driving a collection, folder or request through the
//! engine's load driver, a progress line per second, a summary and JSON / HTML reports.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use clap::ValueEnum;
use sendrook_engine::i18n::Translator;
use sendrook_engine::{Engine, EngineError, mpsc, read_env_file};
use sendrook_load::LoadEngine as _;
use sendrook_load::{DEFAULT_VUS, parse_duration, parse_error_rate};
use sendrook_model::ReportKind;
use sendrook_model::{
    EnvironmentSelection, LoadBucket, LoadConfig, LoadEvent, LoadOptions, LoadReport,
    LoadThresholdKind, LoadThresholds, RunTarget, SendContext, UntrustedScripts, Variables,
};
use sendrook_report as report;

use super::{Format, cancel_on_ctrlc, cli_engine, print_warnings, var_parser};
use crate::run::{REPORTS_DIR, out_line, report_write_failed, report_written};

/// Events buffered between the load driver and the printer.
const EVENT_BUFFER: usize = 64;

#[derive(clap::Args)]
pub struct LoadArgs {
    path: PathBuf,
    #[arg(long, value_name = "NAME")]
    folder: Vec<String>,
    #[arg(long, value_name = "NAME_OR_ID")]
    env: Option<String>,
    // Parser replaced in `command` to get a translated error.
    #[arg(long = "var", value_name = "KEY=VALUE", value_parser = var_parser(String::new()))]
    vars: Vec<(String, String)>,
    #[arg(long, value_name = "PATH")]
    env_file: Option<PathBuf>,
    #[arg(long, value_name = "N", default_value_t = DEFAULT_VUS)]
    vus: u32,
    #[arg(long, value_name = "N")]
    rps: Option<u32>,
    #[arg(long, value_name = "D", default_value = "30s")]
    duration: String,
    #[arg(long, value_name = "D", default_value = "0s")]
    ramp_up: String,
    #[arg(long)]
    no_limits: bool,
    #[arg(long, value_name = "P")]
    max_error_rate: Option<String>,
    #[arg(long, value_name = "D")]
    max_p95: Option<String>,
    #[arg(long, value_enum, value_delimiter = ',')]
    reporter: Vec<Reporter>,
    #[arg(long, value_name = "FILE")]
    reporter_json_export: Option<PathBuf>,
    #[arg(long, value_name = "FILE")]
    reporter_html_export: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Reporter {
    Json,
    Html,
}

/// Exit codes of `load`.
const EXIT_THRESHOLD: u8 = 1;
const EXIT_ERROR: u8 = 2;
const EXIT_CANCELLED: u8 = 130;

pub fn load(t: &Translator, args: LoadArgs) -> ExitCode {
    let cancel = cancel_on_ctrlc();
    let json = args.format == Format::Json;
    let (engine, options, target) = match prepare(&args) {
        Ok(ready) => ready,
        Err(e) => return setup_error(t, &e),
    };
    let (progress, mut events) = mpsc::channel(EVENT_BUFFER);
    let result = thread::scope(|s| {
        let driver = s.spawn(|| engine.load_test_blocking(target, options, progress, cancel));
        while let Some(event) = events.blocking_recv() {
            match event {
                LoadEvent::Started { warnings, .. } => print_warnings(t, &warnings),
                LoadEvent::Tick(bucket) if !json => out_line(tick(t, &bucket)),
                _ => {}
            }
        }
        driver.join().expect("load thread panicked")
    });
    let report = match result {
        Ok(report) => report,
        Err(e) => return setup_error(t, &e),
    };
    if json {
        out_line(report::load_json(&report));
    } else {
        print_summary(t, &report);
    }
    if let Some(e) = &report.error {
        eprintln!("error[{}]: {}", e.code, t.diagnostic(e));
    }
    let written = write_reports(t, &args, &report);
    if report.cancelled {
        if !json {
            eprintln!("{}", t.message("cli-cancelled", &BTreeMap::new()));
        }
        ExitCode::from(EXIT_CANCELLED)
    } else if written.is_err() || report.error.is_some() {
        ExitCode::from(EXIT_ERROR)
    } else if report.thresholds.iter().any(|r| !r.passed) {
        ExitCode::from(EXIT_THRESHOLD)
    } else {
        ExitCode::SUCCESS
    }
}

/// The engine with the target open, and the load options of `args`.
fn prepare(args: &LoadArgs) -> Result<(Engine, LoadOptions, RunTarget), EngineError> {
    let config = LoadConfig {
        vus: args.vus,
        rps: args.rps,
        duration_ms: parse_duration(&args.duration)?,
        ramp_up_ms: ramp_up_ms(&args.ramp_up)?,
        no_limits: args.no_limits,
    };
    let thresholds = LoadThresholds {
        max_error_rate_pct: args
            .max_error_rate
            .as_deref()
            .map(parse_error_rate)
            .transpose()?,
        max_p95_ms: args.max_p95.as_deref().map(parse_duration).transpose()?,
    };
    // The secret store goes by the workspace holding a file; inside `path` finds a
    // workspace root given as `path` itself.
    let (engine, unlock) = cli_engine(Vec::new())?;
    let target = engine.open_run_path(&args.path)?;
    if let Some(passphrase) = unlock {
        engine.secret_unlock_blocking(passphrase)?;
    }
    let environment = match &args.env {
        Some(name) => EnvironmentSelection::Id(engine.find_environment_blocking(name)?),
        None => EnvironmentSelection::Active,
    };
    let env_file_vars = match &args.env_file {
        Some(path) => read_env_file(path)?,
        None => Variables::new(),
    };
    let context = SendContext {
        environment,
        env_file_vars,
        // Later `--var` of the same key wins.
        overrides: args.vars.iter().cloned().collect(),
        prompt_answers: Variables::new(),
        strict: false,
        untrusted_scripts: UntrustedScripts::Skip,
        data: Variables::new(),
        iteration: None,
    };
    let options = LoadOptions {
        config,
        thresholds,
        folders: args.folder.clone(),
        context,
    };
    Ok((engine, options, target))
}

/// `--ramp-up`: a duration, or zero written in its syntax (`0s`, `0ms`, `0`).
fn ramp_up_ms(text: &str) -> Result<u64, EngineError> {
    let zero = text.contains('0') && !text.bytes().any(|b| b.is_ascii_digit() && b != b'0');
    if zero && parse_duration(&text.replace('0', "1")).is_ok() {
        return Ok(0);
    }
    parse_duration(text)
}

/// A failure before anything was sent: `error[<code>]` on stderr.
fn setup_error(t: &Translator, e: &EngineError) -> ExitCode {
    eprintln!("error[{}]: {}", e.code(), t.error(e.code(), &e.args()));
    ExitCode::from(EXIT_ERROR)
}

fn args<const N: usize>(pairs: [(&str, String); N]) -> BTreeMap<String, String> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// Microseconds as milliseconds with one decimal.
fn ms(us: u32) -> String {
    format!("{:.1}", f64::from(us) / 1000.0)
}

fn tick(t: &Translator, b: &LoadBucket) -> String {
    let second = b.at_ms / 1000 + 1;
    let a = args([
        ("second", second.to_string()),
        ("requests", b.requests.to_string()),
        ("errors", b.errors.to_string()),
        ("p95", ms(b.p95_us)),
        ("vus", b.vus.to_string()),
    ]);
    t.message("cli-load-tick", &a)
}

fn print_summary(t: &Translator, report: &LoadReport) {
    let totals = &report.totals;
    let lines = [
        (
            "cli-load-summary-requests",
            args([
                ("requests", totals.requests.to_string()),
                ("rps", format!("{:.1}", totals.rps)),
            ]),
        ),
        (
            "cli-load-summary-errors",
            args([
                ("errors", totals.errors.to_string()),
                ("rate", format!("{:.1}", totals.error_rate)),
            ]),
        ),
        (
            "cli-load-summary-latency",
            args([
                ("p50", ms(totals.p50_us)),
                ("p95", ms(totals.p95_us)),
                ("p99", ms(totals.p99_us)),
            ]),
        ),
        (
            "cli-load-summary-dropped",
            args([("dropped", totals.dropped.to_string())]),
        ),
    ];
    for (id, a) in lines {
        out_line(t.message(id, &a));
    }
    for r in &report.thresholds {
        let id = match r.kind {
            LoadThresholdKind::ErrorRate => "cli-load-threshold-error-rate",
            LoadThresholdKind::P95 => "cli-load-threshold-p95",
        };
        let passed = if r.passed { "yes" } else { "no" };
        let a = args([
            ("actual", format!("{:.1}", r.actual)),
            ("limit", format!("{:.1}", r.limit)),
            ("passed", passed.to_owned()),
        ]);
        out_line(t.message(id, &a));
    }
}

/// Writes the requested report files; `Err` when one could not be written (each
/// failure is on stderr as `error[cli.io]`).
fn write_reports(t: &Translator, args: &LoadArgs, report: &LoadReport) -> Result<(), ()> {
    let mut result = Ok(());
    for (kind, reporter, export) in [
        (ReportKind::Json, Reporter::Json, &args.reporter_json_export),
        (ReportKind::Html, Reporter::Html, &args.reporter_html_export),
    ] {
        if export.is_none() && !args.reporter.contains(&reporter) {
            continue;
        }
        let path = export.clone().unwrap_or_else(|| {
            report::default_load_report_path(
                Path::new(REPORTS_DIR),
                &report.target.name,
                report.started_unix_ms,
                kind,
            )
        });
        match report::write_load_report(report, kind, &path, t) {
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
