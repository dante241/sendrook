//! Fixture of the assertion tests: the shared `team-api` fixture of the script suite
//! (engine over temp dirs, trust, the `Login` → `Me` chain, environment `Development`
//! with the secret `token` = `s3cret`, collection `Lab` for extra requests), plus a
//! checks server and builders for assertion rows.

#![allow(dead_code, unused_imports)]

#[path = "../acceptance_m5a/support.rs"]
mod team;
pub use team::*;

use std::collections::BTreeMap;
use std::time::Duration;

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, CookieRow, Extra, Id, Request, RunOptions, RunReport,
    RunTarget, Scripts, TestResult,
};

/// Body of `GET /json`.
pub const JSON_BODY: &str = r#"{"json":{"id":7,"name":"Ann","roles":["admin","dev"]},"items":[{"id":1},{"id":3}],"price":12.5}"#;
/// Value of the `Set-Cookie` header of `GET /cookie`.
pub const COOKIE: &str = "c00kie";
/// Value of the jar cookie `jar` that [`set_jar_cookie`] stores for the checks server.
pub const JAR: &str = "j4r-v4lue";

/// The checks server: `/status/200` 200, `/status/404` 404, `/json` [`JSON_BODY`] with
/// `X-Count: 5` and `X-Trace: abc`, `/cookie` `Set-Cookie: sid=c00kie`, `/text` a plain
/// text body, `/slow` after 1.5 s, `/big` a 9 MiB body, `/dup` `X-Trace` twice (`abc`,
/// then `xyz`), `/echo-cookie` the `Cookie` it got in body `{"cookie":…}` and header
/// `X-Seen-Cookie`.
pub fn checks_server() -> Server {
    serve(|hit| match hit.path() {
        "/status/200" => Reply::ok(),
        "/json" => Reply::json(200, JSON_BODY)
            .header("X-Count", "5")
            .header("X-Trace", "abc"),
        "/cookie" => Reply::ok().header("Set-Cookie", &format!("sid={COOKIE}; Path=/")),
        "/dup" => Reply::ok()
            .header("X-Trace", "abc")
            .header("X-Trace", "xyz"),
        "/echo-cookie" => {
            let cookie = hit.header("cookie").unwrap_or_default();
            Reply::json(200, &format!(r#"{{"cookie":"{cookie}"}}"#))
                .header("X-Seen-Cookie", &cookie)
        }
        "/text" => Reply::new(200, "hello").header("Content-Type", "text/plain"),
        "/slow" => Reply::ok().delayed(Duration::from_millis(1500)),
        "/big" => Reply::new(200, vec![b'a'; BIG_BYTES]),
        _ => Reply::new(404, ""),
    })
}

// ---------------------------------------------------------------- rows

pub fn row(target: AssertTarget, op: AssertOp, expected: &str) -> Assertion {
    Assertion {
        target,
        op,
        expected: expected.into(),
        enabled: true,
        extra: Extra::new(),
    }
}

pub fn status(op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::Status, op, expected)
}

pub fn header(name: &str, op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::Header { name: name.into() }, op, expected)
}

pub fn time(op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::ResponseTime, op, expected)
}

pub fn json(path: &str, op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::JsonPath { path: path.into() }, op, expected)
}

/// `GET <url>` named `name` with `rows`.
pub fn check(name: &str, url: &str, rows: Vec<Assertion>) -> Request {
    let mut r = request(name, "GET", url);
    r.assertions = rows;
    r
}

// ---------------------------------------------------------------- sends

