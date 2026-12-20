//! `pm.*` API: variables, info, request, response, tests, sendRequest.
//!
//! Clause map:
//! - AC-05.e: waiting in `Host::send_request` (1.5 s) does not count toward a 1000 ms deadline
//! - AC-06.a: `pm.environment.set("lastUser", "A")` → `pm.variables.get("lastUser")` = "A", write Environment
//! - AC-06.b: `pm.variables.get` follows AR-31 (environment wins over collection/global; local wins)
//! - AC-06.c: a set is seen by a later script of the job; `unset` → `get` undefined, write `None`;
//!   after unsetting the scope that gave the value, `pm.variables.get` reads the lower scopes
//! - AC-06.d: `pm.collectionVariables`, `pm.globals` get/set/unset/has write their scope
//! - AC-06.e: `pm.variables.set("x", 5)` → `get` = "5"; `has` true/false
//! - AC-06.f: `pm.info` = `{eventName, requestName, requestId, iteration: 0}`
//! - AC-06.g: `pm.environment.get("nope")` → undefined
//! - M5B AC-06.g: `ScriptInfo {iteration: 3, iteration_count: 4}`, `ScriptVars.data = {a: 1}` →
//!   `pm.info.iteration === 3`, `pm.info.iterationCount === 4`, `pm.iterationData.get("a") === "1"`,
//!   `pm.iterationData.has("b") === false`; `toObject()` is a new copy on every call; no data →
//!   `get` undefined and `{}`; the data row wins the environment in `pm.variables`, local wins it
//! - AC-07.e: assigning `pm.request.url` in post-response has no effect and no error
//! - Contract: `ScriptOutcome.request` = edited request only in `PreRequest`
//! - AC-08.a: `pm.response` code, status, responseTime, headers.get (any case), text(), json()
//! - AC-08.b: `json()` on a non-JSON body throws (inside `pm.test` → test fails)
//! - AC-08.c: 404 → `collection ok` passes, `found` fails with
//!   "expected response to have status code 200 but got 404"
//! - AC-08.f: `TestResult.source = Script`, `owner` = script location, `elapsed_us` > 0
//! - AC-08.g: `to.have.header`, `to.be.ok` (2xx) pass and fail
//! - AC-08.h: 9 MiB body → `text().length` = 8 MiB + warning `script.body_truncated`
//! - AC-12.d: `pm.sendRequest` takes the Postman object `{url, method, header, body: {mode: "raw", raw}}`;
//!   callback runs before `pm.sendRequest` returns; host error → `cb({code, message}, null)`

#[path = "pm_support/api_http.rs"]
mod api_http;
use crate::pm_support;

use std::time::Duration;

use pm_support::*;

use sendrook_script::{Limits, Phase, ScriptJob, VarScope, VarWrite};

fn write(scope: VarScope, key: &str, value: Option<&str>) -> VarWrite {
    VarWrite {
        scope,
        key: key.to_owned(),
        value: value.map(str::to_owned),
    }
}

fn vars(pairs: &[(&str, &str)]) -> sendrook_model::Variables {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn ac05_e_host_wait_is_not_counted_toward_the_deadline() {
    let mut host = FakeHost::ok(response(200, "OK", &[], b"slow"));
    host.delay = Duration::from_millis(1500);
    let job =
        pre(r#"pm.sendRequest("http://localhost/slow", (err, res) => console.log(res.code));"#);
    let limits = Limits {
        timeout_ms: 1000,
        ..Limits::default()
    };
    let outcome = sendrook_script::run(&job, &mut host, &limits, &|| false);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["200"]);
}

#[test]
fn ac06_a_environment_set_is_seen_by_variables_get() {
    let mut job =
        pre(r#"pm.environment.set("lastUser", "A"); console.log(pm.variables.get("lastUser"));"#);
    job.vars.environment = vars(&[("lastUser", "")]);
    job.vars.resolved = vars(&[("lastUser", "")]);
    job.vars.environment_active = true;
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["A"]);
    assert_eq!(
        outcome.writes,
        vec![write(VarScope::Environment, "lastUser", Some("A"))]
    );
}

#[test]
fn ac06_b_variables_get_follows_precedence() {
    let code = r#"console.log(pm.variables.get("v"));"#;
    let mut job = pre(code);
    job.vars.global = vars(&[("v", "g")]);
    job.vars.collection = vars(&[("v", "c")]);
    job.vars.environment = vars(&[("v", "e")]);
    job.vars.resolved = vars(&[("v", "e")]);
    job.vars.environment_active = true;
    assert_eq!(texts(&run(&job)), vec!["e"]);
    job.vars.local = vars(&[("v", "l")]);
    assert_eq!(texts(&run(&job)), vec!["l"]);
}

#[test]
fn ac06_c_set_is_seen_by_a_later_script_and_unset_clears() {
    let mut job = job(
        Phase::PreRequest,
        &[
            (COLLECTION, r#"pm.environment.set("k", "1");"#),
            (
                REQUEST,
                r#"console.log(pm.environment.get("k")); pm.environment.unset("k"); console.log(typeof pm.environment.get("k"));"#,
            ),
        ],
    );
    job.vars.environment_active = true;
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["1", "undefined"]);
    assert_eq!(
        outcome.writes,
        vec![
            write(VarScope::Environment, "k", Some("1")),
            write(VarScope::Environment, "k", None),
        ]
    );
}

#[test]
fn ac06_c_unset_of_the_winning_scope_falls_through_to_lower_scopes() {
    let mut job = pre(
        r#"pm.environment.unset("x"); console.log(pm.variables.get("x"));
pm.collectionVariables.unset("x"); console.log(pm.variables.get("x"));
pm.globals.unset("x"); console.log(typeof pm.variables.get("x"));"#,
    );
    job.vars.global = vars(&[("x", "glob1")]);
    job.vars.collection = vars(&[("x", "coll1")]);
    job.vars.environment = vars(&[("x", "env1")]);
    job.vars.resolved = vars(&[("x", "env1")]);
    job.vars.environment_active = true;
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["coll1", "glob1", "undefined"]);
}

