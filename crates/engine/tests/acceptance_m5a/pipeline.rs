//! The send pipeline with scripts (AC-07, AC-09) and the console's script log lines on
//! the engine side (AC-18.a, AC-18.b).

use std::fs;

use sendrook_engine::CancellationToken;
use sendrook_model::{ConsoleLevel, HistoryQuery, Item, SendContext};

use crate::support::*;

#[tokio::test]
async fn ac07_a_pre_scripts_shape_the_first_send() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-trace").as_deref(), Some("t-1"));
    assert_eq!(query_of(&hit, "page").as_deref(), Some("2"));
}

#[tokio::test]
async fn ac07_b_script_changes_url_method_and_raw_body() {
    let r = scripted(
        request("Mutate", "GET", &at("/plain")),
        pre(concat!(
            "pm.request.url = pm.environment.get(\"baseUrl\") + \"/echo?m=1\";\n",
            "pm.request.method = \"POST\";\n",
            "pm.request.body.raw = \"{\\\"x\\\":1}\";",
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![json_body(r, "{}")]).await;
    let d = t.ok(id).await;
    assert_eq!(d.sent.method, "POST");
    assert!(d.sent.url.ends_with("/echo?m=1"), "{}", d.sent.url);
    let hit = t.server.last();
    assert_eq!((hit.method.as_str(), hit.path()), ("POST", "/echo"));
    assert_eq!(query_of(&hit, "m").as_deref(), Some("1"));
    assert_eq!(hit.body_text(), r#"{"x":1}"#);
}

#[tokio::test]
async fn ac07_c_headers_upsert_remove_and_interpolated_add() {
    let r = scripted(
        with_headers(
            request("Heads", "GET", &at("/plain")),
            &[("X-Old", "1"), ("X-Keep", "k")],
        ),
        pre(concat!(
            "pm.request.headers.upsert({key: \"X-Keep\", value: \"new\"});\n",
            "pm.request.headers.remove(\"X-Old\");\n",
            "pm.request.headers.add({key: \"X-Base\", value: \"{{baseUrl}}\"});",
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    t.ok(id).await;
    let hit = t.server.last();
    assert_eq!(hit.header_all("x-keep"), vec!["new".to_string()]);
    assert!(hit.header("x-old").is_none());
    assert_eq!(hit.header("x-base"), Some(t.server.base.clone()));
}

#[tokio::test]
async fn ac07_d_request_file_and_draft_unchanged_after_send() {
    let t = trusted().await;
    let file = find_req_file(t.root(), "Echo user").unwrap();
    let bytes = fs::read(&file).unwrap();
    let before = t.engine.request(t.ids.echo).await.unwrap();
    t.ok(t.ids.echo).await;
    assert_eq!(fs::read(&file).unwrap(), bytes);
    let after = t.engine.request(t.ids.echo).await.unwrap();
    assert_eq!(after, before);
    assert!(!after.dirty);
}

#[tokio::test]
async fn ac07_e_assigning_request_url_in_post_is_harmless() {
    let r = scripted(
        request("Late url", "GET", &at("/plain")),
        post("pm.request.url = \"http://127.0.0.1:9/elsewhere\";\npm.test(\"after\", () => {});"),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(verdicts(&d.tests), pass(&["after"]));
    assert!(
        d.warnings.iter().all(|w| !w.code.starts_with("script.")),
        "{:?}",
        d.warnings
    );
    assert_eq!(t.server.count(), 1);
}

/// Collection `Order` → folder `F` → request `R`, each script logging where it runs;
/// the folder's pre-request also sets `v` for the request's pre-request.
fn order_collection(ws: &mut sendrook_model::Workspace) -> sendrook_model::Id {
    let r = scripted(
        request("R", "GET", &at("/plain")),
        both(
            "console.log(\"pre request\"); console.log(\"v\", pm.variables.get(\"v\"));",
            "console.log(\"post request\");",
        ),
    );
    let id = r.id;
    let mut f = folder("F", vec![Item::Request(r)]);
    f.scripts = both(
        "console.log(\"pre folder\"); pm.variables.set(\"v\", \"from folder\");",
        "console.log(\"post folder\");",
    );
    let mut c = collection("Order", vec![Item::Folder(f)]);
    c.scripts = both(
        "console.log(\"pre collection\");",
        "console.log(\"post collection\");",
    );
    ws.collections.push(c);
    id
}

async fn order_team() -> (Team, sendrook_model::Id) {
    let mut id = None;
    let t = team_with(TeamOptions::default(), |ws, _| {
        id = Some(order_collection(ws));
    })
    .await;
    t.trust().await;
    (t, id.unwrap())
}

#[tokio::test]
async fn ac09_a_pre_then_post_from_collection_to_request() {
    let (t, id) = order_team().await;
    let d = t.ok(id).await;
    let order: Vec<String> = log_texts(&d.script_logs)
        .into_iter()
        .filter(|l| l.starts_with("pre ") || l.starts_with("post "))
        .collect();
    assert_eq!(
        order,
        [
            "pre collection",
            "pre folder",
            "pre request",
            "post collection",
            "post folder",
            "post request"
        ]
    );
}

#[tokio::test]
async fn ac09_b_folder_pre_variable_seen_by_request_pre() {
    let (t, id) = order_team().await;
    let d = t.ok(id).await;
    assert!(
        log_texts(&d.script_logs).contains(&"v from folder".to_string()),
        "{:?}",
        d.script_logs
    );
}

#[tokio::test]
async fn ac09_c_echo_user_tests_in_run_order() {
    let t = trusted().await;
    let d = t.ok(t.ids.echo).await;
    assert_eq!(
        verdicts(&d.tests),
        pass(&["collection ok", "echoes name", "status 200"])
    );
}

#[tokio::test]
async fn ac09_d_console_levels_and_argument_joining() {
    let t = trusted().await;
    let d = t.ok(t.ids.echo).await;
    assert_eq!(d.script_logs.len(), 1, "{:?}", d.script_logs);
    assert_eq!(d.script_logs[0].text, "lastUser = \"Sendrook\"");
    // `ConsoleScriptLog` is unchanged: `console.log` is the plain (non warning) level.
    assert!(
        !matches!(
            d.script_logs[0].level,
            ConsoleLevel::Warn | ConsoleLevel::Error
        ),
        "{:?}",
        d.script_logs[0]
    );

    let r = scripted(
        request("Levels", "GET", &at("/plain")),
        post("console.warn(\"w\", 1);\nconsole.error({a: 1});"),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    let got: Vec<(ConsoleLevel, String)> = d
        .script_logs
        .iter()
        .map(|l| (l.level, l.text.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (ConsoleLevel::Warn, "w 1".to_string()),
            (ConsoleLevel::Error, "{\"a\":1}".to_string())
        ]
    );
}

#[tokio::test]
async fn ac09_e_history_entry_written_after_post_has_tests() {
    let t = trusted().await;
    t.engine
        .send_for_tab(
            "tab-1",
            t.ids.echo,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    t.engine.history_idle().await;
    let page = t
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(t.ids.echo),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = t.engine.history_get(page.entries[0].id).await.unwrap();
    assert_eq!(
        verdicts(&entry.tests),
        pass(&["collection ok", "echoes name", "status 200"])
    );
}

#[tokio::test]
async fn ac09_f_second_send_counts_up() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    t.ok(t.ids.echo).await;
    let hit = hits_on(&t.server, "/echo").pop().unwrap();
    assert_eq!(hit.header("x-trace").as_deref(), Some("t-2"));
}

#[tokio::test]
async fn ac09_g_request_without_scripts_has_no_tests_or_logs() {
    let t = trusted().await;
    let d = t.ok(t.ids.ping).await;
    assert_eq!(d.response.status, 200);
    assert!(d.tests.is_empty());
    assert!(d.script_logs.is_empty());
}

#[tokio::test]
async fn ac09_h_gui_and_execute_send_the_same_wire_request_and_tests() {
    let t = trusted().await;
    let d = t.ok(t.ids.missing).await;
    let view = t
        .engine
        .send_for_tab(
            "tab-1",
            t.ids.missing,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    let gui = view.sent.expect("view without sent request");
    let wire = |s: &sendrook_model::SentRequest| {
        (
            s.method.clone(),
            s.url.clone(),
            s.headers
                .iter()
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(wire(&gui), wire(&d.sent));
    assert_eq!(verdicts(&view.tests), verdicts(&d.tests));
}

#[tokio::test]
async fn ac18_a_console_entry_holds_the_script_log() {
    let t = trusted().await;
    t.ok(t.ids.echo).await;
    let entry = console_of(&t.engine, t.ids.echo);
    assert_eq!(log_texts(&entry.script_logs), ["lastUser = \"Sendrook\""]);
}

#[tokio::test]
async fn ac18_b_logs_capped_at_500_lines_of_4_kib() {
    let r = scripted(
        request("Chatty", "GET", &at("/plain")),
        post("for (let i = 0; i < 600; i++) console.log(\"x\".repeat(5000));"),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.script_logs.len(), 500);
    assert!(d.script_logs.iter().all(|l| l.text.len() <= 4096));
    assert!(
        !with_code(&d.warnings, "script.logs_truncated").is_empty(),
        "{:?}",
        d.warnings
    );
}
