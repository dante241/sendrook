//! Bruno `assert` blocks imported as no-code assertions.

use crate::bruno_support as s;
use sendrook_model::{AssertOp, AssertTarget, Assertion, Request};

/// A GET request whose `assert` block holds `rows`.
fn with_assert(rows: &[&str]) -> String {
    let rows: String = rows.iter().map(|r| format!("  {r}\n")).collect();
    format!(
        "meta {{\n  name: Checked\n  type: http\n}}\n\nget {{\n  url: https://api.example.com/items\n  body: none\n  auth: none\n}}\n\nassert {{\n{rows}}}\n"
    )
}

/// `(target, op, expected, enabled)` of each assertion.
fn rows(r: &Request) -> Vec<(AssertTarget, AssertOp, &str, bool)> {
    r.assertions
        .iter()
        .map(|a: &Assertion| {
            (
                a.target.clone(),
                a.op.clone(),
                a.expected.as_str(),
                a.enabled,
            )
        })
        .collect()
}

fn path(p: &str) -> AssertTarget {
    AssertTarget::JsonPath { path: p.into() }
}

/// The `extra.bruno.assert` text of a request, empty when absent.
fn kept_text(r: &Request) -> &str {
    r.extra
        .get("bruno")
        .and_then(|b| b.get("assert"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

#[test]
fn ac09_a_status_response_time_and_header_targets() {
    let r = s::req(&with_assert(&[
        "res.status: eq 200",
        "res.responseTime: lt 500",
        "res.headers.content-type: contains json",
    ]));
    let header = AssertTarget::Header {
        name: "content-type".into(),
    };
    assert_eq!(
        rows(&r),
        [
            (AssertTarget::Status, AssertOp::Eq, "200", true),
            (AssertTarget::ResponseTime, AssertOp::Lt, "500", true),
            (header, AssertOp::Contains, "json", true),
        ]
    );
}

#[test]
fn ac09_a_b_every_mapped_operator() {
    let r = s::req(&with_assert(&[
        "res.status: eq 200",
        "res.status: neq 500",
        "res.responseTime: gt 1",
        "res.responseTime: lt 900",
        "res.body.name: contains ra",
        "res.body.name: matches ^r.+n$",
    ]));
    let ops: Vec<AssertOp> = r.assertions.iter().map(|a| a.op.clone()).collect();
    use AssertOp::*;
    assert_eq!(ops, [Eq, Ne, Gt, Lt, Contains, Matches]);
    assert_eq!(r.assertions[5].expected, "^r.+n$");
}

#[test]
fn ac09_b_body_paths_become_json_paths() {
    let r = s::req(&with_assert(&[
        "res.body.items[0].id: neq 0",
        "res.body: eq {}",
    ]));
    assert_eq!(
        rows(&r),
        [
            (path("$.items[0].id"), AssertOp::Ne, "0", true),
            (path("$"), AssertOp::Eq, "{}", true),
        ]
    );
}

#[test]
fn ac09_c_tilde_row_is_disabled() {
    let r = s::req(&with_assert(&["~res.body.id: neq 0", "res.status: eq 200"]));
    assert_eq!(
        rows(&r),
        [
            (path("$.id"), AssertOp::Ne, "0", false),
            (AssertTarget::Status, AssertOp::Eq, "200", true),
        ]
    );
}

#[test]
fn ac09_d_other_operators_stay_in_extra_with_one_warning_each() {
    let imported = s::import(&with_assert(&[
        "res.status: eq 200",
        "res.body.items: length 2",
        "res.body.id: isNumber",
    ]));
    let r = s::only_request(&imported);
    assert_eq!(rows(r), [(AssertTarget::Status, AssertOp::Eq, "200", true)]);
    let kept = kept_text(r);
    assert!(kept.contains("res.body.items: length 2"), "{kept:?}");
    assert!(kept.contains("res.body.id: isNumber"), "{kept:?}");
    assert!(
        !kept.contains("eq 200"),
        "mapped row left in extra: {kept:?}"
    );
    let warned = s::warnings(&imported, "import.assertion_kept");
    let ops: Vec<&str> = warned.iter().map(|w| s::arg(w, "operator")).collect();
    assert_eq!(ops, ["length", "isNumber"]);
    assert!(warned.iter().all(|w| !s::arg(w, "location").is_empty()));
}

#[test]
fn ac09_d_fully_mapped_block_leaves_no_extra_and_no_warning() {
    let imported = s::import(&with_assert(&["res.status: eq 200"]));
    assert_eq!(kept_text(s::only_request(&imported)), "");
    assert!(s::warnings(&imported, "import.assertion_kept").is_empty());
}

#[test]
fn ac09_e_assert_block_is_never_block_kept() {
    for rows in [
        &["res.status: eq 200"][..],
        &["res.body.items: length 2"][..],
    ] {
        let imported = s::import(&with_assert(rows));
        let kept = s::warnings(&imported, "import.block_kept");
        assert!(
            kept.iter().all(|w| s::arg(w, "block") != "assert"),
            "{kept:?}"
        );
    }
}

#[test]
fn ac09_a_value_without_operator_is_bruno_implicit_eq() {
    let imported = s::import(&with_assert(&[
        "res.status: 200",
        "res.body.name: ramen shop",
        "~res.body.id: 7",
    ]));
    let r = s::only_request(&imported);
    assert_eq!(
        rows(r),
        [
            (AssertTarget::Status, AssertOp::Eq, "200", true),
            (path("$.name"), AssertOp::Eq, "ramen shop", true),
            (path("$.id"), AssertOp::Eq, "7", false),
        ]
    );
    assert_eq!(kept_text(r), "");
    assert!(s::warnings(&imported, "import.assertion_kept").is_empty());
}

#[test]
fn ac09_d_unmappable_key_warning_names_the_row_operator() {
    let imported = s::import(&with_assert(&[
        "res.cookies.sid: neq abc",
        "res.cookies.id: matches ^a",
        "res.cookies.token: 200",
    ]));
    let r = s::only_request(&imported);
    assert!(r.assertions.is_empty());
    let kept = kept_text(r);
    assert!(kept.contains("res.cookies.sid: neq abc"), "{kept:?}");
    assert!(kept.contains("res.cookies.token: 200"), "{kept:?}");
    let warned = s::warnings(&imported, "import.assertion_kept");
    let ops: Vec<&str> = warned.iter().map(|w| s::arg(w, "operator")).collect();
    assert_eq!(ops, ["neq", "matches", "eq"]);
}