#[test]
fn ac06_d_collection_and_global_scopes() {
    let mut job = pre(
        r#"console.log(pm.collectionVariables.get("c"), pm.collectionVariables.has("c"), pm.globals.get("g"), pm.globals.has("nope"));
pm.collectionVariables.set("c", "2"); pm.collectionVariables.unset("c");
pm.globals.set("g", "3"); pm.globals.unset("g");"#,
    );
    job.vars.collection = vars(&[("c", "1")]);
    job.vars.global = vars(&[("g", "2")]);
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["1 true 2 false"]);
    assert_eq!(
        outcome.writes,
        vec![
            write(VarScope::Collection, "c", Some("2")),
            write(VarScope::Collection, "c", None),
            write(VarScope::Global, "g", Some("3")),
            write(VarScope::Global, "g", None),
        ]
    );
}

#[test]
fn ac06_e_variables_set_coerces_to_string() {
    let outcome = run(&pre(
        r#"pm.variables.set("x", 5); const v = pm.variables.get("x"); console.log(typeof v, v, pm.variables.has("x"), pm.variables.has("nope"));"#,
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["string 5 true false"]);
}

#[test]
fn ac06_f_info_describes_the_run() {
    let code = r#"console.log(pm.info.eventName, pm.info.requestName, pm.info.requestId, pm.info.iteration);"#;
    assert_eq!(
        texts(&run(&pre(code))),
        vec!["prerequest Echo user req-1 0"]
    );
    let post_job = post(code, response(200, "OK", &[], b""));
    assert_eq!(texts(&run(&post_job)), vec!["test Echo user req-1 0"]);
}

#[test]
fn ac06_g_unknown_environment_variable_is_undefined() {
    let outcome = run(&pre(r#"console.log(typeof pm.environment.get("nope"));"#));
    assert_eq!(texts(&outcome), vec!["undefined"]);
}

fn in_iteration(mut job: ScriptJob) -> ScriptJob {
    job.info.iteration = 3;
    job.info.iteration_count = 4;
    job.vars.data = vars(&[("a", "1")]);
    job
}

#[test]
fn m5b_ac06_g_iteration_and_data_row_reach_pm() {
    let code = r#"console.log(pm.info.iteration === 3, pm.info.iterationCount === 4, pm.iterationData.get("a") === "1", pm.iterationData.has("a"), pm.iterationData.has("b") === false);"#;
    let outcome = run(&in_iteration(pre(code)));
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["true true true true true"]);
    let post_job = in_iteration(post(code, response(200, "OK", &[], b"")));
    assert_eq!(texts(&run(&post_job)), vec!["true true true true true"]);
}

#[test]
fn m5b_ac06_g_iteration_data_to_object_is_a_fresh_copy() {
    let code = r#"const o = pm.iterationData.toObject(); o.a = "2"; o.z = "9"; console.log(pm.iterationData.get("a"), pm.iterationData.has("z"), pm.iterationData.toObject() !== pm.iterationData.toObject(), JSON.stringify(pm.iterationData.toObject()));"#;
    let outcome = run(&in_iteration(pre(code)));
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec![r#"1 false true {"a":"1"}"#]);
}

#[test]
fn m5b_ac06_g_single_send_has_no_data_row() {
    let code = r#"console.log(pm.info.iteration, pm.info.iterationCount, typeof pm.iterationData.get("a"), pm.iterationData.has("a"), JSON.stringify(pm.iterationData.toObject()));"#;
    let mut job = pre(code);
    job.info.iteration = 0;
    job.info.iteration_count = 1;
    job.vars.data = sendrook_model::Variables::new();
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["0 1 undefined false {}"]);
}

#[test]
fn m5b_ac06_g_data_row_wins_environment_and_loses_to_local() {
    let mut job = pre(concat!(
        r#"pm.environment.set("customer", "new"); console.log(pm.variables.get("customer"));"#,
        r#"pm.variables.set("customer", "mine"); console.log(pm.variables.get("customer"));"#,
    ));
    job.vars.environment = vars(&[("customer", "anon")]);
    job.vars.data = vars(&[("customer", "acme")]);
    job.vars.resolved = vars(&[("customer", "acme")]);
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["acme", "mine"]);
}
