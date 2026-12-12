//! Self-contained HTML reports of runs and load tests, labelled in the reader's language.

use sendrook_i18n::Translator;
use sendrook_model::{LoadReport, RunReport};

/// `report` as one HTML page.
pub fn run_html(_report: &RunReport, _t: &Translator) -> String {
    String::new()
}

/// `report` as one HTML page with its charts.
pub fn load_html(_report: &LoadReport, _t: &Translator) -> String {
    String::new()
}
