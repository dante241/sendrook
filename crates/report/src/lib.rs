//! Reports of runs, load tests, single sends and one-shot gRPC / MCP calls (JSON,
//! JUnit XML, HTML).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod html;
pub mod mock;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sendrook_engine::i18n::Translator;
use sendrook_engine::{EngineError, GrpcReply, McpOnce};
use sendrook_model::{Diagnostic, LoadReport, ReportKind, RunItem, RunReport};
use serde_json::{Value, json};

pub use sendrook_engine::send_doc::{SEND_SCHEMA, send_error_json, set_send_error};

/// `schema` of a run report document.
pub const RUN_SCHEMA: &str = "sendrook.run/1";
/// `schema` of a load test document.
pub const LOAD_SCHEMA: &str = "sendrook.load/1";
/// `schema` of a one-shot gRPC call document.
pub const GRPC_SCHEMA: &str = "sendrook.grpc/1";
/// `schema` of a one-shot MCP call document.
pub const MCP_SCHEMA: &str = "sendrook.mcp/1";

pub use html::{load_html, run_html};

/// Writes `report` as `kind` to `path`, creating its parent folders; HTML labels are
/// in the language of `t`.
pub fn write_run_report(
    report: &RunReport,
    kind: ReportKind,
    path: &Path,
    t: &Translator,
) -> Result<(), EngineError> {
    let text = match kind {
        ReportKind::Junit => run_junit(report),
        ReportKind::Json => format!("{}\n", run_json(report)),
        ReportKind::Html => run_html(report, t),
    };
    write_text(path, text)
}

/// Writes a load test `report` as `kind` to `path`; JUnit is `report.unsupported`.
pub fn write_load_report(
    report: &LoadReport,
    kind: ReportKind,
    path: &Path,
    t: &Translator,
) -> Result<(), EngineError> {
    let text = match kind {
        ReportKind::Junit => {
            return Err(EngineError::ReportUnsupported {
                kind: "junit".into(),
            });
        }
        ReportKind::Json => format!("{}\n", load_json(report)),
        ReportKind::Html => load_html(report, t),
    };
    write_text(path, text)
}

/// `value` as a document: `schema` first, then its fields.
fn with_schema(schema: &str, value: serde_json::Result<Value>) -> Value {
    let mut doc = serde_json::Map::new();
    doc.insert("schema".into(), schema.into());
    if let Ok(Value::Object(fields)) = value {
        doc.extend(fields);
    }
    Value::Object(doc)
}

/// `report` as a `sendrook.load/1` document.
pub fn load_json(report: &LoadReport) -> Value {
    with_schema(LOAD_SCHEMA, serde_json::to_value(report))
}

/// `text` parsed as JSON, else kept as a string.
fn json_or_text(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| text.into())
}

/// `pairs` as `[{name, value}]`.
fn name_values(pairs: &[(String, String)]) -> Vec<Value> {
    (pairs.iter())
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect()
}

/// `reply` as a `sendrook.grpc/1` document: final status, each message as JSON, the
/// response headers and trailers, the warnings of the call.
pub fn grpc_json(reply: &GrpcReply) -> Value {
    let status = &reply.status;
    json!({
        "schema": GRPC_SCHEMA,
        "status": {
            "code": status.code,
            "name": status.name,
            "message": status.message,
            "details": status.details_json.as_deref().map(json_or_text),
        },
        "messages": reply.messages.iter().map(|m| json_or_text(m)).collect::<Vec<_>>(),
        "headers": name_values(&reply.handshake.headers),
        "trailers": name_values(&status.trailers),
        "warnings": reply.handshake.warnings,
        "elapsed_ms": reply.elapsed_ms,
    })
}

/// `once` as a `sendrook.mcp/1` document: the server, the call, its result as JSON.
pub fn mcp_json(once: &McpOnce) -> Value {
    json!({
        "schema": MCP_SCHEMA,
        "server": once.server,
        "call": once.call,
        "result": json_or_text(&once.result.result_json),
        "is_error": once.result.is_error,
        "input_required": once.result.input_required,
        "elapsed_ms": once.result.elapsed_ms,
    })
}