/// Tests of `Check` (`GET <checks server><path>` with `rows` and `scripts`), sent from
/// the `Lab` of a trusted `team-api`.
pub async fn send_check(path: &str, rows: Vec<Assertion>, scripts: Scripts) -> Vec<TestResult> {
    let server = checks_server();
    let r = scripted(
        check("Check", &format!("{}{path}", server.base), rows),
        scripts,
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    t.ok(id).await.tests
}

/// A checks server and a trusted `team-api` whose `Lab` holds `Check` (`GET <checks
/// server><path>` with `rows`); returns `Check`'s id.
pub async fn lab_check(path: &str, rows: Vec<Assertion>) -> (Team, Id, Server) {
    let server = checks_server();
    let r = check("Check", &format!("{}{path}", server.base), rows);
    let id = r.id;
    (trusted_lab(vec![r]).await, id, server)
}

/// A checks server and a trusted `team-api` whose `Lab` holds `Secret` (`GET /json`,
/// `Header X-Trace eq {{token}}` then `Header X-Token eq {{token}}`) and `Cookie`
/// (`GET /cookie`, `Header Set-Cookie eq x`); returns their ids.
pub async fn masking_lab() -> (Team, Id, Id, Server) {
    let server = checks_server();
    let secret_rows = vec![
        header("X-Trace", AssertOp::Eq, "{{token}}"),
        header("X-Token", AssertOp::Eq, "{{token}}"),
    ];
    let a = check("Secret", &format!("{}/json", server.base), secret_rows);
    let cookie_rows = vec![header("Set-Cookie", AssertOp::Eq, "x")];
    let b = check("Cookie", &format!("{}/cookie", server.base), cookie_rows);
    let (ia, ib) = (a.id, b.id);
    (trusted_lab(vec![a, b]).await, ia, ib, server)
}

/// The three failed rows of [`masking_lab`] (`Secret`'s two, then `Cookie`'s): neither
/// `error` nor `reason.args` holds `s3cret` or `c00kie`; the two mismatches show `***`.
pub fn assert_masked(tests: &[TestResult]) {
    assert_eq!(tests.len(), 3, "{tests:?}");
    for t in tests {
        assert!(!t.passed, "{t:?}");
        let shown = dump(&(&t.error, reason_args(t)));
        assert!(
            !shown.contains(SECRET) && !shown.contains(COOKIE),
            "{shown}"
        );
    }
    for masked in [&tests[0], &tests[2]] {
        let shown = dump(&(&masked.error, reason_args(masked)));
        assert!(shown.contains("***"), "{shown}");
    }
}

/// Stores the session cookie `jar` = [`JAR`] for the checks server (`127.0.0.1`) in the
/// jar of `t`, so the HTTP layer adds it to the sends.
pub async fn set_jar_cookie(t: &Team) {
    let row = CookieRow {
        domain: "127.0.0.1".into(),
        path: "/".into(),
        name: "jar".into(),
        value: JAR.into(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        host_only: true,
        persistent: false,
    };
    let rev = t.engine.cookies_list().await.unwrap().revision;
    t.engine.cookie_set(row, rev).await.unwrap();
}

/// Every test of `tests` failed and holds [`JAR`] nowhere in `error` or `reason.args`,
/// showing `***` in its place.
pub fn assert_jar_masked(tests: &[TestResult]) {
    assert!(!tests.is_empty());
    for t in tests {
        assert!(!t.passed, "{t:?}");
        let shown = dump(&(&t.error, reason_args(t)));
        assert!(!shown.contains(JAR) && shown.contains("***"), "{shown}");
    }
}

/// Runs the item `id` with `options` and returns the report.
pub async fn run_item(t: &Team, id: Id, options: RunOptions) -> RunReport {
    let (tx, _rx) = mpsc::channel(1024);
    t.engine
        .run_collection(RunTarget::Item(id), options, tx, CancellationToken::new())
        .await
        .unwrap()
}

/// Tests of `Check` with `rows` and no script.
pub async fn results(path: &str, rows: Vec<Assertion>) -> Vec<TestResult> {
    send_check(path, rows, Scripts::default()).await
}

/// The one test of `tests`.
pub fn only(tests: Vec<TestResult>) -> TestResult {
    assert_eq!(tests.len(), 1, "{tests:?}");
    tests.into_iter().next().unwrap()
}

/// `reason.code` of a test (`""` without a reason).
pub fn code(t: &TestResult) -> &str {
    t.reason.as_ref().map_or("", |r| r.code.as_str())
}

/// `reason.args[key]` of a test.
pub fn reason_arg<'a>(t: &'a TestResult, key: &str) -> Option<&'a str> {
    t.reason.as_ref().and_then(|r| arg(r, key))
}

/// `reason.args` of a test (empty without a reason).
pub fn reason_args(t: &TestResult) -> BTreeMap<String, String> {
    t.reason
        .as_ref()
        .map(|r| r.args.clone())
        .unwrap_or_default()
}

pub fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}
