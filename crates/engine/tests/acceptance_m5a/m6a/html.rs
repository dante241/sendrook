//! `report::run_html` of `shop`: the self-contained frame and content (AC-20.a–g) and
//! escaping of user strings (AC-21.a–d). Helpers here read tags and Fluent text.

use std::collections::BTreeMap;

use sendrook_engine::i18n::Translator;
use sendrook_model::Diagnostic;
use sendrook_report as report;

use super::support::*;

pub const CSP: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">"#;
pub const FORBIDDEN: [&str; 8] = [
    "<script",
    "<link",
    "<img",
    "<iframe",
    "src=",
    "href=",
    "url(",
    "http-equiv=\"refresh\"",
];

/// `s` with `& < > " '` as the report's entities.
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// `s` without Fluent's bidi isolation marks.
pub fn plain(s: &str) -> String {
    s.replace(['\u{2068}', '\u{2069}'], "")
}

/// Escaped text of message `id` up to its first placeable.
pub fn msg(t: &Translator, id: &str) -> String {
    let text = plain(&t.message(id, &BTreeMap::new()));
    let head = text.split('{').next().unwrap_or("").trim();
    assert!(
        !head.is_empty() && head != id,
        "{} has no text for {id}",
        t.lang()
    );
    esc(head)
}

/// Escaped translated sentence of a diagnostic.
pub fn said(t: &Translator, d: &Diagnostic) -> String {
    esc(&plain(&t.diagnostic(d)))
}

/// Every `<name …>` open tag.
pub fn tags<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name}");
    html.match_indices(&open)
        .filter(|(i, _)| {
            html[i + open.len()..]
                .chars()
                .next()
                .is_some_and(|c| c == '>' || c.is_whitespace() || c == '/')
        })
        .map(|(i, _)| &html[i..i + html[i..].find('>').unwrap() + 1])
        .collect()
}

/// Value of attribute `name` in an open tag.
pub fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    Some(tag[at..at + tag[at..].find('"')?].to_string())
}

/// Every `<svg …>…</svg>` block.
pub fn svgs(html: &str) -> Vec<&str> {
    html.match_indices("<svg")
        .map(|(i, _)| &html[i..i + html[i..].find("</svg>").map_or(html.len() - i, |e| e + 6)])
        .collect()
}

/// The `role="img"` chart whose `aria-label` starts with message `id`.
pub fn chart<'a>(html: &'a str, t: &Translator, id: &str) -> &'a str {
    let head = msg(t, id);
    svgs(html)
        .into_iter()
        .find(|s| {
            let open = tags(s, "svg")[0];
            attr(open, "role").as_deref() == Some("img")
                && attr(open, "aria-label").is_some_and(|l| l.starts_with(&head))
        })
        .unwrap_or_else(|| panic!("no chart labelled {head}"))
}

