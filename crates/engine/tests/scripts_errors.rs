//! Script failures (pre-request errors stop the send, post-response errors become
//! warnings, limits, secret masking) and the trust gate of a send.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-11.a | `pre_request_error_carries_phase_line_message_location` |
//! | AC-11.b | `failed_pre_request_sends_nothing_and_fails_the_console_entry` |
//! | AC-11.c | `post_response_error_keeps_response_and_earlier_tests` |
//! | AC-11.d (+ en/vi strings render the limit) | `pre_request_limits_report_their_limit` |
//! | AC-11.e | `post_response_timeout_keeps_the_response` |
//! | AC-11.f | `secrets_masked_in_tests_errors_and_messages` |
//! | AC-15.a | `ask_on_unknown_fails_before_any_network` |
//! | AC-15.b | `scripted_dependency_asks_before_it_is_sent` |
//! | AC-15.c, AC-15.d | `denied_or_skip_sends_without_any_script` |
//! | AC-15.e | `request_without_scripts_never_asks` |

use crate::scripts_support;

use scripts_support::*;
use std::collections::BTreeMap;

use sendrook_engine::i18n::Translator;
use sendrook_model::{ConsoleOutcome, TrustDecision, UntrustedScripts};

#[tokio::test]
async fn pre_request_error_carries_phase_line_message_location() {
    let t = trusted().await;
    let (code, args) = script_err(t.send(t.ids.broken).await);
    assert_eq!(code, "script.error");
    let get = |k: &str| args.get(k).map(String::as_str);
    assert_eq!(get("phase"), Some("prerequest"));
    assert_eq!(get("line"), Some("1"));
    assert_eq!(get("message"), Some("Error: boom"));
    assert_eq!(get("location"), Some("Team API / Broken"));
}

#[tokio::test]
async fn failed_pre_request_sends_nothing_and_fails_the_console_entry() {
    let t = trusted().await;
    assert!(t.send(t.ids.broken).await.is_err());
    assert_eq!(t.server.count(), 0);
    let entry = console_of(&t.engine, t.ids.broken);
    assert_eq!(entry.outcome, ConsoleOutcome::Failed);
    let error = entry.error.expect("entry without error");
    assert_eq!(error.code, "script.error");
}

#[tokio::test]
async fn post_response_error_keeps_response_and_earlier_tests() {
    let t = trusted().await;
    let d = t.ok(t.ids.post_broken).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(verdicts(&d.tests), pass(&["collection ok", "first"]));
    let w = with_code(&d.warnings, "script.error");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "phase"), Some("test"));
    assert_eq!(arg(w[0], "message"), Some("Error: late"));
    assert_eq!(arg(w[0], "location"), Some("Team API / Post broken"));
}

#[tokio::test]
async fn pre_request_limits_report_their_limit() {
    let t = lab_with(short_limits(300), vec![]).await;
    let (code, args) = script_err(t.send(t.ids.looping).await);
    assert_eq!(code, "script.timeout");
    assert_eq!(args.get("phase").map(String::as_str), Some("prerequest"));
    assert_eq!(args.get("limit_ms").map(String::as_str), Some("300"));
    assert_eq!(t.server.count(), 0);
    assert_renders(&code, &args, "300");

    let t = trusted().await;
    let (code, args) = script_err(t.send(t.ids.hog).await);
    assert_eq!(code, "script.memory");
    assert_eq!(args.get("limit_mb").map(String::as_str), Some("64"));
    assert_eq!(t.server.count(), 0);
    assert_renders(&code, &args, "64");
}

/// The en and vi strings of `code` show the limit and no unfilled placeholder.
fn assert_renders(code: &str, args: &BTreeMap<String, String>, limit: &str) {
    for lang in ["en", "vi"] {
        let text = Translator::new(lang).error(code, args);
        assert!(
            text.contains(limit) && !text.contains('{'),
            "{lang}: {text}"
        );
    }
}

#[tokio::test]
async fn post_response_timeout_keeps_the_response() {
    let r = scripted(
        request("Slow post", "GET", &at("/plain")),
        post("while (true) {}"),
    );
    let id = r.id;
    let t = lab_with(short_limits(300), vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.response.status, 200);
    let w = with_code(&d.warnings, "script.timeout");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "phase"), Some("test"));
}

