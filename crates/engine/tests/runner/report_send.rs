//! `Engine::send_json`: a real send to the local server as one `sendrook.send/1`
//! document, with secrets masked, body as UTF-8 or base64, errors and cancel in it.
//!
//! Clause map (M5C):
//! - AC-05.e: a failed assertion row whose actual value is the secret `s3cret` or the
//!   `Set-Cookie` value: neither `RunItem.tests[]` of `run_collection` (`error`,
//!   `reason.args`) nor the `send_json` document holds it; `***` stands in its place;
//!   likewise a jar cookie the response echoes back

use sendrook_engine::report::{send_error_json, set_send_error};
use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, CookieRow, Diagnostic, Extra, Id, RequestEdit, RunOptions,
    RunTarget, TestResult, TestSource,
};
use serde_json::{Value, json};

use crate::support::data_scope::SECRET;
use crate::support::report::{ReportApi, SESSION_ID, keys, report_api, run_ctx};

const SEND_SCHEMA: &str = "sendrook.send/1";

/// Value of the jar cookie `jar` the `Echo cookie` sends carry.
const JAR: &str = "j4r-v4lue";

/// `report-api` with draft rows `Header X-Seen-Token == x` on `Get customer` (the
/// response echoes `s3cret`), `Header Set-Cookie == none` on `Session` and
/// `Header X-Seen-Cookie == x` on `Echo cookie` (the response echoes the jar cookie
/// `jar` = [`JAR`], stored for the server).
async fn checked_api() -> ReportApi {
    let api = report_api().await;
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
    let rev = api.engine.cookies_list().await.unwrap().revision;
    api.engine.cookie_set(row, rev).await.unwrap();
    let checked = [
        (api.customer, "X-Seen-Token"),
        (api.session, "Set-Cookie"),
        (api.echo, "X-Seen-Cookie"),
    ];
    for (id, header) in checked {
        let row = Assertion {
            target: AssertTarget::Header {
                name: header.into(),
            },
            op: AssertOp::Eq,
            expected: if header == "Set-Cookie" { "none" } else { "x" }.into(),
            enabled: true,
            extra: Extra::new(),
        };
        (api.engine)
            .edit_request(id, RequestEdit::Assertions(vec![row]))
            .await
            .unwrap();
    }
    api
}

/// The failed assertion row holds `hidden` nowhere in `error` or `reason.args`, and
/// shows `***` in both.
fn assert_row_masked(tests: &[TestResult], hidden: &str) {
    let row = (tests.iter())
        .find(|t| t.source == TestSource::Assertion)
        .unwrap_or_else(|| panic!("no assertion result: {tests:?}"));
    assert!(!row.passed, "{row:?}");
    let error = row.error.as_deref().unwrap_or_default();
    assert!(!error.contains(hidden) && error.contains("***"), "{row:?}");
    let reason = row.reason.as_ref().expect("a failed row has a reason");
    assert!(reason.args.values().all(|v| !v.contains(hidden)), "{row:?}");
    assert!(reason.args.values().any(|v| v.contains("***")), "{row:?}");
}

async fn run_tests(api: &ReportApi, id: Id) -> Vec<TestResult> {
    let options = RunOptions {
        context: run_ctx(),
        ..RunOptions::default()
    };
    let (tx, _rx) = mpsc::channel(64);
    let report = (api.engine)
        .run_collection(RunTarget::Item(id), options, tx, CancellationToken::new())
        .await
        .expect("run failed");
    report.iterations[0].items[0].tests.clone()
}

#[tokio::test]
async fn ac05_e_run_items_mask_the_secret_and_the_cookie_in_assertion_rows() {
    let api = checked_api().await;
    assert_row_masked(&run_tests(&api, api.customer).await, SECRET);
    assert_row_masked(&run_tests(&api, api.session).await, SESSION_ID);
    assert_row_masked(&run_tests(&api, api.echo).await, JAR);
}

#[tokio::test]
async fn ac05_e_send_json_masks_the_secret_and_the_cookie_in_assertion_rows() {
    let api = checked_api().await;
    let sends = [
        (api.customer, SECRET),
        (api.session, SESSION_ID),
        (api.echo, JAR),
    ];
    for (id, hidden) in sends {
        let doc = api.send_json(id).await;
        let tests: Vec<TestResult> = serde_json::from_value(doc["tests"].clone()).unwrap();
        assert_row_masked(&tests, hidden);
        let text = serde_json::to_string(&doc).unwrap();
        assert!(!text.contains(hidden), "{text}");
    }
}

/// Keys of JSON object `value`, sorted (the contract fixes no order inside it).
fn key_set(value: &Value) -> Vec<&str> {
    let mut k = keys(value);
    k.sort_unstable();
    k
}

