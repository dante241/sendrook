//! `report::run_junit`: one `<testsuite>` per sent item, one `<testcase>` per test, an
//! extra error testcase per failed item, escaped values and times in seconds.

use sendrook_report as report;

use crate::support::report::{broken, item, report, shop, test};

/// The opening tags named `tag` (`<tag ` … `>`), in order.
fn tags<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag} ");
    xml.match_indices(&open)
        .map(|(at, _)| {
            let rest = &xml[at..];
            &rest[..=rest.find('>').expect("tag closed")]
        })
        .collect()
}

/// The text from `<testsuite name="<name>"` to its `</testsuite>`.
fn suite<'a>(xml: &'a str, name: &str) -> &'a str {
    let start = xml
        .find(&format!(r#"<testsuite name="{name}""#))
        .unwrap_or_else(|| panic!("no suite {name} in\n{xml}"));
    let rest = &xml[start..];
    &rest[..rest.find("</testsuite>").expect("suite closed")]
}

#[test]
fn ac18_a_declaration_then_root_with_totals_of_the_suites() {
    let xml = report::run_junit(&broken());
    assert_eq!(
        xml.lines().next(),
        Some(r#"<?xml version="1.0" encoding="UTF-8"?>"#)
    );
    let root = tags(&xml, "testsuites");
    assert_eq!(root.len(), 1, "{xml}");
    assert!(
        root[0].contains(r#"name="Broken" tests="7" failures="1" errors="4""#),
        "{}",
        root[0]
    );
    // The root's `time` is in seconds with 3 decimals; its source is not fixed.
    let time = root[0]
        .split(r#" time=""#)
        .nth(1)
        .and_then(|t| t.split('"').next())
        .unwrap_or_else(|| panic!("no time in {}", root[0]));
    let (secs, millis) = time.split_once('.').expect("decimal point");
    assert!(
        !secs.is_empty()
            && secs.bytes().all(|b| b.is_ascii_digit())
            && millis.len() == 3
            && millis.bytes().all(|b| b.is_ascii_digit()),
        "{time}"
    );
    assert!(xml.trim_end().ends_with("</testsuites>"), "{xml}");
}

#[test]
fn ac18_b_one_suite_per_item_in_order_with_its_iteration() {
    let r = broken();
    let xml = report::run_junit(&r);
    let suites = tags(&xml, "testsuite");
    let paths: Vec<String> = r.iterations[0]
        .items
        .iter()
        .map(|i| format!(r#"<testsuite name="{}""#, i.path))
        .collect();
    assert_eq!(suites.len(), paths.len(), "{xml}");
    for (tag, path) in suites.iter().zip(&paths) {
        assert!(tag.starts_with(path.as_str()), "{tag} vs {path}");
        assert!(tag.contains(r#"skipped="0""#), "{tag}");
        assert!(tag.contains(r#"iteration="0""#), "{tag}");
    }
    assert_eq!(xml.matches("</testsuite>").count(), paths.len(), "{xml}");
    let missing = suites[0];
    assert!(
        missing.contains(r#"tests="1" failures="1" errors="0""#),
        "{missing}"
    );
}

#[test]
fn skipped_realtime_item_is_a_skipped_testcase() {
    let mut chat = item("Protocols", "Chat stream", 0, vec![], None);
    chat.warnings = vec![
        sendrook_model::Diagnostic::new("run.kind_skipped", "websocket requests are not run")
            .arg("kind", "websocket"),
    ];
    let xml = report::run_junit(&report("Protocols", vec![chat]));
    let root = tags(&xml, "testsuites");
    assert!(
        root[0].contains(r#"tests="1" failures="0" errors="0" skipped="1""#),
        "{xml}"
    );
    let suite = suite(&xml, "Protocols / Chat stream");
    assert!(
        suite.contains(r#"tests="1" failures="0" errors="0" skipped="1""#),
        "{suite}"
    );
    assert!(
        suite.contains(r#"<skipped message="websocket requests are not run"/>"#),
        "{suite}"
    );
}

#[test]
fn ac18_c_failed_test_has_a_failure_element() {
    let xml = report::run_junit(&broken());
    let missing = suite(&xml, "Broken / Missing");
    assert!(
        missing.contains(r#"<testcase name="found" classname="Broken / Missing""#),
        "{missing}"
    );
    assert!(
        missing.contains(
            r#"<failure message="expected response to have status code 200 but got 404" type="AssertionError"/>"#
        ),
        "{missing}"
    );
    let plain = suite(&xml, "Broken / Plain");
    assert!(!plain.contains("<failure"), "{plain}");
}

#[test]
fn ac18_d_failed_item_gets_an_error_testcase_with_its_code() {
    let xml = report::run_junit(&broken());
    let down = suite(&xml, "Broken / Down");
    assert!(
        down.contains(r#"tests="1" failures="0" errors="1""#),
        "{down}"
    );
    assert!(
        down.contains(r#"<testcase name="Down" classname="Broken / Down""#),
        "{down}"
    );
    assert!(
        down.contains(r#"<error message="connection refused" type="http.connect"/>"#),
        "{down}"
    );

    let late = suite(&xml, "Broken / Late");
    assert_eq!(tags(late, "testcase").len(), 2, "{late}");
    let first = &late[late.find(r#"<testcase name="first""#).expect("first")..];
    let first = &first[..first.find("</testcase>").unwrap_or(first.len())];
    assert!(
        !first.contains("<failure") && !first.contains("<error"),
        "{first}"
    );
    assert!(
        late.contains(r#"<testcase name="Late" classname="Broken / Late""#),
        "{late}"
    );
    assert!(late.contains(r#"type="script.error"/>"#), "{late}");
}

#[test]
fn ac18_e_values_are_escaped_and_control_characters_dropped() {
    let xml = report::run_junit(&broken());
    assert!(
        xml.contains(r#"<testcase name="ping &lt; ok &amp; &quot;fast&quot;""#),
        "{xml}"
    );
    assert!(
        xml.contains(r#"<error message="boom it&apos;s &gt; broken" type="script.error"/>"#),
        "{xml}"
    );
    assert!(!xml.contains('\u{1}'), "{xml:?}");
    assert!(xml.contains("late\tline"), "tab kept: {xml:?}");
}

#[test]
fn ac18_e_characters_xml_cannot_carry_are_dropped() {
    let run = report(
        "Odd",
        vec![item(
            "Odd",
            "Nonchar",
            1_000,
            vec![test("a\u{FFFF}b\u{FFFE}c", false, Some("x\u{FFFF}y"), 1)],
            None,
        )],
    );
    let xml = report::run_junit(&run);
    assert!(!xml.contains(['\u{FFFE}', '\u{FFFF}']), "{xml:?}");
    assert!(xml.contains(r#"<testcase name="abc""#), "{xml}");
    assert!(xml.contains(r#"<failure message="xy""#), "{xml}");
}

#[test]
fn ac18_f_times_are_seconds_with_three_decimals() {
    let xml = report::run_junit(&broken());
    let missing = tags(&xml, "testsuite")[0];
    assert!(missing.contains(r#"time="0.012""#), "{missing}");
    let found = tags(&xml, "testcase")[0];
    assert!(found.contains(r#"time="0.002""#), "{found}");
}

#[test]
fn ac18_g_suite_of_an_item_without_tests_has_no_testcase() {
    let xml = report::run_junit(&shop());
    let root = tags(&xml, "testsuites")[0];
    assert!(
        root.contains(r#"name="Shop" tests="3" failures="0" errors="0""#),
        "{root}"
    );
    assert_eq!(tags(&xml, "testsuite").len(), 4, "{xml}");
    let stats = suite(&xml, "Shop / Stats");
    assert!(stats.contains(r#"tests="0""#), "{stats}");
    assert!(!stats.contains("<testcase"), "{stats}");
}
