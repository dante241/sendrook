//! Secret values a script can reach stay masked in what a send keeps: the console
//! entry, the response view, script logs and errors, and the history database. The
//! in-memory wire copy of the send (`ResponseView.sent`) keeps the real values.

use crate::history_scripts_support;

use history_scripts_support::*;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{Id, ResponseView, SendContext, Variables};

const PROMPTED: &str = "pr0mpt-answer";
const FROM_ENV_FILE: &str = "env-f1le-value";
const OVERRIDE: &str = "cl1-override";
const WRITTEN: &str = "wr1tten-k3y";
const COLLECTION_SET: &str = "c0llection-k3y";
const GLOBAL_SET: &str = "gl0bal-k3y";

fn vars(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// A send context with a prompt answer, an env-file value and a `--var` override.
fn layered_ctx() -> SendContext {
    SendContext {
        prompt_answers: vars(&[("pw", PROMPTED)]),
        env_file_vars: vars(&[("filed", FROM_ENV_FILE)]),
        overrides: vars(&[("cli", OVERRIDE)]),
        ..SendContext::default()
    }
}

async fn tab_send_ctx(engine: &Engine, id: Id, ctx: SendContext) -> ResponseView {
    engine
        .send_for_tab("tab-1", id, ctx, CancellationToken::new())
        .await
        .unwrap()
        .expect("a response view")
}

/// A JS expression giving `value` without spelling it out, so the script source
/// (kept in history with the request) never holds it.
fn js(value: &str) -> String {
    let (a, b) = value.split_at(value.len() / 2);
    format!(r#""{a}" + "{b}""#)
}

fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

/// None of `values` shows in the view, the console entry or the history files of the
/// tab send that gave `view`.
async fn masked_everywhere(t: &Team, id: Id, view: &ResponseView, values: &[&str]) {
    stored(&t.engine, view).await;
    let (view_text, entry) = (dump(&(&view.script_logs, &view.tests, &view.warnings)), {
        dump(&console_of(&t.engine, id))
    });
    let history = history_bytes(t.data.path());
    assert!(!history.is_empty());
    for v in values {
        assert!(!view_text.contains(v), "the view shows {v}: {view_text}");
        assert!(!entry.contains(v), "the console entry shows {v}: {entry}");
        assert!(!holds(&history, v), "the history database holds {v}");
    }
}

/// Script output masks what the console entry of the same send masks: prompt answers
/// are secret, plain env-file and `--var` values are not.
#[tokio::test]
async fn pre_request_log_masks_what_the_console_entry_masks() {
    let r = scripted(
        request("Log layers", "GET", &at("/plain?c={{cli}}&f={{filed}}")),
        pre(concat!(
            r#"console.log("p", pm.variables.get("pw"), "f", pm.variables.get("filed"), "#,
            r#""c", pm.variables.get("cli"));"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let view = tab_send_ctx(&t.engine, id, layered_ctx()).await;
    let logged = format!("p *** f {FROM_ENV_FILE} c {OVERRIDE}");
    assert_eq!(log_texts(&view.script_logs), [logged.as_str()]);
    let entry = console_of(&t.engine, id);
    assert!(
        entry
            .url
            .contains(&format!("c={OVERRIDE}&f={FROM_ENV_FILE}")),
        "{}",
        entry.url
    );
    assert_eq!(log_texts(&entry.script_logs), [logged.as_str()]);
    masked_everywhere(&t, id, &view, &[PROMPTED]).await;
}

#[tokio::test]
async fn secret_environment_value_written_by_a_script_is_masked_in_its_logs() {
    let r = scripted(
        request("Rotate token", "GET", &at("/plain")),
        both(
            &format!(
                r#"pm.environment.set("token", {w}); console.log("pre", pm.environment.get("token"));"#,
                w = js(WRITTEN)
            ),
            &format!(
                r#"pm.environment.set("token", {w}); console.log("post", pm.environment.get("token"));"#,
                w = js(&format!("{WRITTEN}-2"))
            ),
        ),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let view = tab_send(&t.engine, id).await;
    assert_eq!(log_texts(&view.script_logs), ["pre ***", "post ***"]);
    masked_everywhere(&t, id, &view, &[WRITTEN]).await;
    assert_eq!(t.secret("token").as_deref(), Some(&*format!("{WRITTEN}-2")));
}

#[tokio::test]
async fn pre_request_error_message_masks_prompt_and_written_secret_values_only() {
    let r = scripted(
        request("Leaky throw", "GET", &at("/plain")),
        pre(&format!(
            r#"pm.environment.set("token", {w}); throw new Error(pm.environment.get("token") + " " + pm.variables.get("pw") + " " + pm.variables.get("cli"));"#,
            w = js(WRITTEN)
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let e = t
        .engine
        .send_for_tab("tab-1", id, layered_ctx(), CancellationToken::new())
        .await
        .expect_err("the pre-request script fails");
    assert_eq!(e.code(), "script.error");
    assert_eq!(
        e.args().get("message").map(String::as_str),
        Some(&*format!("Error: *** *** {OVERRIDE}"))
    );
    let entry = dump(&console_of(&t.engine, id));
    for v in [WRITTEN, PROMPTED] {
        assert!(!e.to_string().contains(v), "{e}");
        assert!(!entry.contains(v), "the console entry shows {v}: {entry}");
    }
    assert_eq!(t.secret("token").as_deref(), Some(SECRET));
}

#[tokio::test]
async fn secret_collection_and_global_rows_stay_secret_after_a_script_sets_them() {
    let set = scripted(
        request("Set secrets", "GET", &at("/plain")),
        post(&format!(
            r#"pm.collectionVariables.set("ctoken", {c}); pm.globals.set("gtoken", {g}); console.log(pm.collectionVariables.get("ctoken"), pm.globals.get("gtoken"));"#,
            c = js(COLLECTION_SET),
            g = js(GLOBAL_SET)
        )),
    );
    let read = request("Use secrets", "GET", &at("/plain?c={{ctoken}}"));
    let read = with_headers(read, &[("X-G", "{{gtoken}}")]);
    let (set_id, read_id) = (set.id, read.id);
    let t = team_with(TeamOptions::default(), |ws, _| {
        add_lab(ws, vec![set, read]);
        let lab = ws.collections.last_mut().expect("the lab collection");
        lab.variables.push(secret_var("ctoken"));
        ws.variables.push(secret_var("gtoken"));
    })
    .await;
    t.trust().await;

    let first = tab_send(&t.engine, set_id).await;
    assert_eq!(log_texts(&first.script_logs), ["*** ***"]);
    masked_everywhere(&t, set_id, &first, &[COLLECTION_SET, GLOBAL_SET]).await;

    let view = tab_send(&t.engine, read_id).await;
    let hit = t.server.last();
    assert_eq!(query_of(&hit, "c").as_deref(), Some(COLLECTION_SET));
    assert_eq!(hit.header("x-g").as_deref(), Some(GLOBAL_SET));
    // The in-memory wire copy keeps the real values.
    let sent = view.sent.as_ref().expect("the wire copy");
    assert!(sent.url.contains(COLLECTION_SET), "{}", sent.url);
    assert_eq!(sent_header(sent, "x-g").as_deref(), Some(GLOBAL_SET));
    let entry = dump(&console_of(&t.engine, read_id));
    let history = {
        stored(&t.engine, &view).await;
        history_bytes(t.data.path())
    };
    for v in [COLLECTION_SET, GLOBAL_SET] {
        assert!(!entry.contains(v), "the console entry shows {v}: {entry}");
        assert!(!holds(&history, v), "the history database holds {v}");
    }
}

#[tokio::test]
async fn send_request_masks_a_secret_its_parent_does_not_use() {
    let r = scripted(
        request("Fetch with key", "GET", &at("/plain")),
        pre(concat!(
            r#"pm.sendRequest({url: pm.environment.get("baseUrl") + "/echo", method: "POST", "#,
            r#"header: {"X-Templ": "{{token}}", "X-Lit": pm.environment.get("token")}}, () => {});"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    t.ok(id).await;
    let hit = hits_on(&t.server, "/echo")
        .pop()
        .expect("the script request");
    assert_eq!(hit.header("x-templ").as_deref(), Some(SECRET));
    assert_eq!(hit.header("x-lit").as_deref(), Some(SECRET));
    let entry = console(&t.engine)
        .into_iter()
        .find(|e| e.url.contains("/echo"))
        .expect("the console entry of the script request");
    assert!(!dump(&entry).contains(SECRET), "{entry:?}");
}

/// An engine that keeps script writes in memory (the CLI) still treats a secret
/// environment row the script set as secret, and writes neither the store nor
/// `local.yaml`.
#[tokio::test]
async fn in_memory_secret_environment_write_stays_secret() {
    let r = scripted(
        request("Rotate in memory", "GET", &at("/plain?t={{token}}")),
        pre(&format!(
            r#"pm.environment.set("token", {w}); pm.environment.set("lastUser", "mem"); console.log("t", pm.environment.get("token"));"#,
            w = js(WRITTEN)
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let engine = Engine::with_shared(
        sendrook_engine::EngineShared::new(sendrook_engine::SharedOptions {
            script_writes_in_memory: true,
            ..team_options(&t.store, t.data.path(), Default::default())
        })
        .unwrap(),
    );
    engine.open_workspace(t.root()).await.unwrap();
    engine.select_environment(Some(t.ids.dev)).await.unwrap();
    let local_before = t.local_yaml();
    let view = tab_send(&engine, id).await;
    assert_eq!(log_texts(&view.script_logs), ["t ***"]);
    assert_eq!(query_of(&t.server.last(), "t").as_deref(), Some(WRITTEN));
    let entry = dump(&console_of(&engine, id));
    assert!(
        !entry.contains(WRITTEN),
        "the console entry shows it: {entry}"
    );
    assert_eq!(t.secret("token").as_deref(), Some(SECRET));
    assert_eq!(t.local_yaml(), local_before);
}