/// Value of header `name` (any case) in `sent.headers`, whose serde shape the
/// contract leaves to `SentRequest`: an array of `{name, value}` objects or of
/// `[name, value]` pairs, or an object keyed by name.
fn sent_header<'a>(headers: &'a Value, name: &str) -> &'a str {
    let found = match headers {
        Value::Object(map) => map
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v),
        Value::Array(list) => list.iter().find_map(|h| match h {
            Value::Array(pair) if pair.len() == 2 => pair[0]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                .then(|| &pair[1]),
            Value::Object(_) => h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                .then(|| &h["value"]),
            _ => None,
        }),
        _ => None,
    };
    found
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no header {name} in {headers}"))
}

/// Value of the first `{name, value}` of `headers` named `name` (any case).
fn header<'a>(headers: &'a Value, name: &str) -> &'a str {
    headers
        .as_array()
        .expect("headers array")
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
        .unwrap_or_else(|| panic!("no header {name} in {headers}"))
}

#[tokio::test]
async fn ac20_a_completed_send_is_one_document_with_the_response() {
    let api = report_api().await;
    let doc = api.send_json(api.ping).await;
    assert_eq!(
        keys(&doc),
        [
            "schema",
            "request",
            "cancelled",
            "response",
            "sent",
            "tests",
            "script_logs",
            "warnings",
            "error"
        ]
    );
    assert_eq!(doc["schema"], SEND_SCHEMA);
    assert_eq!(
        doc["request"],
        json!({"id": serde_json::to_value(api.ping).unwrap(), "name": "Ping"})
    );
    assert_eq!(doc["cancelled"], false);
    assert_eq!(doc["error"], Value::Null);

    let response = &doc["response"];
    assert_eq!(
        key_set(response),
        [
            "body", "headers", "reason", "size", "status", "timing", "url", "version"
        ]
    );
    assert_eq!(response["status"], 200);
    assert_eq!(response["body"], json!({"encoding": "utf8", "text": "ok"}));
    assert!(doc["sent"].is_object(), "{doc}");
}

#[tokio::test]
async fn ac20_b_response_headers_in_wire_order_and_full_size_and_timing() {
    let api = report_api().await;
    let doc = api.send_json(api.ping).await;
    let response = &doc["response"];
    assert_eq!(response["version"], "HTTP/1.1");
    assert!(response["url"].is_string(), "{response}");
    let names: Vec<String> = response["headers"]
        .as_array()
        .expect("headers array")
        .iter()
        .map(|h| {
            assert_eq!(key_set(h), ["name", "value"]);
            h["name"].as_str().unwrap().to_ascii_lowercase()
        })
        .collect();
    let at = |name: &str| names.iter().position(|n| n == name);
    assert!(
        at("x-first").is_some() && at("x-first") < at("x-second"),
        "wire order: {names:?}"
    );
    assert_eq!(header(&response["headers"], "x-first"), "1");
    assert_eq!(header(&response["headers"], "x-second"), "2");
    assert_eq!(key_set(&response["size"]), ["body", "headers", "wire"]);
    assert_eq!(
        key_set(&response["timing"]),
        ["connect", "dns", "download", "tls", "total", "ttfb"]
    );
}

