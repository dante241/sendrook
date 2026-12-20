//! Where script variable writes go: environment values on this machine, secrets in the
//! secret store, collection/global writes as a session overlay.
//!
//! Clause map:
//! - AC-09.f: the second send of `Echo user` → `x-trace: t-2`
//! - AC-10.a: after `Echo user` → `local.yaml` `env_values[Development].lastUser = "Sendrook"`;
//!   `environments/*` files unchanged
//! - AC-10.b: new key `pm.environment.set("fresh", "1")` → in `env_values`; next send `{{fresh}}` = 1
//! - AC-10.c: secret row `token` → secret store has `new`; `local.yaml` does not contain `new`
//! - AC-10.d: `unset("lastUser")` → key gone from `env_values`, next send uses the shared value
//! - AC-10.e: no environment selected → nothing written + warning `script.no_environment {location}`
//! - AC-10.f: `calls` 1 then 2 over two sends; `_collection.yaml` keeps 0; new engine → 1 again
//! - AC-10.g: `pm.globals.set` is a session overlay; `sendrook.yaml` unchanged
//! - AC-10.h: `pm.variables.set` does not outlive the send
//! - AC-10.i: environment writes → `vars_revision` +1 and exactly one vars event for the phase;
//!   pre and post both writing → +2 and two events
//! - AC-27.b: imported `Old API` trusted then sent → `tests = [is 200 ✓]`, `env_values.seen = 1`

use crate::scripts_vars_support;

use std::fs;

use scripts_vars_support::*;
use sendrook_model::UntrustedScripts;
use sendrook_script::Limits;

#[tokio::test]
async fn ac09_f_second_send_sees_the_collection_counter() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    t.ok(t.ids.echo).await;
    assert_eq!(last_echo_header(&t, "x-trace").as_deref(), Some("t-2"));
}

#[tokio::test]
async fn ac10_a_environment_write_lands_in_local_yaml_only() {
    let t = trusted().await;
    let env_before = env_files(&t);
    t.ok(t.ids.echo).await;
    assert_eq!(
        t.dev_values().await.get("lastUser").map(String::as_str),
        Some("Sendrook")
    );
    assert_eq!(env_files(&t), env_before);
}