#[tokio::test]
async fn secrets_masked_in_tests_errors_and_messages() {
    let leaky_post = scripted(
        request("Leaky post", "GET", &at("/plain")),
        post(concat!(
            "pm.test(\"tok \" + pm.environment.get(\"token\"), () => pm.expect(pm.environment.get(\"token\")).to.equal(\"x\"));\n",
            "throw new Error(pm.environment.get(\"token\"));",
        )),
    );
    let leaky_pre = scripted(
        request("Leaky pre", "GET", &at("/plain")),
        pre(r#"throw new Error("tok " + pm.environment.get("token"));"#),
    );
    let (post_id, pre_id) = (leaky_post.id, leaky_pre.id);
    let t = trusted_lab(vec![leaky_post, leaky_pre]).await;

    let d = t.ok(post_id).await;
    assert_eq!(d.tests.len(), 1, "{:?}", d.tests);
    assert_eq!(d.tests[0].name, "tok ***");
    assert!(!d.tests[0].passed);
    assert!(!dump(&d.tests[0].error).contains(SECRET));
    let w = with_code(&d.warnings, "script.error");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "message"), Some("Error: ***"));
    assert!(!dump(&console_of(&t.engine, post_id)).contains(SECRET));
    assert!(!dump(&view(&t, post_id).await).contains(SECRET));

    let (code, args) = script_err(t.send(pre_id).await);
    assert_eq!(code, "script.error");
    assert_eq!(
        args.get("message").map(String::as_str),
        Some("Error: tok ***")
    );
    assert!(!dump(&console_of(&t.engine, pre_id)).contains(SECRET));
}

#[tokio::test]
async fn ask_on_unknown_fails_before_any_network() {
    let t = team().await;
    let e = t
        .send_mode(t.ids.echo, UntrustedScripts::Ask)
        .await
        .expect_err("expected trust_required");
    assert_eq!(e.code(), "workspace.trust_required");
    let args = e.args();
    let get = |k: &str| args.get(k).map(String::as_str);
    assert_eq!(get("total"), Some("16"));
    assert_eq!(get("collection"), Some("true"));
    assert_eq!(get("folders"), Some("1"));
    assert_eq!(get("requests"), Some("11"));
    assert_eq!(get("origin"), Some("git"));
    assert_eq!(get("name"), Some("team-api"));
    assert_eq!(t.server.count(), 0);
}

#[tokio::test]
async fn scripted_dependency_asks_before_it_is_sent() {
    // `Lab me` has no script of its own; its dependency `Login` does.
    let me = with_headers(
        request("Lab me", "GET", &at("/me")),
        &[(
            "Authorization",
            r#"Bearer {{response("Team API/Login", "missing").body.token}}"#,
        )],
    );
    let id = me.id;
    let t = team_with(TeamOptions::default(), |ws, _| add_lab(ws, vec![me])).await;
    let r = t.send_mode(id, UntrustedScripts::Ask).await;
    assert_eq!(err_code(r), "workspace.trust_required");
    assert_eq!(t.server.count(), 0);
}

fn assert_skipped(t: &Team, d: &Done) {
    let hit = hits_on(&t.server, "/echo").pop().expect("no /echo request");
    assert!(hit.header("x-trace").is_none());
    assert!(d.tests.is_empty());
    assert!(d.script_logs.is_empty());
    let w = with_code(&d.warnings, "script.skipped_untrusted");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "count"), Some("5"));
}

#[tokio::test]
async fn denied_or_skip_sends_without_any_script() {
    let t = team().await;
    t.engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    let d = done(
        t.send_mode(t.ids.echo, UntrustedScripts::Ask)
            .await
            .unwrap(),
    );
    assert_skipped(&t, &d);

    let t = team().await;
    let d = done(
        t.send_mode(t.ids.echo, UntrustedScripts::Skip)
            .await
            .unwrap(),
    );
    assert_skipped(&t, &d);

    // `Run` runs the scripts of an unknown workspace.
    let t = team().await;
    let d = done(
        t.send_mode(t.ids.echo, UntrustedScripts::Run)
            .await
            .unwrap(),
    );
    assert_eq!(
        verdicts(&d.tests),
        pass(&["collection ok", "echoes name", "status 200"])
    );
}

#[tokio::test]
async fn request_without_scripts_never_asks() {
    let t = team().await;
    let d = done(
        t.send_mode(t.ids.ping, UntrustedScripts::Ask)
            .await
            .unwrap(),
    );
    assert_eq!(d.response.status, 200);
    assert!(d.tests.is_empty());
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}