#[tokio::test]
async fn ac20_c_tests_of_the_request_are_in_the_document() {
    let api = report_api().await;
    let doc = api.send_json(api.ping).await;
    let tests = doc["tests"].as_array().expect("tests array");
    assert_eq!(tests.len(), 1, "{doc}");
    assert_eq!(tests[0]["name"], r#"ping < ok & "fast""#);
    assert_eq!(tests[0]["passed"], true);
    assert_eq!(tests[0]["error"], Value::Null);
    assert_eq!(tests[0]["source"], "script");
    assert_eq!(
        key_set(&tests[0]),
        ["elapsed_us", "error", "name", "owner", "passed", "source"]
    );
}

#[tokio::test]
async fn ac20_d_binary_spilled_body_is_standard_base64() {
    let api = report_api().await;
    let doc = api.send_json(api.binary).await;
    assert_eq!(
        doc["response"]["body"],
        json!({"encoding": "base64", "text": "AP8="})
    );
    assert_eq!(doc["error"], Value::Null);
}

#[tokio::test]
async fn ac20_e_engine_error_is_in_the_document_not_an_err() {
    let api = report_api().await;
    let doc = api.send_json(api.down).await;
    assert_eq!(doc["schema"], SEND_SCHEMA);
    assert_eq!(doc["request"]["name"], "Down");
    assert_eq!(doc["cancelled"], false);
    assert_eq!(doc["response"], Value::Null);
    let code = doc["error"]["code"].as_str().expect("error code");
    assert!(code.starts_with("http."), "{code}");
    assert!(
        !doc["error"]["message"].as_str().unwrap_or("").is_empty(),
        "{doc}"
    );
}

/// Keys of a `sendrook.send/1` document, in contract order.
const SEND_KEYS: [&str; 9] = [
    "schema",
    "request",
    "cancelled",
    "response",
    "sent",
    "tests",
    "script_logs",
    "warnings",
    "error",
];

#[test]
fn send_error_document_has_every_key_and_the_error() {
    let error = Diagnostic::new("workspace.not_found", "nope");
    let doc = send_error_json(None, &error);
    assert_eq!(keys(&doc), SEND_KEYS, "{doc}");
    assert_eq!(doc["schema"], SEND_SCHEMA);
    assert_eq!(doc["request"], Value::Null);
    assert_eq!(doc["cancelled"], false);
    assert_eq!(doc["response"], Value::Null);
    assert_eq!(doc["sent"], Value::Null);
    for key in ["tests", "script_logs", "warnings"] {
        assert_eq!(doc[key], json!([]), "{key}: {doc}");
    }
    assert_eq!(
        doc["error"],
        json!({"code": "workspace.not_found", "message": "nope"})
    );

    let id: Id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let doc = send_error_json(Some((id, "Ping")), &error);
    assert_eq!(
        doc["request"],
        json!({"id": "01ARZ3NDEKTSV4RRFFQ69G5FAV", "name": "Ping"})
    );
}

#[tokio::test]
async fn send_error_document_of_an_engine_names_the_request() {
    let api = report_api().await;
    let error = Diagnostic::new("environment.not_found", "nope");
    // A thread outside the runtime, as the CLI calls it.
    let doc = std::thread::scope(|s| {
        s.spawn(|| api.engine.send_error_json_blocking(api.ping, &error))
            .join()
            .unwrap()
    });
    assert_eq!(doc["request"]["name"], "Ping", "{doc}");
    assert_eq!(doc["error"]["code"], "environment.not_found", "{doc}");
}

#[tokio::test]
async fn a_later_error_is_set_on_a_document_without_one() {
    let api = report_api().await;
    let mut doc = api.send_json(api.ping).await;
    assert!(doc["response"].is_object(), "{doc}");
    let later = Diagnostic::new("cli.cookie_jar", "jar");
    set_send_error(&mut doc, &later);
    assert_eq!(doc["error"]["code"], "cli.cookie_jar", "{doc}");
    assert!(doc["response"].is_object(), "{doc}");
    // The first error is kept.
    set_send_error(&mut doc, &Diagnostic::new("other.code", "x"));
    assert_eq!(doc["error"]["code"], "cli.cookie_jar", "{doc}");
}

#[tokio::test]
async fn ac20_g_cancelled_before_the_call_sends_nothing() {
    let api = report_api().await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let doc = api
        .engine
        .send_json(api.ping, run_ctx(), cancel)
        .await
        .unwrap();
    assert_eq!(doc["schema"], SEND_SCHEMA);
    assert_eq!(doc["cancelled"], true);
    assert_eq!(doc["response"], Value::Null);
    assert_eq!(doc["sent"], Value::Null);
    assert_eq!(doc["error"], Value::Null);
    assert_eq!(api.server.count(), 0);
}

#[tokio::test]
async fn ac20_i_secrets_are_masked_in_sent_and_response_headers() {
    let api = report_api().await;
    let doc = api.send_json(api.customer).await;
    assert_eq!(doc["error"], Value::Null, "{doc}");
    // The server got the real value: the mask is not a failed substitution.
    assert_eq!(api.server.last().header("x-token").as_deref(), Some(SECRET));
    assert_eq!(sent_header(&doc["sent"]["headers"], "x-token"), "***");
    assert_eq!(header(&doc["response"]["headers"], "x-seen-token"), "***");
    assert_eq!(doc["script_logs"][0]["text"], "token ***");
    let text = serde_json::to_string(&doc).unwrap();
    assert!(!text.contains(SECRET), "{text}");
}

#[tokio::test]
async fn ac20_i_response_cookie_is_masked_in_logs_and_tests_of_the_script() {
    let api = report_api().await;
    let doc = api.send_json(api.session).await;
    assert_eq!(doc["error"], Value::Null, "{doc}");
    assert_eq!(header(&doc["response"]["headers"], "set-cookie"), "***");
    // The script saw the cookie: the mask is applied to what it logged and named.
    let log = doc["script_logs"][0]["text"].as_str().expect("a log");
    assert!(log.starts_with("cookie "), "{doc}");
    let test = &doc["tests"][0];
    assert!(
        test["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("cookie ")),
        "{doc}"
    );
    assert_eq!(test["passed"], false, "{doc}");
    let text = serde_json::to_string(&doc).unwrap();
    assert!(!text.contains(SESSION_ID), "{text}");
}
