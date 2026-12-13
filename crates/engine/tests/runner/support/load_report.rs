//! The report literals of the renderer tests, from the shared `support::reports` (run
//! `shop`, load tests `spike` and `empty`), plus helpers that read `report.ftl` and the
//! visible text of a page.

use std::collections::BTreeMap;
use std::path::Path;

use sendrook_i18n::Translator;
use sendrook_model::{Diagnostic, LoadReport};

pub use super::reports::{SHOP_STARTED_MS as STARTED, empty, shop};

/// `http.connect` of the `Down` item of `shop`.
pub fn connect_error() -> Diagnostic {
    let down = &shop().iterations[0].items[2];
    down.error.clone().expect("Down has an error")
}

/// `load.remote_target` of `spike`.
pub fn remote_target() -> Diagnostic {
    spike().warnings[0].clone()
}

/// The shared `spike` with the latencies the renderer tests read back: p50 45.6 ms, p99
/// 420.3 ms, connect 12.5 ms, TLS 8.2 ms.
pub fn spike() -> LoadReport {
    let mut r = super::reports::spike();
    (r.totals.p50_us, r.totals.p99_us) = (45_600, 420_300);
    (r.connect_p50_us, r.tls_p50_us) = (12_500, 8_200);
    r
}

/// `text` with `& < > " '` as the HTML entities the renderer writes.
pub fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Message `key` without args, escaped as in the page.
pub fn label(t: &Translator, key: &str) -> String {
    esc(&t.message(key, &BTreeMap::new()))
}

/// The page without its `<style>` block and without any tag.
pub fn visible(html: &str) -> String {
    let mut text = html.to_owned();
    if let (Some(a), Some(b)) = (text.find("<style"), text.find("</style>")) {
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
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// The `<svg …>…</svg>` element whose opening tag carries `aria-label="<aria>"`.
pub fn svg<'a>(html: &'a str, aria: &str) -> &'a str {
    let needle = format!("aria-label=\"{aria}\"");
    let at = html
        .find(&needle)
        .unwrap_or_else(|| panic!("no svg {aria}"));
    let start = html[..at].rfind("<svg").expect("svg start");
    let end = at + html[at..].find("</svg>").expect("svg end");
    &html[start..end]
}

/// `(key, value)` of every message of `locales/<lang>/report.ftl`, value as written.
pub fn ftl(lang: &str) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("report.ftl");
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    source
        .lines()
        .filter(|l| !l.starts_with(['#', ' ', '\t', '.']) && !l.trim().is_empty())
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}
