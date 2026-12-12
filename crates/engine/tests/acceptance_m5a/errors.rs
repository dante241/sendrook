//! Script failures: pre-request errors stop the send, post-response errors become
//! warnings, limits, and secret masking of test names, errors and messages (AC-11).

use sendrook_engine::CancellationToken;
use sendrook_model::{ConsoleOutcome, SendContext};

use crate::support::*;

#[tokio::test]
async fn ac11_a_pre_request_error_with_phase_line_message_location() {
    let t = trusted().await;
    let (code, args) = script_err(t.send(t.ids.broken).await);
    assert_eq!(code, "script.error");
    assert_eq!(args.get("phase").map(String::as_str), Some("prerequest"));
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert_eq!(args.get("message").map(String::as_str), Some("Error: boom"));
    assert_eq!(
        args.get("location").map(String::as_str),
        Some("Team API / Broken")
    );
}

#[tokio::test]
async fn ac11_b_failed_pre_request_sends_nothing_and_logs_a_failed_entry() {
    let t = trusted().await;
    let _ = t.send(t.ids.broken).await;
    assert_eq!(t.server.count(), 0);
    let entry = console_of(&t.engine, t.ids.broken);
    assert_eq!(entry.outcome, ConsoleOutcome::Failed);
    assert_eq!(
        entry.error.as_ref().map(|e| e.code.as_str()),
        Some("script.error")
    );
}

#[tokio::test]
async fn ac11_c_post_response_error_is_a_warning() {
    let t = trusted().await;
    let d = t.ok(t.ids.post_broken).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(verdicts(&d.tests), pass(&["collection ok", "first"]));
    let w = with_code(&d.warnings, "script.error");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "phase"), Some("test"));
    assert_eq!(arg(w[0], "message"), Some("Error: late"));
}

#[tokio::test]
async fn ac11_d_timeout_and_memory_limits() {
    let t = team_with(
        TeamOptions {
            limits: short_limits(300),
            ..TeamOptions::default()
        },
        |_, _| {},
    )
    .await;
    t.trust().await;
    let (code, args) = script_err(t.send(t.ids.looping).await);
    assert_eq!(code, "script.timeout");
    assert_eq!(args.get("limit_ms").map(String::as_str), Some("300"));

    let t = trusted().await;
    let (code, args) = script_err(t.send(t.ids.hog).await);
    assert_eq!(code, "script.memory");
    assert_eq!(args.get("limit_mb").map(String::as_str), Some("64"));
}

#[tokio::test]
async fn ac11_e_post_response_timeout_keeps_the_response() {
    let mut id = None;
    let t = team_with(
        TeamOptions {
            limits: short_limits(300),
            ..TeamOptions::default()
        },
        |ws, _| {
            let r = scripted(
                request("Slow post", "GET", &at("/plain")),
                post("while (true) {}"),
            );
            id = Some(r.id);
            add_lab(ws, vec![r]);
        },
    )
    .await;
    t.trust().await;
    let d = t.ok(id.unwrap()).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(
        with_code(&d.warnings, "script.timeout").len(),
        1,
        "{:?}",
        d.warnings
    );
}

#[tokio::test]
async fn ac11_f_secret_values_masked_in_tests_errors_and_messages() {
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
    let view = t
        .engine
        .send_for_tab(
            "tab-1",
            post_id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    assert!(!dump(&view).contains(SECRET));

    let (code, args) = script_err(t.send(pre_id).await);
    assert_eq!(code, "script.error");
    assert!(!dump(&args).contains(SECRET), "{args:?}");
    assert!(!dump(&console_of(&t.engine, pre_id)).contains(SECRET));
}
