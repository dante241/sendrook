//! `pm.request` is read-only in the post-response phase: assignments and header edits are
//! ignored without an error, for the script that makes them and for the scripts after it.
//!
//! Clause map:
//! - AC-07.e: assigning `pm.request.url`/`method`/`body.raw` or editing headers in
//!   post-response leaves what `pm.request` reads unchanged, raises no error and returns no
//!   edited request

use crate::pm_support;

use pm_support::*;
use sendrook_script::Phase;

const EDITS: &str = r#"pm.request.url = "http://changed/x";
pm.request.url.update("http://changed/y");
pm.request.method = "DELETE";
pm.request.body.raw = "changed";
pm.request.headers.add({key: "X-Added", value: "1"});
console.log(pm.request.url.toString(), pm.request.method, String(pm.request.headers.get("X-Added")));"#;

const READ: &str = r#"console.log(pm.request.url.toString(), pm.request.method);"#;

#[test]
fn ac07_e_post_response_edits_are_ignored_by_every_script() {
    let mut job = job(Phase::Test, &[(COLLECTION, EDITS), (REQUEST, READ)]);
    job.response = Some(response(200, "OK", &[], b""));
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(
        texts(&outcome),
        vec![
            "http://localhost/users GET undefined",
            "http://localhost/users GET"
        ]
    );
    assert_eq!(outcome.request, None);
}

#[test]
fn ac07_e_control_the_same_edits_apply_in_pre_request() {
    let outcome = run(&job(
        Phase::PreRequest,
        &[(COLLECTION, EDITS), (REQUEST, READ)],
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(
        texts(&outcome),
        vec!["http://changed/y DELETE 1", "http://changed/y DELETE"]
    );
}
