//! `report::run_html` and `report::load_html`: self-contained pages in the reader's language.
//! Clause tests are named after their clause (`acNN_x_…`); fixtures in `support/load_report.rs`.

use std::collections::BTreeSet;

use sendrook_engine::chart;
use sendrook_i18n::Translator;
use sendrook_model::Diagnostic;
use sendrook_model::ReportKind;
use sendrook_report as report;

use crate::support::load_report::{
    connect_error, empty, esc, ftl, label, remote_target, shop, spike, svg, visible,
};

const CSP: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">"#;

fn en() -> Translator {
    Translator::new("en")
}

/// AC-20.a/b: the frame every page shares.
fn assert_frame(html: &str, lang: &str) {
    assert!(html.starts_with("<!doctype html>"), "{html:.80}");
    assert!(html.contains(&format!("<html lang=\"{lang}\">")));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    assert!(html.contains(CSP));
    assert_eq!(html.matches("<style").count(), 1);
    let style = &html[html.find("<style").unwrap()..html.find("</style>").unwrap()];
    assert!(style.contains("prefers-color-scheme: dark"));
    for banned in [
        "<script",
        "<link",
        "<img",
        "<iframe",
        "src=",
        "href=",
        "url(",
        "http-equiv=\"refresh\"",
    ] {
        assert!(!html.contains(banned), "found {banned}");
    }
}

#[test]
fn ac20_a_b_run_page_is_a_self_contained_frame() {
    assert_frame(&report::run_html(&shop(), &en()), "en");
}

#[test]
fn ac20_c_title_summary_time_and_charts() {
    let (t, html) = (en(), report::run_html(&shop(), &en()));
    let title = &html[html.find("<title>").unwrap()..html.find("</title>").unwrap()];
    assert!(title.contains("Shop API"), "{title}");
    let text = visible(&html);
    let words: BTreeSet<&str> = text.split_whitespace().collect();
    // requests 6; passed, failed, errors, tests_passed, tests_failed 2 each.
    for n in ["6", "2"] {
        assert!(words.contains(n), "total {n} missing");
    }
    assert!(html.contains("2026-12-13T10:00:00Z"));
    assert_eq!(html.matches("<svg role=\"img\"").count(), 2);
    svg(&html, &label(&t, "report-run-chart-results"));
    let latency = svg(&html, &label(&t, "report-run-chart-latency"));
    let bars = latency
        .split("<rect")
        .skip(1)
        .filter(|r| r[..r.find('>').unwrap()].contains("data-item"));
    assert_eq!(bars.count(), 6, "one bar per sent item, `Down` included");
}

#[test]
fn ac20_d_one_details_per_iteration_with_its_data() {
    let html = report::run_html(&shop(), &en());
    assert_eq!(html.matches("<details").count(), 2);
    assert!(html.contains("customer = acme"));
    assert!(html.contains("customer = globex"));
}

#[test]
fn ac20_e_items_show_method_name_url_status_error_ms_and_tests() {
    let (t, html) = (en(), report::run_html(&shop(), &en()));
    let text = visible(&html);
    for want in [
        "GET",
        "Get order",
        "{{baseUrl}}/orders/1",
        "{{baseUrl}}/orders/5?token=***",
        "{{baseUrl}}/down",
        "200",
        "404",
        "12.0",
        "9.0",
        "1/1",
        "0/1",
        "Status == 200",
        "expected 200, got 404",
    ] {
        assert!(text.contains(want), "missing {want}");
    }
    assert!(text.contains(&esc(&t.diagnostic(&connect_error()))));
}

#[test]
fn ac20_f_masked_values_stay_masked() {
    let html = report::run_html(&shop(), &en());
    assert!(html.contains("token=***"));
    for (at, _) in html.match_indices("token=") {
        assert!(html[at + 6..].starts_with("***"), "{}", &html[at..at + 12]);
    }
    for (at, _) in html.match_indices("Authorization") {
        let rest = &html[at..html.len().min(at + 80)];
        assert!(rest.contains("***"), "{rest}");
    }
}

