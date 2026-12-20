//! Scripts in the send pipeline: pre-request scripts shape a working copy of the request,
//! post-response scripts produce tests and logs, in collection → folder → request order.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-07.a | `pre_scripts_shape_the_wire_and_the_server_request` |
//! | AC-07.b | `script_changes_url_method_and_raw_body` |
//! | AC-07.c | `headers_upsert_remove_and_interpolated_add` |
//! | AC-07.d | `saved_file_and_tab_draft_unchanged_by_a_send` |
//! | AC-09.a, AC-09.b | `scripts_run_from_collection_to_request_sharing_locals` |
//! | AC-09.c | `echo_user_tests_in_run_order` |
//! | AC-09.g (no job = observable form: under starved 1 KiB limits a scripted control fails, a no-script request still returns 200 with no warnings, empty `tests` and `script_logs`) | `request_without_scripts_runs_no_job` |
//! | AC-09.h | `gui_and_execute_agree_on_wire_tests_and_logs` |
//! | AC-18.a | `console_entry_holds_the_redacted_script_log` |
//!
//! AC-09.g: observable form per spec scope (starved limits + control); AC-11.f: pre masking on EngineError + console, post via ResponseView.

use crate::scripts_support;

use std::fs;

use scripts_support::*;
use sendrook_model::{Extra, KeyValue, RequestEdit};

#[tokio::test]
async fn pre_scripts_shape_the_wire_and_the_server_request() {
    let t = trusted().await;
    let d = t.ok(t.ids.echo).await;
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-trace").as_deref(), Some("t-1"));
    assert_eq!(query_of(&hit, "page").as_deref(), Some("2"));
    assert_eq!(sent_header(&d.sent, "x-trace").as_deref(), Some("t-1"));
    assert!(d.sent.url.contains("page=2"), "{}", d.sent.url);
}

