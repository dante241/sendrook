//! JUnit and JSON reports (AC-18.a–g, AC-19.a, AC-19.g).

use std::path::{Path, PathBuf};

use sendrook_model::ReportKind;
use sendrook_model::{RunOptions, RunReport};
use sendrook_report as report;

use super::support::*;

async fn broken_junit(s: &Shop) -> (RunReport, String) {
    let r = s.report(item(s.ids.broken), RunOptions::default()).await;
    let xml = report::run_junit(&r);
    (r, xml)
}

/// The start tag beginning at the first `start` (up to its `>`).
fn tag<'a>(xml: &'a str, start: &str) -> &'a str {
    let at = xml
        .find(start)
        .unwrap_or_else(|| panic!("no {start} in:\n{xml}"));
    let end = xml[at..].find('>').unwrap() + at;
    &xml[at..=end]
}

/// The text of the element opened by the first `start`, up to the next `<testsuite ` or
/// the end of the document.
fn suite<'a>(xml: &'a str, start: &str) -> &'a str {
    let at = xml
        .find(start)
        .unwrap_or_else(|| panic!("no {start} in:\n{xml}"));
    let rest = &xml[at + start.len()..];
    let end = rest.find("<testsuite ").unwrap_or(rest.len());
    &xml[at..at + start.len() + end]
}

#[tokio::test]
async fn ac18_a_declaration_and_root_counts() {
    let s = shop().await;
    let (_, xml) = broken_junit(&s).await;
    assert_eq!(
        xml.lines().next(),
        Some(r#"<?xml version="1.0" encoding="UTF-8"?>"#)
    );
    let root = tag(&xml, "<testsuites ");
    for attr in [
        r#"name="Broken""#,
        r#"tests="7""#,
        r#"failures="1""#,
        r#"errors="4""#,
    ] {
        assert!(root.contains(attr), "{attr} not in {root}");
    }
}

#[tokio::test]
async fn ac18_b_one_suite_per_item_in_order() {
    let s = shop().await;
    let (_, xml) = broken_junit(&s).await;
    let suites: Vec<&str> = xml
        .match_indices("<testsuite ")
        .map(|(at, _)| tag(&xml[at..], "<testsuite "))
        .collect();
    let names: Vec<String> = ["Missing", "Down", "Throws", "Late", "Ping", "Needs prompt"]
        .iter()
        .map(|n| format!(r#"name="Broken / {n}""#))
        .collect();
    assert_eq!(suites.len(), 6, "{xml}");
    for (suite, name) in suites.iter().zip(&names) {
        assert!(suite.contains(name.as_str()), "{name} not in {suite}");
        assert!(suite.contains(r#"iteration="0""#), "{suite}");
    }
}

#[tokio::test]
async fn ac18_c_failed_test_is_a_failure() {
    let s = shop().await;
    let (_, xml) = broken_junit(&s).await;
    let missing = suite(&xml, r#"<testsuite name="Broken / Missing""#);
    assert!(
        missing.contains(r#"<testcase name="found" classname="Broken / Missing""#),
        "{missing}"
    );
    assert!(
        missing.contains(r#"<failure message="expected response to have status code 200 but got 404" type="AssertionError"/>"#),
        "{missing}"
    );
}

#[tokio::test]
async fn ac18_d_item_error_is_an_error_testcase() {
    let s = shop().await;
    let (_, xml) = broken_junit(&s).await;
    let down = suite(&xml, r#"<testsuite name="Broken / Down""#);
    assert!(down.contains(r#"<testcase name="Down""#), "{down}");
    let error = tag(down, "<error ");
    assert!(error.contains(r#"type="http."#), "{error}");
    let late = suite(&xml, r#"<testsuite name="Broken / Late""#);
    assert_eq!(late.matches("<testcase ").count(), 2, "{late}");
    assert!(late.contains(r#"<testcase name="first""#), "{late}");
    assert!(!late.contains("<failure"), "{late}");
    assert!(
        tag(late, "<error ").contains(r#"type="script.error""#),
        "{late}"
    );
}

#[tokio::test]
async fn ac18_e_escaping_and_control_characters() {
    let s = shop().await;
    let (mut r, xml) = broken_junit(&s).await;
    assert!(
        xml.contains(r#"name="ping &lt; ok &amp; &quot;fast&quot;""#),
        "{xml}"
    );
    r.iterations[0].items[0].tests[0].error = Some("bad\u{1}it's".into());
    let xml = report::run_junit(&r);
    assert!(xml.contains("badit&apos;s"), "{xml}");
    assert!(!xml.contains('\u{1}'));
}

#[tokio::test]
async fn ac18_f_time_has_three_decimals() {
    let s = shop().await;
    let (_, xml) = broken_junit(&s).await;
    let times: Vec<&str> = xml
        .split(r#" time=""#)
        .skip(1)
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect();
    assert!(!times.is_empty());
    for t in times {
        let (secs, frac) = t.split_once('.').unwrap_or_else(|| panic!("time {t}"));
        assert!(
            !secs.is_empty() && secs.bytes().all(|b| b.is_ascii_digit()),
            "time {t}"
        );
        assert!(
            frac.len() == 3 && frac.bytes().all(|b| b.is_ascii_digit()),
            "time {t}"
        );
    }
}

#[tokio::test]
async fn ac18_g_item_without_tests_has_no_testcase() {
    let s = shop().await;
    let r = s.report(item(s.ids.shop), RunOptions::default()).await;
    let xml = report::run_junit(&r);
    assert_eq!(xml.matches("<testsuite ").count(), 4);
    let root = tag(&xml, "<testsuites ");
    assert!(
        root.contains(r#"failures="0""#) && root.contains(r#"errors="0""#),
        "{root}"
    );
    let stats = suite(&xml, r#"<testsuite name="Shop / Admin / Stats""#);
    assert!(
        tag(stats, "<testsuite ").contains(r#"tests="0""#),
        "{stats}"
    );
    assert!(!stats.contains("<testcase"), "{stats}");
}

#[tokio::test]
async fn ac19_a_run_json_starts_with_the_schema() {
    let s = shop().await;
    let r = s.report(item(s.ids.ping), RunOptions::default()).await;
    let v = report::run_json(&r);
    let got: Vec<(String, serde_json::Value)> = v
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut want = vec![("schema".to_string(), serde_json::json!("sendrook.run/1"))];
    want.extend(
        serde_json::to_value(&r)
            .unwrap()
            .as_object()
            .unwrap()
            .clone(),
    );
    assert_eq!(got, want);
    assert_eq!(report::RUN_SCHEMA, "sendrook.run/1");
}

#[test]
fn ac19_g_default_report_path() {
    let at = 1_797_089_405_000; // 2026-12-12T15:30:05Z
    let path = |name: &str, kind| report::default_report_path(Path::new("dir"), name, at, kind);
    assert_eq!(
        path("Shop API", ReportKind::Junit),
        PathBuf::from("dir/shop-api-20261212-153005.xml")
    );
    assert_eq!(
        path("!!!", ReportKind::Junit),
        PathBuf::from("dir/run-20261212-153005.xml")
    );
    assert_eq!(
        path("Shop API", ReportKind::Json),
        PathBuf::from("dir/shop-api-20261212-153005.json")
    );
}
