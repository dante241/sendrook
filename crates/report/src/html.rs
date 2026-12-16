//! Self-contained HTML reports of runs and load tests, labelled in the reader's language.
//!
//! One file without scripts, links or external assets: a strict CSP, one static `<style>`
//! and inline SVG charts. Every user string goes through `escape`/`attr`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sendrook_engine::i18n::Translator;
use sendrook_model::{ChartAxis, Diagnostic, LoadReport, LoadThresholdKind, RunReport};

use super::{attr, civil, escape};
use sendrook_engine::chart;

const CSP: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">"#;

const STYLE: &str = ":root{--bg:#ffffff;--fg:#1c1f24;--muted:#5b6470;--line:#d5d9df;--card:#f4f6f8;--pass:#1f7a3f;--fail:#b3261e;--err:#8a4b00;--p50:#2f6fde;--p95:#8a4b00;--p99:#b3261e}
@media (prefers-color-scheme: dark){:root{--bg:#15171a;--fg:#e6e8eb;--muted:#a3abb5;--line:#3a3f46;--card:#1f2226;--pass:#5fcf86;--fail:#ff8a80;--err:#ffb74d;--p50:#82b1ff;--p95:#ffb74d;--p99:#ff8a80}}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.5 system-ui,sans-serif}
main{max-width:960px;margin:0 auto;padding:24px}
h1{font-size:20px;margin:0 0 12px}
h2{font-size:16px;margin:24px 0 8px}
.facts,.cards{display:flex;flex-wrap:wrap;gap:8px 24px;margin:0 0 16px}
.facts dt,.cards dt{color:var(--muted);font-size:12px}
.facts dd,.cards dd{margin:0;font-weight:600}
.cards div{background:var(--card);padding:8px 12px;border-radius:6px;min-width:120px}
.banner{padding:8px 12px;border-radius:6px;background:var(--card);border-left:4px solid var(--fail)}
.empty,.note{color:var(--muted)}
table{border-collapse:collapse;width:100%;margin:8px 0}
th,td{text-align:left;padding:4px 8px;border-bottom:1px solid var(--line);vertical-align:top}
.url,.method{font-family:ui-monospace,monospace;color:var(--muted)}
.pass{color:var(--pass);fill:var(--pass)}
.fail{color:var(--fail);fill:var(--fail)}
.err{color:var(--err);fill:var(--err)}
details{margin:8px 0;border:1px solid var(--line);border-radius:6px;padding:8px}
summary{cursor:pointer;font-weight:600}
svg{width:100%;height:auto;display:block;margin:8px 0}
svg text{fill:var(--muted);font-size:11px}
svg .grid{stroke:var(--line)}
svg .bar{fill:var(--p50)}
svg polyline{fill:none;stroke-width:2}
svg .p50{stroke:var(--p50)}
svg .p95{stroke:var(--p95)}
svg .p99{stroke:var(--p99)}
svg .line{stroke:var(--p50)}";

/// Chart geometry: view box size and the plot area inside it.
const W: f64 = 640.0;
const H: f64 = 220.0;
const LEFT: f64 = 56.0;
const RIGHT: f64 = 8.0;
const TOP: f64 = 8.0;
const BOTTOM: f64 = 24.0;

fn msg(t: &Translator, key: &str) -> String {
    t.message(key, &BTreeMap::new())
}

/// Appends message `key` escaped.
fn label(out: &mut String, t: &Translator, key: &str) {
    escape(out, &msg(t, key));
}

/// `YYYY-MM-DDTHH:MM:SSZ`.
fn iso(unix_ms: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix_ms);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// Microseconds as milliseconds with one decimal.
fn ms(us: u64) -> String {
    format!("{:.1}", us as f64 / 1_000.0)
}

/// An axis value without float noise: up to 6 decimals, trailing zeros dropped.
fn tick_label(value: f64) -> String {
    let fixed = format!("{value:.6}");
    fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Milliseconds in the CLI flag syntax: `2m`, `30s`, `1m30s`, `250ms`.
fn flag_duration(ms: u64) -> String {
    if !ms.is_multiple_of(1_000) {
        return format!("{ms}ms");
    }
    match (ms / 60_000, ms / 1_000 % 60) {
        (0, s) => format!("{s}s"),
        (m, 0) => format!("{m}m"),
        (m, s) => format!("{m}m{s}s"),
    }
}

/// `<!doctype html>` through the opening `<main>` and its heading.
fn head(out: &mut String, t: &Translator, title_key: &str, name: &str) {
    out.push_str("<!doctype html>\n<html");
    attr(out, "lang", t.lang());
    out.push_str(">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str(CSP);
    let mut title = String::new();
    label(&mut title, t, title_key);
    title.push_str(" · ");
    escape(&mut title, name);
    let _ = write!(
        out,
        "\n<title>{title}</title>\n<style>\n{STYLE}\n</style>\n</head>\n<body>\n<main>\n<h1>{title}</h1>\n"
    );
}

fn tail(out: &mut String) {
    out.push_str("</main>\n</body>\n</html>\n");
}

/// Banners of a cancelled or failed run.
fn banners(out: &mut String, t: &Translator, cancelled: bool, error: Option<&Diagnostic>) {
    if cancelled {
        out.push_str("<p class=\"banner\">");
        label(out, t, "report-cancelled");
        out.push_str("</p>\n");
    }
    if let Some(e) = error {
        out.push_str("<p class=\"banner\"><strong>");
        label(out, t, "report-error");
        out.push_str("</strong> ");
        escape(out, &t.diagnostic(e));
        out.push_str("</p>\n");
    }
}

/// A `<dl>` of `(label key, value)`; values are escaped.
fn facts(out: &mut String, t: &Translator, class: &str, rows: &[(&str, String)]) {
    let _ = write!(out, "<dl class=\"{class}\">");
    for (key, value) in rows {
        out.push_str("<div><dt>");
        label(out, t, key);
        out.push_str("</dt><dd>");
        escape(out, value);
        out.push_str("</dd></div>");
    }
    out.push_str("</dl>\n");
}

/// `<svg role="img" aria-label="…">` with the plot frame and the labels of `axis`.
fn chart_open(out: &mut String, t: &Translator, key: &str, axis: &ChartAxis, span_ms: u64) {
    out.push_str("<svg role=\"img\"");
    attr(out, "aria-label", &msg(t, key));
    let _ = writeln!(out, " viewBox=\"0 0 {W} {H}\">");
    for &tick in &axis.y_ticks {
        let y = y_of(tick, axis);
        let _ = write!(
            out,
            "<line class=\"grid\" x1=\"{LEFT}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\"/><text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\">",
            W - RIGHT,
            LEFT - 6.0,
            y + 4.0
        );
        out.push_str(&tick_label(tick));
        out.push_str("</text>\n");
    }
    for tick in &axis.x_ticks {
        let _ = write!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">",
            x_of(tick.at_ms, span_ms),
            H - 6.0
        );
        escape(out, &tick.label);
        out.push_str("</text>\n");
    }
}

/// Plot y of `value` on `axis` (an axis without a positive top spans 0..1).
fn y_of(value: f64, axis: &ChartAxis) -> f64 {
    let top = if axis.y_max > 0.0 { axis.y_max } else { 1.0 };
    TOP + (1.0 - (value / top).clamp(0.0, 1.0)) * (H - TOP - BOTTOM)
}

/// Plot x of `at_ms` in a span of `span_ms`.
fn x_of(at_ms: u64, span_ms: u64) -> f64 {
    LEFT + at_ms as f64 / span_ms.max(1) as f64 * (W - LEFT - RIGHT)
}

/// One `<polyline>` of `(at_ms, value)` points.
fn polyline(out: &mut String, class: &str, axis: &ChartAxis, span_ms: u64, points: &[(u64, f64)]) {
    let _ = write!(out, "<polyline class=\"{class}\" points=\"");
    for (i, &(at, v)) in points.iter().enumerate() {
        let sep = if i == 0 { "" } else { " " };
        let _ = write!(out, "{sep}{:.1},{:.1}", x_of(at, span_ms), y_of(v, axis));
    }
    out.push_str("\"/>\n");
}

/// `report` as one HTML page.
pub fn run_html(report: &RunReport, t: &Translator) -> String {
    let mut out = String::with_capacity(16 * 1024);
    head(&mut out, t, "report-run-title", &report.target.name);
    banners(&mut out, t, report.cancelled, report.error.as_ref());
    let mut info = vec![("report-started", iso(report.started_unix_ms))];
    info.push((
        "report-duration",
        format!("{} {}", ms(report.duration_us), msg(t, "report-unit-ms")),
    ));
    if let Some(env) = &report.environment {
        info.insert(0, ("report-environment", env.clone()));
    }
    facts(&mut out, t, "facts", &info);
    let n = &report.totals;
    let totals = [
        ("report-requests", n.requests),
        ("report-passed", n.passed),
        ("report-failed", n.failed),
        ("report-errors", n.errors),
        ("report-tests-passed", n.tests_passed),
        ("report-tests-failed", n.tests_failed),
    ];
    facts(
        &mut out,
        t,
        "cards",
        &totals.map(|(k, v)| (k, v.to_string())),
    );
    if report.iterations.is_empty() {
        out.push_str("<p class=\"empty\">");
        label(&mut out, t, "report-run-empty");
        out.push_str("</p>\n");
    } else {
        run_charts(&mut out, report, t);
        for iteration in &report.iterations {
            run_iteration(&mut out, iteration, t);
        }
    }
    tail(&mut out);
    out
}

/// The pass/fail bar and the time of every sent item.
fn run_charts(out: &mut String, report: &RunReport, t: &Translator) {
    out.push_str("<svg role=\"img\"");
    attr(out, "aria-label", &msg(t, "report-run-chart-results"));
    out.push_str(" viewBox=\"0 0 640 24\">\n");
    let n = &report.totals;
    let total = f64::from(n.requests.max(1));
    let mut x = 0.0;
    for (class, count) in [("pass", n.passed), ("fail", n.failed), ("err", n.errors)] {
        let w = f64::from(count) / total * 640.0;
        let _ = writeln!(
            out,
            "<rect class=\"{class}\" x=\"{x:.1}\" y=\"0\" width=\"{w:.1}\" height=\"24\"/>"
        );
        x += w;
    }
    out.push_str("</svg>\n");

    let items: Vec<_> = report.iterations.iter().flat_map(|i| &i.items).collect();
    let max_ms = items.iter().map(|i| i.elapsed_us).max().unwrap_or(0) as f64 / 1_000.0;
    let axis = chart::axis(max_ms, 0);
    chart_open(out, t, "report-run-chart-latency", &axis, 0);
    let slot = (W - LEFT - RIGHT) / items.len().max(1) as f64;
    for (i, item) in items.iter().enumerate() {
        let y = y_of(item.elapsed_us as f64 / 1_000.0, &axis);
        let _ = writeln!(
            out,
            "<rect class=\"bar\" data-item=\"{i}\" x=\"{:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\"/>",
            LEFT + i as f64 * slot + slot * 0.1,
            slot * 0.8,
            H - BOTTOM - y
        );
    }
    out.push_str("</svg>\n");
}

/// One `<details>` with the data row and the items of `iteration`.
fn run_iteration(out: &mut String, iteration: &sendrook_model::RunIteration, t: &Translator) {
    let mut args = BTreeMap::new();
    args.insert("n".to_owned(), (iteration.index + 1).to_string());
    out.push_str("<details open>\n<summary>");
    escape(out, &t.message("report-iteration", &args));
    out.push_str("</summary>\n");
    for (k, v) in &iteration.data {
        out.push_str("<p class=\"data\">");
        escape(out, &format!("{k} = {v}"));
        out.push_str("</p>\n");
    }
    out.push_str("<table>\n<tr>");
    for key in [
        "report-col-request",
        "report-col-response",
        "report-col-time",
        "report-col-tests",
    ] {
        out.push_str("<th>");
        label(out, t, key);
        out.push_str("</th>");
    }
    out.push_str("</tr>\n");
    for item in &iteration.items {
        out.push_str("<tr><td><span class=\"method\">");
        escape(out, &item.method);
        out.push_str("</span> ");
        escape(out, &item.name);
        out.push_str("<br><span class=\"url\">");
        escape(out, &item.url);
        out.push_str("</span></td><td>");
        match (&item.error, item.status) {
            (Some(e), _) => {
                out.push_str("<span class=\"err\">");
                escape(out, &t.diagnostic(e));
                out.push_str("</span>");
            }
            (None, Some(status)) => {
                let _ = write!(out, "{status} ");
                escape(out, item.reason.as_deref().unwrap_or(""));
            }
            (None, None) => {}
        }
        let passed = item.tests.iter().filter(|x| x.passed).count();
        let _ = writeln!(
            out,
            "</td><td>{} {}</td><td>{passed}/{}</td></tr>",
            ms(item.elapsed_us),
            msg(t, "report-unit-ms"),
            item.tests.len()
        );
        for test in item.tests.iter().filter(|x| !x.passed) {
            out.push_str("<tr><td colspan=\"4\" class=\"fail\">");
            escape(out, &test.name);
            out.push_str(": ");
            escape(out, test.error.as_deref().unwrap_or(""));
            out.push_str("</td></tr>\n");
        }
    }
    out.push_str("</table>\n</details>\n");
}

/// `report` as one HTML page with its charts.
pub fn load_html(report: &LoadReport, t: &Translator) -> String {
    let mut out = String::with_capacity(32 * 1024);
    head(&mut out, t, "report-load-title", &report.target.name);
    banners(&mut out, t, report.cancelled, report.error.as_ref());
    let c = &report.config;
    let rps = c
        .rps
        .map_or_else(|| msg(t, "report-load-unlimited"), |r| r.to_string());
    let mut info = vec![
        ("report-started", iso(report.started_unix_ms)),
        ("report-load-vus", c.vus.to_string()),
        ("report-load-rps", rps),
        ("report-duration", flag_duration(c.duration_ms)),
        ("report-load-ramp-up", flag_duration(c.ramp_up_ms)),
    ];
    if let Some(env) = &report.environment {
        info.insert(0, ("report-environment", env.clone()));
    }
    facts(&mut out, t, "facts", &info);
    out.push_str("<ul class=\"requests\">\n");
    for r in &report.requests {
        out.push_str("<li><span class=\"method\">");
        escape(&mut out, &r.method);
        out.push_str("</span> ");
        escape(&mut out, &r.name);
        out.push_str(" <span class=\"url\">");
        escape(&mut out, &r.url);
        out.push_str("</span></li>\n");
    }
    out.push_str("</ul>\n");
    load_cards(&mut out, report, t);
    if report.buckets.is_empty() {
        out.push_str("<p class=\"empty\">");
        label(&mut out, t, "report-load-empty");
        out.push_str("</p>\n");
    } else {
        load_charts(&mut out, report, t);
    }
    load_tables(&mut out, report, t);
    tail(&mut out);
    out
}

/// p50, p95, p99, throughput and error rate of the whole test.
fn load_cards(out: &mut String, report: &LoadReport, t: &Translator) {
    let n = &report.totals;
    let unit = msg(t, "report-unit-ms");
    let lat = |us: u32| format!("{} {unit}", ms(u64::from(us)));
    out.push_str("<dl class=\"cards\">");
    for (name, value) in [
        ("p50", lat(n.p50_us)),
        ("p95", lat(n.p95_us)),
        ("p99", lat(n.p99_us)),
    ] {
        let _ = write!(out, "<div><dt>{name}</dt><dd>{value}</dd></div>");
    }
    out.push_str("</dl>\n");
    let rows = [
        (
            "report-load-throughput",
            format!("{:.1} {}", n.rps, msg(t, "report-unit-rps")),
        ),
        ("report-load-error-rate", format!("{:.1}%", n.error_rate)),
    ];
    facts(out, t, "cards", &rows);
    let mut note = String::new();
    label(&mut note, t, "report-load-footnote");
    let _ = writeln!(out, "<p class=\"note\">{note}</p>");
    let rows = [
        ("report-load-connect", lat(report.connect_p50_us)),
        ("report-load-tls", lat(report.tls_p50_us)),
    ];
    facts(out, t, "facts", &rows);
}

/// Latency p50/p95/p99, throughput and error rate per bucket.
fn load_charts(out: &mut String, report: &LoadReport, t: &Translator) {
    let span = report.elapsed_ms;
    let b = &report.buckets;
    let series = |f: &dyn Fn(&sendrook_model::LoadBucket) -> f64| -> Vec<(u64, f64)> {
        b.iter().map(|x| (x.at_ms, f(x))).collect()
    };
    let us_ms = |us: u32| f64::from(us) / 1_000.0;
    chart_open(out, t, "report-load-chart-latency", &report.axis, span);
    polyline(
        out,
        "p50",
        &report.axis,
        span,
        &series(&|x| us_ms(x.p50_us)),
    );
    polyline(
        out,
        "p95",
        &report.axis,
        span,
        &series(&|x| us_ms(x.p95_us)),
    );
    polyline(
        out,
        "p99",
        &report.axis,
        span,
        &series(&|x| us_ms(x.p99_us)),
    );
    out.push_str("</svg>\n");

    let rps = series(&|x| f64::from(x.requests) * 1_000.0 / x.width_ms.max(1) as f64);
    let errors = series(&|x| {
        if x.requests == 0 {
            0.0
        } else {
            f64::from(x.errors) * 100.0 / f64::from(x.requests)
        }
    });
    for (key, points) in [
        ("report-load-chart-throughput", rps),
        ("report-load-chart-errors", errors),
    ] {
        let max = points.iter().map(|p| p.1).fold(0.0, f64::max);
        let axis = chart::axis(max, span);
        chart_open(out, t, key, &axis, span);
        polyline(out, "line", &axis, span, &points);
        out.push_str("</svg>\n");
    }
}

/// Thresholds, errors by code and warnings.
fn load_tables(out: &mut String, report: &LoadReport, t: &Translator) {
    let unit = msg(t, "report-unit-ms");
    if !report.thresholds.is_empty() {
        section(out, t, "report-thresholds");
        header_row(out, t, &["report-limit", "report-actual", "report-result"]);
        for r in &report.thresholds {
            let key = match r.kind {
                LoadThresholdKind::ErrorRate => "report-load-error-rate",
                LoadThresholdKind::P95 => "report-load-p95-latency",
            };
            let value = |v: f64| match r.kind {
                LoadThresholdKind::ErrorRate => format!("{v:.1}%"),
                LoadThresholdKind::P95 => format!("{v:.1} {unit}"),
            };
            let (class, result) = if r.passed {
                ("pass", "report-pass")
            } else {
                ("fail", "report-fail")
            };
            out.push_str("<tr><td>");
            label(out, t, key);
            out.push_str("</td><td>");
            escape(out, &value(r.limit));
            out.push_str("</td><td>");
            escape(out, &value(r.actual));
            let _ = write!(out, "</td><td class=\"{class}\">");
            label(out, t, result);
            out.push_str("</td></tr>\n");
        }
        out.push_str("</table>\n");
    }
    if !report.errors_by_code.is_empty() {
        section(out, t, "report-errors-by-code");
        out.push_str("<table>\n<tr><th>");
        label(out, t, "report-code");
        out.push_str("</th><th>");
        label(out, t, "report-count");
        out.push_str("</th></tr>\n");
        for e in &report.errors_by_code {
            out.push_str("<tr><td>");
            escape(out, &e.code);
            let _ = writeln!(out, "</td><td>{}</td></tr>", e.count);
        }
        out.push_str("</table>\n");
    }
    if !report.warnings.is_empty() {
        out.push_str("<h2>");
        label(out, t, "report-warnings");
        out.push_str("</h2>\n<ul>\n");
        for w in &report.warnings {
            out.push_str("<li>");
            escape(out, &t.diagnostic(w));
            out.push_str("</li>\n");
        }
        out.push_str("</ul>\n");
    }
}

/// `<h2>` of `key`, then a `<table>` left open for its rows.
fn section(out: &mut String, t: &Translator, key: &str) {
    out.push_str("<h2>");
    label(out, t, key);
    out.push_str("</h2>\n<table>\n");
}

/// A header row: an empty first cell, then `keys`.
fn header_row(out: &mut String, t: &Translator, keys: &[&str]) {
    out.push_str("<tr><th></th>");
    for key in keys {
        out.push_str("<th>");
        label(out, t, key);
        out.push_str("</th>");
    }
    out.push_str("</tr>\n");
}