/// `reply` as text: each message as JSON indented by 2 spaces (as is when it is not
/// JSON), then the line `<NAME> (<code>)` of the final status.
pub fn grpc_text(reply: &GrpcReply) -> String {
    let mut text = String::new();
    for message in &reply.messages {
        let pretty = serde_json::from_str::<Value>(message)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok());
        text.push_str(pretty.as_deref().unwrap_or(message));
        text.push('\n');
    }
    let _ = writeln!(text, "{} ({})", reply.status.name, reply.status.code);
    text
}

/// `once` as text: the result JSON, then the line `isError: <bool>`.
pub fn mcp_text(once: &McpOnce) -> String {
    let result = once.result.result_json.trim_end_matches('\n');
    format!("{result}\nisError: {}\n", once.result.is_error)
}

/// A `schema` document (`sendrook.grpc/1`, `sendrook.mcp/1`) for a call that failed
/// before its result.
pub fn call_error_json(schema: &str, error: &EngineError) -> Value {
    json!({ "schema": schema, "error": error.diagnostic() })
}

/// Writes `text` to `path`, creating its parent folders.
fn write_text(path: &Path, text: String) -> Result<(), EngineError> {
    let write = || {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)
    };
    write().map_err(|e: std::io::Error| EngineError::RunReportWrite {
        path: path.display().to_string(),
        message: e.to_string(),
    })
}

/// `report` as a `sendrook.run/1` document.
pub fn run_json(report: &RunReport) -> Value {
    with_schema(RUN_SCHEMA, serde_json::to_value(report))
}

/// A `sendrook.run/1` document for a run that failed before sending anything.
pub fn run_error_json(error: &EngineError) -> Value {
    json!({ "schema": RUN_SCHEMA, "error": error.diagnostic() })
}

/// Appends `text` escaped for XML; control characters other than tab, LF and CR and
/// the noncharacters U+FFFE and U+FFFF, which XML 1.0 cannot carry, are dropped.
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c.is_control() || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
}

/// Appends ` name="value"` with `value` escaped.
fn attr(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, r#" {name}=""#);
    escape(out, value);
    out.push('"');
}

/// Microseconds as seconds with 3 decimals.
fn seconds(us: u64) -> String {
    format!("{:.3}", us as f64 / 1_000_000.0)
}

