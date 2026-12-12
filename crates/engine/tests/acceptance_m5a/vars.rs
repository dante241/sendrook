//! Where script variable writes go (AC-10) and pre-request writes used by the same send
//! (AC-29).

use std::collections::BTreeMap;
use std::fs;

use sendrook_model::Id;
use tokio::sync::broadcast::error::TryRecvError;

use crate::support::*;

fn env_files(t: &Team) -> BTreeMap<String, Vec<u8>> {
    t.files()
        .into_iter()
        .filter(|(k, _)| k.starts_with("environments/"))
        .collect()
}

/// `POST {{baseUrl}}/echo?<query>` without scripts, for reading what a later send resolves.
fn echo_query(name: &str, query: &str) -> sendrook_model::Request {
    json_body(request(name, "POST", &at(&format!("/echo?{query}"))), "{}")
}

fn last_query(t: &Team, key: &str) -> Option<String> {
    query_of(&hits_on(&t.server, "/echo").pop().unwrap(), key)
}

#[tokio::test]
async fn ac10_a_environment_write_goes_to_local_yaml_only() {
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
async fn ac10_b_new_environment_key_is_used_by_the_next_send() {
    let set = scripted(
        request("Set fresh", "GET", &at("/plain")),
        post(r#"pm.environment.set("fresh", "1");"#),
    );
    let (set_id, use_req) = (set.id, echo_query("Use fresh", "f={{fresh}}"));
    let use_id = use_req.id;
    let t = trusted_lab(vec![set, use_req]).await;
    t.ok(set_id).await;
    assert_eq!(
        t.dev_values().await.get("fresh").map(String::as_str),
        Some("1")
    );
    t.ok(use_id).await;
    assert_eq!(last_query(&t, "f").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_c_secret_row_write_goes_to_the_secret_store() {
    let set = scripted(
        request("Set token", "GET", &at("/plain")),
        post(r#"pm.environment.set("token", "new");"#),
    );
    let id = set.id;
    let t = trusted_lab(vec![set]).await;
    t.ok(id).await;
    assert_eq!(t.secret("token").as_deref(), Some("new"));
    assert!(!t.local_yaml().contains("new"), "{}", t.local_yaml());
}

#[tokio::test]
async fn ac10_d_unset_removes_the_local_value() {
    let unset = scripted(
        request("Unset", "GET", &at("/plain")),
        post(r#"pm.environment.unset("lastUser");"#),
    );
    let (unset_id, show) = (unset.id, echo_query("Show", "u={{lastUser}}"));
    let show_id = show.id;
    let t = trusted_lab(vec![unset, show]).await;
    t.ok(t.ids.echo).await;
    assert!(t.dev_values().await.contains_key("lastUser"));
    t.ok(unset_id).await;
    assert!(!t.dev_values().await.contains_key("lastUser"));
    t.ok(show_id).await;
    assert_eq!(last_query(&t, "u").as_deref(), Some(""));
}

#[tokio::test]
async fn ac10_e_no_selected_environment_writes_nothing_and_warns() {
    let mut id = None;
    let t = team_with(
        TeamOptions {
            select_env: false,
            ..TeamOptions::default()
        },
        |ws, _| {
            let base = ws.environments[0].variables[0].value.clone();
            let r = scripted(
                request("No env", "GET", &format!("{base}/plain")),
                post(r#"pm.environment.set("x", "1");"#),
            );
            id = Some(r.id);
            add_lab(ws, vec![r]);
        },
    )
    .await;
    t.trust().await;
    let files_before = t.files();
    let d = t.ok(id.unwrap()).await;
    let warned = with_code(&d.warnings, "script.no_environment");
    assert_eq!(warned.len(), 1, "{:?}", d.warnings);
    assert!(arg(warned[0], "location").is_some_and(|l| !l.is_empty()));
    assert!(t.local().await.env_values.is_empty());
    assert_eq!(t.files(), files_before);
}

#[tokio::test]
async fn ac10_f_collection_variables_are_a_session_overlay() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    t.ok(t.ids.echo).await;
    let traces: Vec<Option<String>> = hits_on(&t.server, "/echo")
        .iter()
        .map(|h| h.header("x-trace"))
        .collect();
    assert_eq!(traces, [Some("t-1".to_string()), Some("t-2".to_string())]);
    let team_file = yaml(&find_meta_file(t.root(), "_collection.yaml", "Team API"));
    let calls = team_file["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == "calls")
        .unwrap();
    assert_eq!(calls["value"], "0");

    let engine = t.reopen(sendrook_script::Limits::default()).await;
    done(
        engine
            .execute(
                t.ids.echo,
                sendrook_model::SendContext::default(),
                sendrook_engine::CancellationToken::new(),
            )
            .await
            .unwrap(),
    );
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-trace").as_deref(), Some("t-1"));
}

#[tokio::test]
async fn ac10_g_globals_are_a_session_overlay() {
    let set = scripted(
        request("Set global", "GET", &at("/plain")),
        post(r#"pm.globals.set("g", "1");"#),
    );
    let (set_id, use_req) = (set.id, echo_query("Use global", "g={{g}}"));
    let use_id = use_req.id;
    let t = trusted_lab(vec![set, use_req]).await;
    let manifest = fs::read(t.root().join("sendrook.yaml")).unwrap();
    t.ok(set_id).await;
    t.ok(use_id).await;
    assert_eq!(last_query(&t, "g").as_deref(), Some("1"));
    assert_eq!(fs::read(t.root().join("sendrook.yaml")).unwrap(), manifest);

    let engine = t.reopen(sendrook_script::Limits::default()).await;
    engine
        .execute(
            use_id,
            sendrook_model::SendContext::default(),
            sendrook_engine::CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_ne!(last_query(&t, "g").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_h_local_variables_do_not_outlive_the_send() {
    let set = scripted(
        request("Set local", "GET", &at("/plain")),
        pre(r#"pm.variables.set("lv", "1");"#),
    );
    let (set_id, use_req) = (set.id, echo_query("Use local", "lv={{lv}}"));
    let use_id = use_req.id;
    let t = trusted_lab(vec![set, use_req]).await;
    t.ok(set_id).await;
    t.ok(use_id).await;
    assert_ne!(last_query(&t, "lv").as_deref(), Some("1"));
}

#[tokio::test]
async fn ac10_i_environment_write_bumps_vars_revision_once_per_phase() {
    let set = scripted(
        request("Env once", "GET", &at("/plain")),
        post(r#"pm.environment.set("once", "1");"#),
    );
    let id: Id = set.id;
    let t = trusted_lab(vec![set]).await;
    let before = t.engine.environments().await.unwrap().revision;
    let mut rx = t.engine.subscribe();
    t.ok(id).await;
    let after = t.engine.environments().await.unwrap().revision;
    assert_eq!(after, before + 1);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let mut vars_events = 0;
    loop {
        match rx.try_recv() {
            Ok(e) if e.vars_revision > before => vars_events += 1,
            Ok(_) => {}
            Err(TryRecvError::Lagged(_)) => {}
            Err(_) => break,
        }
    }
    assert_eq!(vars_events, 1);
}

#[tokio::test]
async fn ac29_a_pre_request_writes_resolve_in_the_same_send() {
    let t = trusted().await;
    t.ok(t.ids.env_chain).await;
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(query_of(&hit, "fresh").as_deref(), Some("f-1"));
    assert_eq!(query_of(&hit, "cv").as_deref(), Some("c-1"));
}

#[tokio::test]
async fn ac29_b_secret_changed_by_pre_request_used_and_masked() {
    let t = trusted().await;
    let d = t.ok(t.ids.env_chain).await;
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-token").as_deref(), Some("s3-new"));
    assert_eq!(t.secret("token").as_deref(), Some("s3-new"));
    let sent = &sent_header(&d.sent, "X-Token").value;
    assert!(!sent.contains("s3-new") && sent.contains("***"), "{sent}");
    let console = console_header(&console_of(&t.engine, t.ids.env_chain), "X-Token");
    assert!(
        !console.contains("s3-new") && console.contains("***"),
        "{console}"
    );
}

#[tokio::test]
async fn ac29_c_strict_runs_after_pre_request() {
    let nope = echo_query("Nope", "n={{nope}}");
    let nope_id = nope.id;
    let t = trusted_lab(vec![nope]).await;
    let d = done(t.send_ctx(t.ids.echo, strict_ctx()).await.unwrap());
    assert_eq!(d.response.status, 200);
    assert!(
        with_code(&d.warnings, "template.undefined")
            .iter()
            .all(|w| arg(w, "name") != Some("page")),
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
    let r = scripted(
        request("Half", "GET", &at("/plain")),
        pre("pm.environment.set(\"lastUser\", \"X\");\nthrow new Error(\"stop\");"),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let local = t.local_yaml();
    let count = t.server.count();
    let (code, _) = script_err(t.send(id).await);
    assert_eq!(code, "script.error");
    assert_eq!(t.server.count(), count);
    assert!(!t.dev_values().await.contains_key("lastUser"));
    assert_eq!(t.local_yaml(), local);
}
