//! Pre-request writes apply right after the phase, so the same send resolves them.
//!
//! Clause map:
//! - AC-29.a: `Env chain` → server gets query `fresh=f-1` (environment, new row) and `cv=c-1`
//!   (collection overlay) in that very send
//! - AC-29.b: secret row `token` changed by pre-request → header `x-token: s3-new` in the same
//!   send; secret store has `s3-new`; the `SentRequest` of the console entry and of the
//!   history entry show `***` (the in-memory Sent tab keeps the real wire value)
//! - AC-29.c: strict + `Echo user` → 200, no `template.undefined` for `page`; strict + a request
//!   with `{{nope}}` no script sets → still the strict `Err`, server gets nothing
//! - AC-29.d: a pre-request that fails after `set` → nothing sent, no write applied
//!   (environment / `local.yaml` unchanged)

use crate::scripts_vars_support;

use scripts_vars_support::*;

#[tokio::test]
async fn ac29_a_pre_request_writes_resolve_in_the_same_send() {
    let t = trusted().await;
    t.ok(t.ids.env_chain).await;
    assert_eq!(last_echo_query(&t, "fresh").as_deref(), Some("f-1"));
    assert_eq!(last_echo_query(&t, "cv").as_deref(), Some("c-1"));
}

#[tokio::test]
async fn ac29_b_secret_changed_before_the_send_is_used_and_masked() {
    let t = trusted().await;
    let d = view(&t, t.ids.env_chain).await;
    assert_eq!(last_echo_header(&t, "x-token").as_deref(), Some("s3-new"));
    assert_eq!(t.secret("token").as_deref(), Some("s3-new"));
    let sent = d.sent.as_ref().expect("sent request");
    assert_eq!(sent_header(sent, "X-Token").as_deref(), Some("s3-new"));
    t.engine.history_idle().await;
    let history_id = d.history_id.expect("recorded in history");
    let entry = t.engine.history_get(history_id).await.unwrap();
    let stored = entry.sent.as_ref().expect("history keeps the sent request");
    let stored = sent_header(stored, "X-Token").expect("X-Token in history");
    assert!(
        !stored.contains("s3-new") && stored.contains("***"),
        "{stored}"
    );
    let console = console_header(&console_of(&t.engine, t.ids.env_chain), "X-Token");
    assert!(
        !console.contains("s3-new") && console.contains("***"),
        "{console}"
    );
}

#[tokio::test]
async fn ac29_c_strict_checks_after_the_pre_request_scripts() {
    let nope = echo_query("Nope", "n={{nope}}");
    let nope_id = nope.id;
    let t = trusted_lab(vec![nope]).await;
    let d = done(t.send_ctx(t.ids.echo, strict_ctx()).await.unwrap());
    assert_eq!(d.response.status, 200);
    let undefined = with_code(&d.warnings, "template.undefined");
    assert!(
        undefined.iter().all(|w| arg(w, "name") != Some("page")),
        "{:?}",
        d.warnings
    );
    let count = t.server.count();
    let r = t.send_ctx(nope_id, strict_ctx()).await;
    assert_eq!(err_code(r), "template.strict");
    assert_eq!(t.server.count(), count);
}

#[tokio::test]
async fn ac29_d_failed_pre_request_applies_no_write() {
    let half = plain(
        "Half",
        pre("pm.environment.set(\"lastUser\", \"X\");\nthrow new Error(\"stop\");"),
    );
    let id = half.id;
    let t = trusted_lab(vec![half]).await;
    let local = t.local_yaml();
    let env = env_files(&t);
    let count = t.server.count();
    let (code, _) = script_err(t.send(id).await);
    assert_eq!(code, "script.error");
    assert_eq!(t.server.count(), count);
    assert!(!t.dev_values().await.contains_key("lastUser"));
    assert_eq!(t.local_yaml(), local);
    assert_eq!(env_files(&t), env);
}
