//! `bash action/summary.sh <report.json>` on `run_json(&shop)`: the Markdown appended to
//! `$GITHUB_STEP_SUMMARY` (stdout when unset), and the no-report / run-error lines.
//! `shop` is the report literal of the engine acceptance suite, compiled from its file.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use sendrook_engine::report::run_json;
use sendrook_model::{Diagnostic, RunReport};

use super::root;
use crate::support::{stderr, stdout};

#[path = "../../../../engine/tests/acceptance_m5a/m6a/reports.rs"]
mod reports;

use reports::shop;

const PRIOR: &str = "earlier step\n";

/// Runs the script on `report` (a path) with the summary file `summary` (or none).
fn summarize(report: &Path, summary: Option<&Path>) -> Output {
    let mut cmd = Command::new("bash");
    cmd.current_dir(root())
        .arg("action/summary.sh")
        .arg(report)
        .env_remove("GITHUB_STEP_SUMMARY");
    if let Some(s) = summary {
        fs::write(s, PRIOR).unwrap();
        cmd.env("GITHUB_STEP_SUMMARY", s);
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    out
}

/// The summary written for `report`, without the line that was already in the file.
fn summary_of(report: &RunReport) -> String {
    let dir = tempfile::tempdir().unwrap();
    let (json, md) = (
        dir.path().join("report.json"),
        dir.path().join("summary.md"),
    );
    fs::write(&json, run_json(report).to_string()).unwrap();
    summarize(&json, Some(&md));
    let all = fs::read_to_string(&md).unwrap();
    all.strip_prefix(PRIOR)
        .unwrap_or_else(|| panic!("not appended: {all}"))
        .to_string()
}

fn failed_section(md: &str) -> Vec<&str> {
    md.lines()
        .skip_while(|l| l.trim() != "### Failed")
        .skip(1)
        .filter(|l| l.starts_with("- "))
        .collect()
}

#[test]
fn ac27_a_title_and_totals_row() {
    let md = summary_of(&shop());
    assert!(
        md.lines().any(|l| l.trim() == "## Sendrook run: Shop API"),
        "{md}"
    );
    let row = md
        .lines()
        .find(|l| l.starts_with("| 6 | 2 | 2 | 2 | 2 | 2 |"))
        .unwrap_or_else(|| panic!("no totals row: {md}"));
    let duration = row["| 6 | 2 | 2 | 2 | 2 | 2 |".len()..]
        .trim()
        .trim_end_matches('|');
    assert!(!duration.trim().is_empty(), "no duration cell: {row}");
}

#[test]
fn ac27_b_failed_items_in_report_order() {
    let md = summary_of(&shop());
    let bad = r#"- Bad <b>&"'x: Status == 200"#;
    let down = "- Down: http.connect";
    assert_eq!(failed_section(&md), [bad, down, bad, down], "{md}");
}

#[test]
fn ac27_b_pipe_in_name_is_escaped() {
    let mut report = shop();
    report.iterations[0].items[1].name = "Bad | x".into();
    let md = summary_of(&report);
    assert_eq!(failed_section(&md)[0], r"- Bad \| x: Status == 200", "{md}");
}

#[test]
fn ac27_b_newline_link_and_code_in_name_stay_on_one_inert_line() {
    let mut report = shop();
    report.iterations[0].items[1].name = "Bad\r\n<img> [x](y) `c`".into();
    let md = summary_of(&report);
    assert_eq!(
        failed_section(&md)[0],
        r"- Bad <img> \[x](y) \`c\`: Status == 200",
        "{md}"
    );
}

#[test]
fn ac27_c_missing_or_broken_report_says_no_report() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.json");
    fs::write(&broken, "{not json").unwrap();
    for report in [dir.path().join("missing.json"), broken] {
        let md = dir.path().join("summary.md");
        summarize(&report, Some(&md));
        let line = format!("> Sendrook: no report ({})", report.display());
        let all = fs::read_to_string(&md).unwrap();
        assert!(all.lines().any(|l| l.trim() == line), "{all}");
    }
}

#[test]
fn ac27_c_run_error_line() {
    let mut report = shop();
    report.error = Some(Diagnostic::new("data.parse", "bad row"));
    let md = summary_of(&report);
    assert!(
        md.lines().any(|l| l.trim() == "> Error: data.parse"),
        "{md}"
    );
}

#[test]
fn ac27_c_unset_summary_prints_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let json = dir.path().join("report.json");
    fs::write(&json, run_json(&shop()).to_string()).unwrap();
    let out = summarize(&json, None);
    let text = stdout(&out);
    assert!(
        text.lines()
            .any(|l| l.trim() == "## Sendrook run: Shop API"),
        "{text}"
    );
}