/// Text a reader sees: no `<style>` block, no tags, entities decoded.
pub fn visible(html: &str) -> String {
    let mut text = html.to_string();
    while let (Some(a), Some(b)) = (text.find("<style"), text.find("</style>")) {
        if b < a {
            break;
        }
        text.replace_range(a..b + "</style>".len(), " ");
    }
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The frame every report page has (AC-20.a, b).
#[track_caller]
pub fn assert_frame(html: &str, lang: &str) {
    assert!(
        html.starts_with("<!doctype html>"),
        "{}",
        &html[..html.len().min(80)]
    );
    assert!(html.contains(&format!("<html lang=\"{lang}\">")));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    assert!(html.contains(CSP));
    let style = &html[html.find("<style").expect("<style>")..html.find("</style>").unwrap()];
    assert!(style.contains("prefers-color-scheme: dark"));
    let lower = html.to_lowercase();
    for bad in FORBIDDEN {
        assert!(!lower.contains(bad), "report contains {bad}");
    }
}

fn en() -> Translator {
    Translator::new("en")
}

fn shop_html() -> String {
    report::run_html(&shop(), &en())
}

#[test]
fn ac20_a_frame() {
    assert_frame(&shop_html(), "en");
}

#[test]
fn ac20_b_self_contained() {
    let lower = shop_html().to_lowercase();
    for bad in FORBIDDEN {
        assert!(!lower.contains(bad), "{bad}");
    }
}

#[test]
fn ac20_c_title_summary_time_and_charts() {
    let html = shop_html();
    let heading = |open: &str, close: &str| {
        let a = html.find(open)?;
        Some(html[a..a + html[a..].find(close)?].to_string())
    };
    let titled = [heading("<title", "</title>"), heading("<h1", "</h1>")]
        .into_iter()
        .flatten()
        .any(|t| t.contains("Shop API"));
    assert!(titled, "no <title> / <h1> with the target name");
    let text = visible(&html);
    for n in ["6", "2"] {
        assert!(text.contains(n));
    }
    assert!(text.contains("2026-12-13T10:00:00Z"));
    let results = chart(&html, &en(), "report-run-chart-results");
    assert!(!results.is_empty());
    let latency = chart(&html, &en(), "report-run-chart-latency");
    let bars = tags(latency, "rect")
        .into_iter()
        .filter(|r| r.contains("data-item"))
        .count();
    assert_eq!(bars, 6, "{latency}");
}

#[test]
fn ac20_d_one_details_per_iteration() {
    let html = shop_html();
    assert_eq!(tags(&html, "details").len(), 2);
    assert!(html.contains("customer = acme"));
    assert!(html.contains("customer = globex"));
}

#[test]
fn ac20_e_items_and_failed_tests() {
    let html = shop_html();
    let t = en();
    for s in [
        "GET",
        "Get order",
        "{{baseUrl}}/orders/5?token=***",
        "404",
        "12.0",
        "9.0",
    ] {
        assert!(html.contains(s), "missing {s}");
    }
    let down = Diagnostic::new("http.connect", "connection refused");
    assert!(
        html.contains(&said(&t, &down)),
        "no translated http.connect"
    );
    assert!(html.contains("1/1") && html.contains("0/1"));
    assert!(html.contains("Status == 200"));
    assert!(html.contains(FAIL_ERROR));
}

#[test]
fn ac20_f_nothing_beyond_the_json() {
    let html = shop_html();
    assert!(html.contains("token=***"));
    if html.contains("Authorization") {
        assert!(html.contains("***"));
    }
    assert!(!html.contains(SECRET));
    assert!(!html.contains("shop.example/orders/5?token=s"));
}

#[test]
fn ac20_g_error_banner_and_empty_run() {
    let t = en();
    let d = Diagnostic::new("secret.locked", "the secret store is locked");
    let mut r = shop();
    r.error = Some(d.clone());
    assert!(report::run_html(&r, &t).contains(&said(&t, &d)));
    let html = report::run_html(&shop_empty(), &t);
    assert!(html.contains(&msg(&t, "report-run-empty")));
    assert!(tags(&html, "details").is_empty());
}

#[test]
fn ac21_a_user_text_is_escaped() {
    let html = shop_html();
    assert!(html.contains("Bad &lt;b&gt;&amp;&quot;&apos;x"));
    assert!(!html.contains("<b>&"));
}

#[test]
fn ac21_b_control_characters_dropped() {
    let mut r = shop();
    r.target.name = "a\u{1}b\u{1b}c\td\ne".into();
    let html = report::run_html(&r, &en());
    assert!(!html.contains('\u{1}') && !html.contains('\u{1b}'));
    assert!(html.contains("abc\td\ne"));
}

#[test]
fn ac21_c_name_cannot_break_style() {
    let mut r = shop();
    r.target.name = "</style><script>alert(1)</script>".into();
    let html = report::run_html(&r, &en());
    assert_eq!(html.matches("</style>").count(), 1);
    assert!(!html.to_lowercase().contains("<script"));
}

#[test]
fn ac21_d_load_environment_cannot_open_an_attribute() {
    let mut r = spike();
    r.environment = Some("\" onload=\"x".into());
    let html = report::load_html(&r, &en());
    assert!(!html.contains("onload=\"x"));
}