#[tokio::test]
async fn ac10_b_new_environment_key_reaches_the_next_send() {
    let set = plain("Set fresh", post(r#"pm.environment.set("fresh", "1");"#));
    let read = echo_query("Read fresh", "f={{fresh}}");
    let (set_id, read_id) = (set.id, read.id);
    let t = trusted_lab(vec![set, read]).await;
    t.ok(set_id).await;
    assert_eq!(
        t.dev_values().await.get("fresh").map(String::as_str),
        Some("1")
    );
    t.ok(read_id).await;
    assert_eq!(last_echo_query(&t, "f").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_c_secret_row_goes_to_the_secret_store() {
    let set = plain("Set token", post(r#"pm.environment.set("token", "new");"#));
    let id = set.id;
    let t = trusted_lab(vec![set]).await;
    t.ok(id).await;
    assert_eq!(t.secret("token").as_deref(), Some("new"));
    assert!(!t.local_yaml().contains("new"), "{}", t.local_yaml());
}

#[tokio::test]
async fn ac10_d_unset_drops_the_machine_value() {
    let unset = plain("Unset", post(r#"pm.environment.unset("lastUser");"#));
    let show = echo_query("Show", "u={{lastUser}}");
    let (unset_id, show_id) = (unset.id, show.id);
    let t = trusted_lab(vec![unset, show]).await;
    t.ok(t.ids.echo).await;
    assert!(t.dev_values().await.contains_key("lastUser"));
    t.ok(unset_id).await;
    assert!(!t.dev_values().await.contains_key("lastUser"));
    t.ok(show_id).await;
    // The shared value of `lastUser` in `Development` is "".
    assert_eq!(last_echo_query(&t, "u").as_deref(), Some(""));
}

#[tokio::test]
async fn ac10_e_no_environment_writes_nothing_and_warns() {
    let mut id = None;
    let options = TeamOptions {
        select_env: false,
        ..TeamOptions::default()
    };
    let t = team_with(options, |ws, _| {
        let base = ws.environments[0].variables[0].value.clone();
        let r = scripted(
            request("No env", "GET", &format!("{base}/plain")),
            post(r#"pm.environment.set("x", "1");"#),
        );
        id = Some(r.id);
        add_lab(ws, vec![r]);
    })
    .await;
    t.trust().await;
    let files_before = t.files();
    let d = t.ok(id.unwrap()).await;
    let warned = with_code(&d.warnings, "script.no_environment");
    assert_eq!(warned.len(), 1, "{:?}", d.warnings);
    assert!(
        arg(warned[0], "location").is_some_and(|l| !l.is_empty()),
        "{:?}",
        warned[0]
    );
    assert!(t.local().await.env_values.is_empty());
    assert_eq!(t.files(), files_before);
}

#[tokio::test]
async fn ac10_f_collection_variables_live_for_the_session() {
    let t = trusted().await;
    let collection_file = find_meta_file(t.root(), "_collection.yaml", "Team API");
    let before = fs::read(&collection_file).unwrap();
    t.ok(t.ids.echo).await;
    assert_eq!(last_echo_header(&t, "x-trace").as_deref(), Some("t-1"));
    t.ok(t.ids.echo).await;
    assert_eq!(last_echo_header(&t, "x-trace").as_deref(), Some("t-2"));
    assert_eq!(fs::read(&collection_file).unwrap(), before);

    let engine = t.reopen(Limits::default()).await;
    send_with(&engine, t.ids.echo).await;
    assert_eq!(last_echo_header(&t, "x-trace").as_deref(), Some("t-1"));
}

#[tokio::test]
async fn ac10_g_globals_live_for_the_session() {
    let set = plain("Set global", post(r#"pm.globals.set("g", "1");"#));
    let read = echo_query("Read global", "g={{g}}");
    let (set_id, read_id) = (set.id, read.id);
    let t = trusted_lab(vec![set, read]).await;
    let manifest = fs::read(t.root().join("sendrook.yaml")).unwrap();
    t.ok(set_id).await;
    t.ok(read_id).await;
    assert_eq!(last_echo_query(&t, "g").as_deref(), Some("1"));
    assert_eq!(fs::read(t.root().join("sendrook.yaml")).unwrap(), manifest);

    let engine = t.reopen(Limits::default()).await;
    send_with(&engine, read_id).await;
    assert_ne!(last_echo_query(&t, "g").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_h_local_variables_end_with_the_send() {
    let set = plain("Set local", pre(r#"pm.variables.set("lv", "1");"#));
    let read = echo_query("Read local", "lv={{lv}}");
    let (set_id, read_id) = (set.id, read.id);
    let t = trusted_lab(vec![set, read]).await;
    t.ok(set_id).await;
    t.ok(read_id).await;
    assert_ne!(last_echo_query(&t, "lv").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_i_one_revision_and_one_event_for_a_phase_with_writes() {
    let set = plain(
        "Env twice",
        post(r#"pm.environment.set("one", "1"); pm.environment.set("two", "2");"#),
    );
    let id = set.id;
    let t = trusted_lab(vec![set]).await;
    let before = t.engine.environments().await.unwrap().revision;
    let mut rx = t.engine.subscribe();
    t.ok(id).await;
    assert_eq!(t.engine.environments().await.unwrap().revision, before + 1);
    assert_eq!(vars_events_above(&mut rx, before).await, 1);
}

#[tokio::test]
async fn ac10_i_pre_and_post_writes_bump_once_per_phase() {
    let set = plain(
        "Env both phases",
        both(
            r#"pm.environment.set("one", "1");"#,
            r#"pm.environment.set("two", "2");"#,
        ),
    );
    let id = set.id;
    let t = trusted_lab(vec![set]).await;
    let before = t.engine.environments().await.unwrap().revision;
    let mut rx = t.engine.subscribe();
    t.ok(id).await;
    assert_eq!(t.engine.environments().await.unwrap().revision, before + 2);
    assert_eq!(vars_events_above(&mut rx, before).await, 2);
}

#[tokio::test]
async fn ac27_b_trusted_postman_import_runs_and_writes() {
    let t = team().await;
    import_all(
        &t.engine,
        OLD_POSTMAN.as_bytes(),
        "old.postman_collection.json",
    )
    .await;
    let get = saved_request(&t, "Get");
    t.trust().await;
    let d = done(t.send_mode(get, UntrustedScripts::Ask).await.unwrap());
    assert_eq!(verdicts(&d.tests), pass(&["is 200"]));
    assert_eq!(
        t.dev_values().await.get("seen").map(String::as_str),
        Some("1")
    );
}
