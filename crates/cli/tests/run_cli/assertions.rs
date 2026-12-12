//! Assertion rows through `sendrook run`: the test line, exit codes, JUnit and JSON.
//! `Binary` is rewritten to `GET <path>` with one `Status == 200` row.

use std::fs;

use sendrook_model::{AssertOp, AssertTarget, Assertion, Extra};

use crate::support::*;

/// The shop with `Binary` sending `GET {{baseUrl}}<path>` and checking `Status eq 200`.
fn shop_checking(path: &str) -> Shop {
    let fx = Shop::new();
    let mut r = binary_request();
    r.url = format!("{{{{baseUrl}}}}{path}");
    r.assertions = vec![Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }];
    fx.write_request(BINARY, &r);
    fx
}

fn fail_line(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("[test] fail Status == 200"))
}

#[test]
fn ac11_a_failed_row_prints_fail_line_and_exits_1() {
    let fx = shop_checking("/status/404");
    let out = fx.run(&[&fx.path(BINARY)]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    assert!(fail_line(&stdout(&out)), "{}", stdout(&out));
}

#[test]
fn ac11_a_passing_rows_exit_0() {
    let fx = shop_checking("/plain");
    let out = fx.run(&[&fx.path(BINARY)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        has_line(&stdout(&out), "[test] pass Status == 200"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn ac11_b_junit_testcase_has_assertion_failure() {
    let fx = shop_checking("/status/404");
    let report = fx.tmp.path().join("j.xml");
    let out = fx.run(&[
        &fx.path(BINARY),
        "--reporter",
        "junit",
        "--reporter-junit-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let xml = fs::read_to_string(&report).unwrap();
    // Attribute order is free: match the attributes of each start tag.
    let tag = |s: &str| s.split('>').next().unwrap_or("").to_string();
    let case = xml
        .split("<testcase")
        .skip(1)
        .map(|c| c.split("</testcase>").next().unwrap_or(""))
        .find(|c| tag(c).contains(r#" name="Status == 200""#))
        .unwrap_or_else(|| panic!("no Status == 200 testcase: {xml}"));
    assert!(
        case.split("<failure")
            .skip(1)
            .any(|f| tag(f).contains(r#" type="AssertionError""#)),
        "{case}"
    );
}

#[test]
fn ac11_c_json_item_tests_carry_source_and_reason() {
    let fx = shop_checking("/status/404");
    let out = fx.run(&[&fx.path(BINARY), "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    let items = json_items(&doc);
    let test = &items[0]["tests"][0];
    assert_eq!(test["name"], "Status == 200", "{doc}");
    assert_eq!(test["source"], "assertion", "{doc}");
    assert_eq!(test["reason"]["code"], "assert.mismatch", "{doc}");
    assert_eq!(test["passed"], false, "{doc}");
}

#[test]
fn ac11_e_untrusted_copy_still_runs_rows() {
    let fx = shop_checking("/status/404");
    let clone = fx.untrusted_copy();
    let out = fx.run(&[&clone.join(BINARY).to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    assert!(fail_line(&stdout(&out)), "{}", stdout(&out));
}