#[test]
fn ac20_g_error_banner_and_empty_run() {
    let t = en();
    let mut r = shop();
    let e = Diagnostic::new("run.folder_not_found", "no folder").arg("name", "Nope");
    r.error = Some(e.clone());
    assert!(visible(&report::run_html(&r, &t)).contains(&esc(&t.diagnostic(&e))));
    r.error = None;
    r.iterations.clear();
    let html = report::run_html(&r, &t);
    assert!(visible(&html).contains(&label(&t, "report-run-empty")));
    assert!(!html.contains("<details"));
}

#[test]
fn ac21_a_user_text_is_escaped() {
    let html = report::run_html(&shop(), &en());
    assert!(html.contains("Bad &lt;b&gt;&amp;&quot;&apos;x"));
    assert!(!html.contains("<b>&"));
}

#[test]
fn ac21_b_control_characters_are_dropped_tab_and_newline_kept() {
    let mut r = shop();
    r.iterations[0].items[0].name = "t\u{1}a\u{1b}b\tc\nd".into();
    let html = report::run_html(&r, &en());
    assert!(html.contains("tab\tc\nd"));
    assert!(!html.contains(['\u{1}', '\u{1b}']));
}

#[test]
fn ac21_c_target_name_cannot_close_the_style_block() {
    let mut r = shop();
    r.target.name = "</style><script>alert(1)</script>".into();
    let html = report::run_html(&r, &en());
    assert_eq!(html.matches("</style>").count(), 1);
    assert!(!html.contains("<script"));
}

#[test]
fn ac21_d_environment_name_cannot_open_an_attribute() {
    let mut r = spike();
    r.environment = Some("\" onload=\"x".into());
    let html = report::load_html(&r, &en());
    assert!(html.contains("&quot; onload=&quot;x"));
    assert!(!html.contains("onload=\"x"));
}

#[test]
fn ac22_a_load_page_is_a_self_contained_frame() {
    assert_frame(&report::load_html(&spike(), &en()), "en");
}

#[test]
fn ac22_b_config_line_and_cards() {
    let text = visible(&report::load_html(&spike(), &en()));
    for want in [
        "50", "200", "30s", "45.6", "310.0", "420.3", "199.6", "req/s", "0.2", "%",
    ] {
        assert!(text.contains(want), "missing {want}");
    }
    assert!(text.contains("2:00") || text.contains("2m"), "duration");
}

/// `v` as a word of the chart's text: plain (`125`) or with one decimal (`125.0`).
fn has_tick(chart: &str, v: f64) -> bool {
    let text = visible(chart);
    let (plain, one) = (format!("{v}"), format!("{v:.1}"));
    text.split_whitespace().any(|w| w == plain || w == one)
}

#[test]
fn ac22_c_three_charts_on_their_axes() {
    let (t, r) = (en(), spike());
    let html = report::load_html(&r, &t);
    assert_eq!(html.matches("<svg role=\"img\"").count(), 3);
    let latency = svg(&html, &label(&t, "report-load-chart-latency"));
    assert_eq!(latency.matches("<polyline").count(), 3);
    assert!(
        r.axis.y_ticks.iter().all(|&v| has_tick(latency, v)),
        "{latency}"
    );
    assert!(r.axis.x_ticks.iter().all(|x| latency.contains(&x.label)));
    assert!(latency.contains("2:00"));
    let rps = r
        .buckets
        .iter()
        .map(|b| b.requests as f64 * 1000.0 / b.width_ms as f64)
        .fold(0.0, f64::max);
    let err = r
        .buckets
        .iter()
        .map(|b| b.errors as f64 * 100.0 / b.requests as f64)
        .fold(0.0, f64::max);
    for (key, max) in [
        ("report-load-chart-throughput", rps),
        ("report-load-chart-errors", err),
    ] {
        let chart = svg(&html, &label(&t, key));
        assert_eq!(chart.matches("<polyline").count(), 1, "{key}");
        let axis = chart::axis(max, r.elapsed_ms);
        assert!(
            axis.y_ticks.iter().all(|&v| has_tick(chart, v)),
            "{key}: {chart}"
        );
    }
}

#[test]
fn ac22_c_sub_millisecond_axis_labels_have_no_float_noise() {
    let t = en();
    let mut r = spike();
    for b in &mut r.buckets {
        (b.p50_us, b.p95_us, b.p99_us) = (80, 150, 200);
    }
    (r.totals.p50_us, r.totals.p95_us, r.totals.p99_us) = (80, 150, 200);
    r.axis = chart::axis(0.2, r.elapsed_ms);
    let html = report::load_html(&r, &t);
    let latency = svg(&html, &label(&t, "report-load-chart-latency"));
    let words: Vec<String> = visible(latency)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    for want in ["0", "0.05", "0.1", "0.15", "0.2"] {
        assert!(words.iter().any(|w| w == want), "missing {want}: {words:?}");
    }
    assert!(!latency.contains("0000000"), "float noise: {latency}");
}

