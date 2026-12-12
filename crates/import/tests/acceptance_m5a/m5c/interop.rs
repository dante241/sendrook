//! Bruno `assert` blocks imported as rows (AC-09.a–e) and rows dropped with one warning
//! per request on export (AC-10.a–c).

use sendrook_import::export::{har, openapi, postman};
use sendrook_model::AssertOp::*;
use sendrook_model::{AssertTarget, Exported};

use super::support::*;

fn path(p: &str) -> AssertTarget {
    AssertTarget::JsonPath { path: p.into() }
}

#[test]
fn ac09_a_status_time_and_header_targets() {
    let imported = import_bru(&bru_with_assert(&[
        "res.status: eq 200",
        "res.responseTime: lt 500",
        "res.headers.content-type: contains json",
    ]));
    let header = AssertTarget::Header {
        name: "content-type".into(),
    };
    assert_eq!(
        rows_of(only_request(&imported)),
        [
            (AssertTarget::Status, Eq, "200".into(), true),
            (AssertTarget::ResponseTime, Lt, "500".into(), true),
            (header, Contains, "json".into(), true),
        ]
    );
}

#[test]
fn ac09_b_body_paths_and_operators() {
    let imported = import_bru(&bru_with_assert(&[
        "res.body.items[0].id: neq 0",
        "res.body: eq {}",
        "res.status: gt 100",
        "res.body.name: matches ^A",
    ]));
    let got = rows_of(only_request(&imported));
    assert_eq!(got[0], (path("$.items[0].id"), Ne, "0".into(), true));
    assert_eq!((got[1].0.clone(), got[1].1.clone()), (path("$"), Eq));
    assert_eq!(got[2].1, Gt);
    assert_eq!((got[3].1.clone(), got[3].2.as_str()), (Matches, "^A"));
}

#[test]
fn ac09_c_tilde_row_is_disabled() {
    let imported = import_bru(&bru_with_assert(&["~res.body.id: neq 0"]));
    assert_eq!(
        rows_of(only_request(&imported)),
        [(path("$.id"), Ne, "0".into(), false)]
    );
}

#[test]
fn ac09_d_other_operators_kept_in_extra_with_one_warning_each() {
    let imported = import_bru(&bru_with_assert(&[
        "res.body.items: length 2",
        "res.body.id: isNumber",
        "res.status: eq 200",
    ]));
    let r = only_request(&imported);
    assert_eq!(r.assertions.len(), 1);
    let kept = r
        .extra
        .get("bruno")
        .and_then(|b| b.get("assert"))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    assert!(
        kept.contains("length 2") && kept.contains("isNumber"),
        "{kept}"
    );
    let warnings = with_code(&imported.warnings, "import.assertion_kept");
    assert_eq!(warnings.len(), 2, "{:?}", imported.warnings);
    assert_eq!(arg(warnings[0], "operator"), Some("length"));
    assert_eq!(arg(warnings[1], "operator"), Some("isNumber"));
    assert!(warnings.iter().all(|w| arg(w, "location").is_some()));
}

#[test]
fn ac09_e_assert_block_is_not_block_kept() {
    for rows in [
        &["res.status: eq 200"][..],
        &["res.body.items: length 2"][..],
    ] {
        let imported = import_bru(&bru_with_assert(rows));
        let kept = with_code(&imported.warnings, "import.block_kept");
        assert!(
            kept.iter().all(|w| arg(w, "block") != Some("assert")),
            "{kept:?}"
        );
    }
}

/// `export.assertions_dropped` warnings of `exported` and its text.
fn dropped(exported: &Exported) -> Vec<String> {
    with_code(&exported.warnings, "export.assertions_dropped")
        .into_iter()
        .map(|w| arg(w, "location").unwrap_or_default().to_string())
        .collect()
}

fn exports(c: &sendrook_model::Collection) -> [(&'static str, Exported); 3] {
    [
        ("postman", postman::export(c, &[])),
        ("har", har::export(c, &[])),
        ("openapi", openapi::export(c, &[])),
    ]
}

#[test]
fn ac10_a_postman_drops_rows_with_one_warning_per_request() {
    let c = shop(vec![row(AssertTarget::Status, Eq, "201")]);
    let exported = postman::export(&c, &[]);
    let locations = dropped(&exported);
    assert_eq!(locations.len(), 2, "{:?}", exported.warnings);
    assert!(locations.iter().all(|l| !l.is_empty()));
    assert!(!exported.text.contains("assertions"), "{}", exported.text);
    assert!(!exported.text.contains("$.json.id"), "{}", exported.text);
}

#[test]
fn ac10_b_har_and_openapi_drop_rows_the_same_way() {
    let c = shop(vec![row(AssertTarget::Status, Eq, "201")]);
    for (format, exported) in exports(&c) {
        assert_eq!(
            dropped(&exported).len(),
            2,
            "{format}: {:?}",
            exported.warnings
        );
        assert!(!exported.text.contains("$.json.id"), "{format}");
    }
}

#[test]
fn ac10_c_no_rows_no_warning_disabled_rows_still_warn() {
    let mut c = shop(vec![]);
    if let sendrook_model::Item::Request(r) = &mut c.items[0] {
        r.assertions.iter_mut().for_each(|a| a.enabled = false);
    }
    for (format, exported) in exports(&c) {
        assert_eq!(
            dropped(&exported).len(),
            1,
            "{format}: {:?}",
            exported.warnings
        );
    }
    c.items.remove(0);
    for (format, exported) in exports(&c) {
        assert!(dropped(&exported).is_empty(), "{format}");
    }
}
