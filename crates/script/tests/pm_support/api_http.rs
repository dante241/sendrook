//! `pm.request`, `pm.response`, `pm.test` and `pm.sendRequest`; included by `pm_api.rs`, whose
//! header maps these tests to clauses (Contract, AC-07.e, AC-08.a/b/c/f/g/h, AC-12.d).

use sendrook_model::TestSource;
use sendrook_script::Phase;

use crate::pm_support::*;

#[test]
fn pre_request_edits_come_back_in_the_outcome() {
    let outcome = run(&pre(
        r#"pm.request.url = "http://localhost/a"; pm.request.url.update("http://localhost/b?page=2");
pm.request.method = "POST"; pm.request.body.raw = "hi";
pm.request.headers.add({key: "X-One", value: "1"}); pm.request.headers.add({key: "X-Two", value: "2"});
pm.request.headers.upsert({key: "X-One", value: "uno"}); pm.request.headers.remove("X-Two");
console.log(pm.request.url.toString(), pm.request.headers.get("X-One"));"#,
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["http://localhost/b?page=2 uno"]);
    let request = outcome.request.expect("edited request");
    assert_eq!(request.url, "http://localhost/b?page=2");
    assert_eq!(request.method, "POST");
    assert_eq!(request.body_raw.as_deref(), Some("hi"));
    let headers: Vec<(&str, &str)> = request
        .headers
        .iter()
        .map(|h| (h.key.as_str(), h.value.as_str()))
        .collect();
    assert_eq!(headers, vec![("X-One", "uno")]);
}

#[test]
fn ac07_e_request_is_read_only_after_the_response() {
    let outcome = run(&post(
        r#"pm.request.url = "http://changed";"#,
        response(200, "OK", &[], b""),
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.request, None);
}

#[test]
fn ac08_a_response_fields() {
    let res = response(
        200,
        "OK",
        &[("Content-Type", "application/json")],
        br#"{"name":"ann"}"#,
    );
    let outcome = run(&post(
        r#"console.log(pm.response.code, pm.response.status, pm.response.responseTime, pm.response.headers.get("content-type"), pm.response.text(), pm.response.json().name);"#,
        res,
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(
        texts(&outcome),
        vec![r#"200 OK 42 application/json {"name":"ann"} ann"#]
    );
}

#[test]
fn ac08_b_json_on_a_non_json_body_fails_the_test() {
    let outcome = run(&post(
        r#"pm.test("parses", () => pm.response.json());"#,
        response(200, "OK", &[], b"not json"),
    ));
    let parses = test(&outcome, "parses");
    assert!(!parses.passed);
    assert!(
        parses.error.as_deref().is_some_and(|e| !e.is_empty()),
        "{parses:?}"
    );
}

#[test]
fn ac08_c_f_missing_records_one_pass_and_one_status_failure() {
    let mut job = job(
        Phase::Test,
        &[
            (
                COLLECTION,
                r#"pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));"#,
            ),
            (
                REQUEST,
                r#"pm.test("found", () => pm.response.to.have.status(200));"#,
            ),
        ],
    );
    job.response = Some(response(404, "Not Found", &[], b""));
    let outcome = run(&job);
    assert_eq!(outcome.error, None);
    let names: Vec<&str> = outcome.tests.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["collection ok", "found"]);
    let (ok, found) = (&outcome.tests[0], &outcome.tests[1]);
    assert!(ok.passed && ok.error.is_none(), "{ok:?}");
    assert!(!found.passed);
    assert_eq!(
        found.error.as_deref(),
        Some("expected response to have status code 200 but got 404")
    );
    for (t, owner) in [(ok, COLLECTION), (found, REQUEST)] {
        assert_eq!(t.source, TestSource::Script);
        assert_eq!(t.owner, owner);
        assert!(t.elapsed_us > 0, "{t:?}");
    }
}

#[test]
fn ac08_g_header_and_ok_assertions() {
    let code = r#"pm.test("has type", () => pm.response.to.have.header("Content-Type"));
pm.test("has nope", () => pm.response.to.have.header("X-Nope"));
pm.test("is ok", () => pm.response.to.be.ok);"#;
    let ok = run(&post(
        code,
        response(200, "OK", &[("content-type", "text/plain")], b""),
    ));
    assert!(test(&ok, "has type").passed);
    assert!(!test(&ok, "has nope").passed);
    assert!(test(&ok, "is ok").passed);
    let missing = run(&post(code, response(404, "Not Found", &[], b"")));
    assert!(!test(&missing, "is ok").passed);
}

#[test]
fn ac08_h_body_over_8_mib_is_cut_with_a_warning() {
    let body = vec![b'a'; 9 * 1024 * 1024];
    let outcome = run(&post(
        "console.log(pm.response.text().length);",
        response(200, "OK", &[], &body),
    ));
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec![(8 * 1024 * 1024).to_string()]);
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.code == "script.body_truncated"),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn ac12_d_send_request_takes_the_postman_object_and_calls_back_first() {
    let mut host = FakeHost::ok(response(201, "Created", &[], br#"{"tok":"tk-1"}"#));
    let outcome = run_on(
        &pre(
            r#"pm.sendRequest({url: "http://localhost/login", method: "POST", header: [{key: "X-A", value: "1"}], body: {mode: "raw", raw: "hi"}}, (err, res) => console.log(err, res.code, res.json().tok));
console.log("after");"#,
        ),
        &mut host,
    );
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["null 201 tk-1", "after"]);
    let sent = &host.sent[0];
    assert_eq!(
        (sent.url.as_str(), sent.method.as_str()),
        ("http://localhost/login", "POST")
    );
    let headers: Vec<(&str, &str)> = sent
        .headers
        .iter()
        .map(|h| (h.key.as_str(), h.value.as_str()))
        .collect();
    assert_eq!(headers, vec![("X-A", "1")]);
    assert_eq!(sent.body_raw.as_deref(), Some("hi"));
}

#[test]
fn ac12_d_host_error_reaches_the_callback() {
    let mut host = FakeHost::failing("http.connect_refused", "refused");
    let outcome = run_on(
        &pre(
            r#"pm.sendRequest("http://localhost:1/", (err, res) => console.log(err.code, err.message, res));"#,
        ),
        &mut host,
    );
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["http.connect_refused refused null"]);
}