#[test]
fn ac22_d_footnote_with_connect_and_tls() {
    let text = visible(&report::load_html(&spike(), &en()));
    let (_, footnote) = ftl("en")
        .into_iter()
        .find(|(k, _)| k == "report-load-footnote")
        .unwrap();
    let lead = footnote.split('{').next().unwrap().trim();
    assert!(!lead.is_empty() && text.contains(&esc(lead)), "{lead}");
    assert!(text.contains("12.5") && text.contains("8.2"));
}

#[test]
fn ac22_e_thresholds_errors_and_warnings() {
    let t = en();
    let text = visible(&report::load_html(&spike(), &t));
    for key in [
        "report-thresholds",
        "report-errors-by-code",
        "report-warnings",
    ] {
        assert!(text.contains(&label(&t, key)), "{key}");
    }
    assert!(text.contains("310"));
    for (code, n) in [("http.connect", "40"), ("assert.mismatch", "8")] {
        let at = text.find(code).unwrap_or_else(|| panic!("no {code}"));
        assert!(
            text[at..].chars().take(80).collect::<String>().contains(n),
            "{code}"
        );
    }
    assert!(text.contains(&esc(&t.diagnostic(&remote_target()))));
    assert!(text.contains("api.example.com"));
}

#[test]
fn ac22_f_empty_load_has_no_lines_and_a_cancelled_banner() {
    let t = en();
    let html = report::load_html(&empty(), &t);
    assert!(!html.contains("<polyline"));
    let text = visible(&html);
    assert!(text.contains(&label(&t, "report-load-empty")));
    assert!(text.contains(&label(&t, "report-cancelled")));
}

#[test]
fn ac23_b_vietnamese_pages_carry_no_english_label() {
    let vi = Translator::new("vi");
    let en_labels: Vec<(String, String)> = ftl("en");
    let vi_labels: Vec<(String, String)> = ftl("vi");
    let differing: Vec<&String> = en_labels
        .iter()
        .filter(|(k, v)| {
            !v.is_empty() && !v.contains('{') && vi_labels.iter().any(|(vk, vv)| vk == k && vv != v)
        })
        .map(|(_, v)| v)
        .collect();
    assert!(differing.len() >= 5, "{differing:?}");
    for html in [
        report::run_html(&shop(), &vi),
        report::load_html(&spike(), &vi),
    ] {
        assert!(html.contains("<html lang=\"vi\">"));
        let text = visible(&html);
        for v in &differing {
            assert!(
                !text.contains(&esc(v)),
                "English label {v:?} in the vi page"
            );
        }
    }
}

#[test]
fn ac23_c_report_ftl_keys_match_and_are_report_prefixed() {
    let keys = |lang| {
        ftl(lang)
            .into_iter()
            .map(|(k, _)| k)
            .collect::<BTreeSet<_>>()
    };
    let (en_keys, vi_keys) = (keys("en"), keys("vi"));
    assert_eq!(en_keys, vi_keys);
    assert!(
        en_keys.iter().all(|k| k.starts_with("report-")),
        "{en_keys:?}"
    );
    for k in [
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
        assert!(en_keys.contains(k), "missing {k}");
    }
}

#[test]
fn ac19_b_write_run_report_html_is_run_html_others_unchanged() {
    let (dir, t, r) = (tempfile::tempdir().unwrap(), en(), shop());
    let write = |kind, name: &str| {
        let p = dir.path().join(name);
        report::write_run_report(&r, kind, &p, &t).unwrap();
        std::fs::read_to_string(p).unwrap()
    };
    let html = write(ReportKind::Html, "r.html");
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<html lang=\"en\">"));
    assert_eq!(html, report::run_html(&r, &t));
    assert_eq!(write(ReportKind::Junit, "r.xml"), report::run_junit(&r));
    assert_eq!(
        write(ReportKind::Json, "r.json"),
        format!("{}\n", report::run_json(&r))
    );
}