/// `report` as JUnit XML: one `<testsuite>` per item, one `<testcase>` per test, plus
/// one with an `<error>` for an item that failed or a `<skipped>` for one not sent.
pub fn run_junit(report: &RunReport) -> String {
    let items = || report.iterations.iter().flat_map(|i| &i.items);
    let failed = |tests: &[sendrook_model::TestResult]| tests.iter().filter(|t| !t.passed).count();
    fn skip(item: &RunItem) -> Option<&Diagnostic> {
        (item.warnings.iter()).find(|w| w.code == "run.kind_skipped")
    }
    let (mut tests, mut failures, mut errors, mut skipped) = (0, 0, 0, 0);
    for item in items() {
        let skip = usize::from(skip(item).is_some());
        tests += item.tests.len() + usize::from(item.error.is_some()) + skip;
        failures += failed(&item.tests);
        errors += usize::from(item.error.is_some());
        skipped += skip;
    }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites");
    attr(&mut out, "name", &report.target.name);
    attr(&mut out, "tests", &tests.to_string());
    attr(&mut out, "failures", &failures.to_string());
    attr(&mut out, "errors", &errors.to_string());
    attr(&mut out, "skipped", &skipped.to_string());
    attr(&mut out, "time", &seconds(report.duration_us));
    out.push_str(">\n");
    for iteration in &report.iterations {
        for item in &iteration.items {
            let error = usize::from(item.error.is_some());
            let skip = skip(item);
            let skipped = usize::from(skip.is_some());
            out.push_str("  <testsuite");
            attr(&mut out, "name", &item.path);
            let tests = item.tests.len() + error + skipped;
            attr(&mut out, "tests", &tests.to_string());
            attr(&mut out, "failures", &failed(&item.tests).to_string());
            attr(&mut out, "errors", &error.to_string());
            attr(&mut out, "skipped", &skipped.to_string());
            attr(&mut out, "time", &seconds(item.elapsed_us));
            attr(&mut out, "iteration", &iteration.index.to_string());
            out.push_str(">\n");
            for test in &item.tests {
                out.push_str("    <testcase");
                attr(&mut out, "name", &test.name);
                attr(&mut out, "classname", &item.path);
                attr(&mut out, "time", &seconds(test.elapsed_us));
                out.push_str(">\n");
                if !test.passed {
                    out.push_str("      <failure");
                    attr(&mut out, "message", test.error.as_deref().unwrap_or(""));
                    attr(&mut out, "type", "AssertionError");
                    out.push_str("/>\n");
                }
                out.push_str("    </testcase>\n");
            }
            if let Some(e) = &item.error {
                out.push_str("    <testcase");
                attr(&mut out, "name", &item.name);
                attr(&mut out, "classname", &item.path);
                out.push_str(">\n      <error");
                attr(&mut out, "message", &e.message);
                attr(&mut out, "type", &e.code);
                out.push_str("/>\n    </testcase>\n");
            }
            if let Some(w) = skip {
                out.push_str("    <testcase");
                attr(&mut out, "name", &item.name);
                attr(&mut out, "classname", &item.path);
                out.push_str(">\n      <skipped");
                attr(&mut out, "message", &w.message);
                out.push_str("/>\n    </testcase>\n");
            }
            out.push_str("  </testsuite>\n");
        }
    }
    out.push_str("</testsuites>\n");
    out
}

/// Year, month and day of the civil (proleptic Gregorian) date `days` after
/// 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, day)
}

/// `dir/<slug of target_name>-<YYYYMMDD-HHMMSS UTC>.<xml|json|html>`: the slug is the name
/// lower-cased with every run of characters outside `[a-z0-9]` turned into one `-`,
/// without a leading or trailing `-`; `run` when nothing is left.
pub fn default_report_path(
    dir: &Path,
    target_name: &str,
    unix_ms: u64,
    kind: ReportKind,
) -> PathBuf {
    dir.join(format!(
        "{}-{}.{}",
        slug(target_name),
        stamp(unix_ms),
        extension(kind)
    ))
}

/// `dir/<slug of target_name>-load-<YYYYMMDD-HHMMSS UTC>.<json|html>`.
pub fn default_load_report_path(
    dir: &Path,
    target_name: &str,
    unix_ms: u64,
    kind: ReportKind,
) -> PathBuf {
    dir.join(format!(
        "{}-load-{}.{}",
        slug(target_name),
        stamp(unix_ms),
        extension(kind)
    ))
}

fn extension(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::Junit => "xml",
        ReportKind::Json => "json",
        ReportKind::Html => "html",
    }
}

/// UTC date and time of `unix_ms`: `(year, month, day, hour, minute, second)`.
fn civil(unix_ms: u64) -> (u64, u64, u64, u64, u64, u64) {
    let secs = unix_ms / 1_000;
    let (y, mo, d) = civil_from_days(secs / 86_400);
    (
        y,
        mo,
        d,
        secs % 86_400 / 3_600,
        secs % 3_600 / 60,
        secs % 60,
    )
}

/// `YYYYMMDD-HHMMSS` of `unix_ms` in UTC.
fn stamp(unix_ms: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix_ms);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// `name` lower-cased with every run of characters outside `[a-z0-9]` turned into one
/// `-`, without a leading or trailing `-`; `run` when nothing is left.
fn slug(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    for c in name.chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    match slug.trim_end_matches('-') {
        "" => "run".into(),
        s => s.into(),
    }
}