#[tokio::test]
async fn script_changes_url_method_and_raw_body() {
    let r = scripted(
        json_body(request("Mutate", "GET", &at("/plain")), "{}"),
        pre(concat!(
            "pm.request.url = pm.environment.get(\"baseUrl\") + \"/echo?m=1\";\n",
            "pm.request.method = \"POST\";\n",
            "pm.request.body.raw = \"{\\\"x\\\":1}\";",
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.sent.method, "POST");
    assert!(d.sent.url.ends_with("/echo?m=1"), "{}", d.sent.url);
    let hit = t.server.last();
    assert_eq!((hit.method.as_str(), hit.path()), ("POST", "/echo"));
    assert_eq!(query_of(&hit, "m").as_deref(), Some("1"));
    assert_eq!(hit.body_text(), r#"{"x":1}"#);
}

#[tokio::test]
async fn headers_upsert_remove_and_interpolated_add() {
    let r = scripted(
        with_headers(
            request("Heads", "GET", &at("/plain")),
            &[("X-Old", "1"), ("X-Keep", "k")],
        ),
        pre(concat!(
            "pm.request.headers.upsert({key: \"X-Keep\", value: \"new\"});\n",
            "pm.request.headers.remove(\"X-Old\");\n",
            "pm.request.headers.add({key: \"X-Env\", value: \"{{baseUrl}}\"});",
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    let hit = t.server.last();
    assert_eq!(hit.header_all("x-keep"), vec!["new".to_string()]);
    assert!(hit.header("x-old").is_none());
    assert_eq!(hit.header("x-env"), Some(t.server.base.clone()));
    assert_eq!(sent_header(&d.sent, "x-env"), Some(t.server.base.clone()));
    assert!(sent_header(&d.sent, "x-old").is_none());
}

#[tokio::test]
async fn saved_file_and_tab_draft_unchanged_by_a_send() {
    let t = trusted().await;
    let file = find_req_file(t.root(), "Echo user").unwrap();
    let bytes = fs::read(&file).unwrap();
    let mut headers = t.engine.request(t.ids.echo).await.unwrap().request.headers;
    headers.push(KeyValue {
        key: "X-Draft".into(),
        value: "d".into(),
        enabled: true,
        description: None,
        extra: Extra::new(),
    });
    let draft = t
        .engine
        .edit_request(t.ids.echo, RequestEdit::Headers(headers))
        .await
        .unwrap();
    let v = view(&t, t.ids.echo).await;
    assert_eq!(v.status, 200);
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-draft").as_deref(), Some("d"));
    assert_eq!(hit.header("x-trace").as_deref(), Some("t-1"));
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(t.engine.request(t.ids.echo).await.unwrap(), draft);
}

#[tokio::test]
async fn scripts_run_from_collection_to_request_sharing_locals() {
    let (t, id) = order_team().await;
    let d = t.ok(id).await;
    assert_eq!(
        log_texts(&d.script_logs),
        [
            "pre collection",
            "pre folder",
            "pre request",
            "v from folder",
            "post collection",
            "post folder",
            "post request"
        ]
    );
}

#[tokio::test]
async fn echo_user_tests_in_run_order() {
    let t = trusted().await;
    let d = t.ok(t.ids.echo).await;
    assert_eq!(
        verdicts(&d.tests),
        pass(&["collection ok", "echoes name", "status 200"])
    );
    let owners: Vec<&str> = d.tests.iter().map(|t| t.owner.as_str()).collect();
    assert_eq!(
        owners,
        [
            "Team API",
            "Team API / Users / Echo user",
            "Team API / Users / Echo user"
        ]
    );
}

#[tokio::test]
async fn request_without_scripts_runs_no_job() {
    // Control: under the starved limits any script job fails.
    let echo = scripted(request("Lab echo", "GET", &at("/plain")), pre("1;"));
    let lab_echo = echo.id;
    let t = lab_with(starved(), vec![echo]).await;
    let (code, _) = script_err(t.send(lab_echo).await);
    assert!(code.starts_with("script."), "{code}");

    let d = t.ok(t.ids.ping).await;
    assert_eq!(d.response.status, 200);
    assert!(d.tests.is_empty());
    assert!(d.script_logs.is_empty());
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}

#[tokio::test]
async fn gui_and_execute_agree_on_wire_tests_and_logs() {
    let r = scripted(
        request("Same", "GET", &at("/plain")),
        both(
            "pm.request.headers.add({key: \"X-Pre\", value: \"p\"});",
            "pm.test(\"same\", () => pm.response.to.have.status(200)); console.log(\"seen\");",
        ),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    let v = view(&t, id).await;
    assert_eq!(
        wire(v.sent.as_ref().expect("view without sent")),
        wire(&d.sent)
    );
    assert_eq!(verdicts(&v.tests), verdicts(&d.tests));
    assert_eq!(verdicts(&v.tests), pass(&["same"]));
    assert_eq!(log_texts(&v.script_logs), log_texts(&d.script_logs));
    assert_eq!(log_texts(&v.script_logs), ["seen"]);
}

#[tokio::test]
async fn console_entry_holds_the_redacted_script_log() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    let entry = console_of(&t.engine, t.ids.echo);
    assert_eq!(log_texts(&entry.script_logs), ["lastUser = \"Sendrook\""]);

    let r = scripted(
        request("Leaky log", "GET", &at("/plain")),
        post("console.log(\"tok\", pm.environment.get(\"token\"));"),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(log_texts(&d.script_logs), ["tok ***"]);
    assert_eq!(
        log_texts(&console_of(&t.engine, id).script_logs),
        ["tok ***"]
    );
}

/// A chain without scripts when the send starts never runs scripts that show up while
/// its dependency is on the wire: the workspace was never asked about them.
#[tokio::test]
async fn scripts_added_after_the_trust_gate_do_not_run() {
    let dep = request("Slow dep", "GET", &at("/slow"));
    let main = with_headers(
        request("After dep", "GET", &at("/plain")),
        &[("X-S", "{{response(\"Slow dep\", \"missing\").status}}")],
    );
    let id = main.id;
    let t = team_with(TeamOptions::default(), |ws, _| add_lab(ws, vec![dep, main])).await;
    let send = t.send_mode(id, sendrook_model::UntrustedScripts::Ask);
    let edit = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let added = both(
            r#"console.log("pre ran");"#,
            r#"pm.test("post ran", () => {});"#,
        );
        t.engine
            .edit_request(id, RequestEdit::Scripts(added))
            .await
            .unwrap();
    };
    let (sent, ()) = tokio::join!(send, edit);
    let d = done(sent.expect("the send goes on without asking"));
    assert_eq!(d.response.status, 200);
    assert!(d.script_logs.is_empty(), "{:?}", d.script_logs);
    assert!(d.tests.is_empty(), "{:?}", d.tests);
    assert_eq!(t.server.last().header("x-s").as_deref(), Some("200"));
}
