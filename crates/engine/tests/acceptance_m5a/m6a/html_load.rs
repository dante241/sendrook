//! `report::load_html` of `spike` / `empty` (AC-22.a–f) and the report language
//! (AC-23.a–c).

use std::fs;
use std::path::PathBuf;

use sendrook_engine::chart;
use sendrook_engine::i18n::Translator;
use sendrook_model::ChartAxis;
use sendrook_report as report;

use super::html::{assert_frame, chart, msg, said, tags, visible};
use super::support::*;

fn en() -> Translator {
    Translator::new("en")
}

fn spike_html() -> String {
    report::load_html(&spike(), &en())
}

/// Tick labels of an axis as a renderer may print them (`125` or `125.0`).
#[track_caller]
fn assert_y_labels(svg: &str, axis: &ChartAxis) {
    let text = visible(svg);
    for y in &axis.y_ticks {
        assert!(
            text.contains(&format!("{y}")) || text.contains(&format!("{y:.1}")),
            "no y label {y} in {text}"
        );
    }
}

#[test]
fn ac22_a_frame() {
    assert_frame(&spike_html(), "en");
}

#[test]
fn ac22_b_config_line_and_cards() {
    let text = visible(&spike_html());
    for s in [
        "50", "200", "30s", "140.0", "310.0", "450.0", "199.6", "req/s", "0.2", "%",
    ] {
        assert!(text.contains(s), "missing {s}");
    }
    assert!(text.contains("2m") || text.contains("2:00"));
}

#[test]
fn ac22_c_three_charts_on_their_axes() {
    let html = spike_html();
    let t = en();
    let r = spike();
    assert_eq!(svgs_with_role(&html), 3, "expected 3 role=img charts");
    let latency = chart(&html, &t, "report-load-chart-latency");
    assert_eq!(tags(latency, "polyline").len(), 3);
    assert_y_labels(latency, &r.axis);
    let x = visible(latency);
    for tick in &r.axis.x_ticks {
        assert!(x.contains(&tick.label), "no x label {}", tick.label);
    }
    assert!(x.contains("2:00"));
    let throughput = chart(&html, &t, "report-load-chart-throughput");
    assert_eq!(tags(throughput, "polyline").len(), 1);
    assert_y_labels(throughput, &chart::axis(200.0, r.elapsed_ms));
    let errors = chart(&html, &t, "report-load-chart-errors");
    assert_eq!(tags(errors, "polyline").len(), 1);
    assert_y_labels(errors, &chart::axis(100.0 / 199.0, r.elapsed_ms));
}

fn svgs_with_role(html: &str) -> usize {
    tags(html, "svg")
        .into_iter()
        .filter(|s| s.contains("role=\"img\""))
        .count()
}

#[test]
fn ac22_d_footnote_with_connect_and_tls() {
    let html = spike_html();
    assert!(html.contains(&msg(&en(), "report-load-footnote")));
    let text = visible(&html);
    assert!(text.contains("1.5") && text.contains("3.2"), "{text}");
}

#[test]
fn ac22_e_thresholds_errors_and_warnings() {
    let html = spike_html();
    let text = visible(&html);
    for s in [
        "310",
        "http.connect",
        "40",
        "assert.mismatch",
        "8",
        "api.example.com",
    ] {
        assert!(text.contains(s), "missing {s}");
    }
    assert!(html.contains(&said(&en(), &spike().warnings[0])));
}

#[test]
fn ac22_f_empty_load() {
    let t = en();
    let html = report::load_html(&empty(), &t);
    assert!(tags(&html, "polyline").is_empty());
    assert!(html.contains(&msg(&t, "report-load-empty")));
    assert!(html.contains(&msg(&t, "report-cancelled")));
}

#[test]
fn ac23_a_translator_lang() {
    assert_eq!(Translator::new("vi-VN").lang(), "vi");
    assert_eq!(Translator::new("vi").lang(), "vi");
    assert_eq!(Translator::new("xx").lang(), "en");
}

fn report_ftl(lang: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("report.ftl")
}

/// `(id, value)` of each message, continuation lines joined by a space.
fn messages(lang: &str) -> Vec<(String, String)> {
    let text = fs::read_to_string(report_ftl(lang)).unwrap();
    let mut out: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(last) = out.last_mut()
                && !line.trim_start().starts_with('.')
            {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once('=')
            && !line.starts_with('#')
        {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

/// Literal text of a Fluent value, split where placeables were.
fn fragments(value: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (vec![], String::new(), 0);
    for c in value.chars() {
        match c {
            '{' => {
                depth += 1;
                out.push(std::mem::take(&mut cur));
            }
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => cur.push(c),
            _ => {}
        }
    }
    out.push(cur);
    out.into_iter().map(|f| f.trim().to_string()).collect()
}

#[test]
fn ac23_b_vietnamese_pages_show_no_english_label() {
    let vi = Translator::new("vi");
    let pages = [
        report::run_html(&shop(), &vi),
        report::load_html(&spike(), &vi),
    ];
    let vi_values = messages("vi");
    let en_values = messages("en");
    assert!(!en_values.is_empty());
    for page in &pages {
        assert!(page.contains("<html lang=\"vi\">"));
        let mut text = visible(page);
        for user in USER_TEXT {
            text = text.replace(user, " ");
        }
        for (id, en_value) in &en_values {
            let vi_value = vi_values
                .iter()
                .find(|(k, _)| k == id)
                .map(|(_, v)| fragments(v).join(" "))
                .unwrap_or_default();
            if fragments(en_value).join(" ") == vi_value {
                continue;
            }
            for f in fragments(en_value) {
                let wordy = f.chars().filter(|c| c.is_alphabetic()).count() >= 4;
                if wordy && !vi_value.contains(&f) {
                    assert!(!text.contains(&f), "{id}: English {f:?} in the vi page");
                }
            }
        }
    }
}

#[test]
fn ac23_c_report_keys_match_and_are_prefixed() {
    let ids = |lang| {
        let mut v: Vec<String> = messages(lang).into_iter().map(|(k, _)| k).collect();
        v.sort();
        v
    };
    let (en_ids, vi_ids) = (ids("en"), ids("vi"));
    assert_eq!(en_ids, vi_ids);
    assert!(
        en_ids.iter().all(|k| k.starts_with("report-")),
        "{en_ids:?}"
    );
    for key in [
        "report-run-title",
        "report-run-empty",
        "report-load-title",
        "report-load-empty",
        "report-load-footnote",
        "report-load-chart-latency",
        "report-load-chart-throughput",
        "report-load-chart-errors",
        "report-cancelled",
        "report-error",
        "report-thresholds",
        "report-warnings",
        "report-errors-by-code",
    ] {
        assert!(en_ids.iter().any(|k| k == key), "en/report.ftl lacks {key}");
    }
}
