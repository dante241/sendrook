//! Tool calls of the in-app assistant (`CallCx.origin` = its window). No window is
//! focused: the plain rule picks `main` (M2) before `workspace-<id>` (M1).

use super::*;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_mcp_server::{Activity, BoxFuture, Decision, OneWorkspace, PermissionAsk};
use sendrook_mcp_server::{PermissionAsker, Toolbox};
use sendrook_model::{AI_CLIENT, McpActivity, TrustDecision};

const ACTIVITY: &str = "mcp-server://activity";

impl Fx {
    /// Booted main window `label` showing workspace `root`, trusted.
    fn main_at(&self, label: &str, root: &str) -> Window {
        let w = self.a.window(label);
        ok(&w, "workspace_open", json!({ "path": root }));
        ok(&w, "workspace_trust_set", json!({ "decision": "trust" }));
        ok(&w, "window_bootstrap", json!({}));
        w
    }

    /// Tool `tool` through `AppState.mcp_tools` as the assistant from window `origin`.
    fn call_as(&self, tool: &str, args: Value, origin: Option<&str>) -> JoinHandle<Value> {
        let tools: Arc<dyn Tools> = Arc::clone(&self.a.app.state::<AppState>().mcp_tools);
        let (tool, cx) = (tool.to_owned(), cx(origin));
        self.a.rt.spawn(async move {
            let r = tools.call(&tool, args, cx).await.expect("a tool result");
            json!({ "structured": r.structured, "is_error": r.is_error })
        })
    }

    /// `send_request` of request `id` of workspace `root` from window `origin`.
    fn send_of(&self, root: &str, id: Id, origin: Option<&str>) -> JoinHandle<Value> {
        let args = json!({ "workspace": root, "request_id": id.to_string() });
        self.call_as("send_request", args, origin)
    }

    /// `send_request` of `Get json` of W from window `origin`.
    fn agent_send(&self, origin: Option<&str>) -> JoinHandle<Value> {
        self.send_of(&self.root, self.ws.get_json, origin)
    }

    /// `list_collections` of W from window `origin`, ended.
    fn list(&self, origin: Option<&str>) {
        let args = json!({ "workspace": self.root });
        self.a.join(self.call_as("list_collections", args, origin));
    }
}

/// A call of the assistant from window `origin`.
fn cx(origin: Option<&str>) -> CallCx {
    let (client, cancel) = (AI_CLIENT.into(), CancellationToken::new());
    CallCx {
        client,
        cancel,
        origin: origin.map(str::to_owned),
    }
}

/// M1 (`workspace-<id>`) and M2 (`main`), both booted and showing W; M1's label.
fn both_show_w(f: &Fx) -> (Window, Window, String) {
    let m2 = f.main_on("main", true);
    let label = workspace_label();
    (f.main_on(&label, true), m2, label)
}

fn activity(w: &Window) -> Vec<Value> {
    let rows = ok(w, "mcp_server_activity", json!({}));
    rows.as_array().unwrap_or_else(|| panic!("{rows}")).clone()
}

/// The activity rows of `w` not in `before`; at least one.
fn new_rows(w: &Window, before: &[Value]) -> Vec<Value> {
    let rows: Vec<Value> = activity(w)
        .into_iter()
        .filter(|r| !before.contains(r))
        .collect();
    assert!(!rows.is_empty(), "no new activity row");
    rows
}

fn in_app(rows: &[Value]) -> Vec<&Value> {
    rows.iter().filter(|r| r["in_app"] == json!(true)).collect()
}

/// The number of events once they stop arriving.
fn settled(events: &Arc<Mutex<Vec<Value>>>) -> usize {
    thread::sleep(Duration::from_millis(300));
    all(events).len()
}

#[test]
fn ac26_a_an_in_app_send_asks_its_window_not_the_one_the_rule_picks() {
    let f = fx(LONG);
    let (m1, m2, m1_label) = both_show_w(&f);
    let (on_m1, on_m2) = (record(&m1, ASK), record(&m2, ASK));
    let call = f.agent_send(Some(&m1_label));
    answer(&m1, &nth(&on_m1, 1), false).unwrap();
    f.a.join(call);
    assert!(all(&on_m2).is_empty(), "{:?}", all(&on_m2));
}

#[test]
fn ac26_b_a_send_into_a_workspace_only_another_window_shows_asks_the_agents_window() {
    let f = fx(LONG);
    let v = shop(&f.srv);
    let v_root = dunce::canonicalize(v.root()).unwrap();
    let v_root = v_root.to_string_lossy().into_owned();
    let m1_label = workspace_label();
    let m1 = f.main_on(&m1_label, true);
    let m2 = f.main_at("main", &v_root);
    let (on_m1, on_m2) = (record(&m1, ASK), record(&m2, ASK));
    let call = f.send_of(&v_root, v.get_json, Some(&m1_label));
    let ask = nth(&on_m1, 1);
    assert_eq!(ask["workspace"], json!(v_root), "{ask}");
    answer(&m1, &ask, false).unwrap();
    f.a.join(call);
    assert!(all(&on_m2).is_empty(), "{:?}", all(&on_m2));
}

#[test]
fn ac26_c_a_call_without_origin_asks_the_window_the_rule_picks() {
    let f = fx(LONG);
    let (m1, m2, _) = both_show_w(&f);
    let (on_m1, on_m2) = (record(&m1, ASK), record(&m2, ASK));
    let call = f.send();
    answer(&m2, &nth(&on_m2, 1), false).unwrap();
    f.a.join(call);
    assert!(all(&on_m1).is_empty(), "{:?}", all(&on_m1));
}

#[test]
fn ac26_d_an_origin_that_is_no_booted_open_main_window_asks_the_window_the_rule_picks() {
    let f = fx(LONG);
    let (m1, m2, _) = both_show_w(&f);
    let cold = workspace_label();
    let unbooted = f.main_on(&cold, false);
    let (on_m1, on_m2, on_cold) = (record(&m1, ASK), record(&m2, ASK), record(&unbooted, ASK));
    for (n, origin) in ["main-gone", cold.as_str()].into_iter().enumerate() {
        let call = f.agent_send(Some(origin));
        answer(&m2, &nth(&on_m2, n + 1), false).unwrap();
        f.a.join(call);
    }
    assert!(all(&on_m1).is_empty(), "{:?}", all(&on_m1));
    assert!(all(&on_cold).is_empty(), "{:?}", all(&on_cold));
}

#[test]
fn ac26_e_another_window_cannot_answer_the_ask_of_the_agents_window() {
    let f = fx(LONG);
    let (m1, m2, m1_label) = both_show_w(&f);
    let (on_m1, closed) = (record(&m1, ASK), record(&m1, ASK_CLOSED));
    let call = f.agent_send(Some(&m1_label));
    let ask = nth(&on_m1, 1);
    let e = answer(&m2, &ask, true).unwrap_err();
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
    thread::sleep(Duration::from_millis(200));
    assert!(!call.is_finished());
    assert!(all(&closed).is_empty(), "{:?}", all(&closed));
    answer(&m1, &ask, false).unwrap();
    f.a.join(call);
}

/// An in-app call from M1 adds in-app rows of the assistant, one activity event each.
fn one_event_per_in_app_row(f: &Fx, m1: &Window, m1_label: &str) {
    let events = record(m1, ACTIVITY);
    let (seen, old) = (activity(m1), settled(&events));
    f.list(Some(m1_label));
    let rows = new_rows(m1, &seen);
    let mine = in_app(&rows);
    assert!(!mine.is_empty(), "{rows:?}");
    assert!(mine.iter().all(|r| r["client"] == AI_CLIENT), "{mine:?}");
    let new = settled(&events) - old;
    assert_eq!(new, mine.len(), "{:?}", all(&events));
}

#[test]
fn ac28_b_an_in_app_row_has_one_activity_event_and_the_status_stays_off() {
    let f = fx(LONG);
    let m1_label = workspace_label();
    let m1 = f.main_on(&m1_label, true);
    let off = |s: Value| {
        assert_eq!(s["state"], "off", "{s}");
        assert_eq!(s["client"], Value::Null, "{s}");
    };
    off(status(&m1));
    one_event_per_in_app_row(&f, &m1, &m1_label);
    off(status(&m1));
}

#[test]
fn ac28_b_an_in_app_call_leaves_the_status_of_a_running_server_as_it_was() {
    let f = fx(LONG);
    let m1_label = workspace_label();
    let m1 = f.main_on(&m1_label, true);
    let (port, token) = serve(&m1);
    let args = json!({ "workspace": f.root });
    let (code, body) = http_call(port, &token, "list_collections", args);
    assert_eq!(code, 200, "{body}");
    let before = until("the listener's client in the status", || {
        let s = status(&m1);
        (s["client"] == "test").then_some(s)
    });
    assert_eq!(before["state"], "running", "{before}");
    one_event_per_in_app_row(&f, &m1, &m1_label);
    let after = status(&m1);
    assert_eq!(after["state"], before["state"], "{after}");
    assert_eq!(after["client"], before["client"], "{after}");
}

#[test]
fn ac28_c_a_call_without_origin_is_logged_out_of_the_app() {
    let f = fx(LONG);
    let m1_label = workspace_label();
    let m1 = f.main_on(&m1_label, true);
    let seen = activity(&m1);
    f.list(None);
    let rows = new_rows(&m1, &seen);
    assert!(in_app(&rows).is_empty(), "{rows:?}");
}

/// The notification bodies of a denied ask to send `Post JSON` (added to W) from the
/// window (or no window) with the app in `language`.
fn notified(language: &str, from_window: bool) -> Vec<String> {
    let mut f = fx(LONG);
    f.a = build(Some(0), LONG, Some(json!({ "language": language })));
    let post_json = Id::new();
    let text =
        format!("id: {post_json}\nname: Post JSON\nmethod: POST\nurl: '{{{{baseUrl}}}}/j'\n");
    fs::write(
        f.ws.root().join("collections/shop/post-json.req.yaml"),
        text,
    )
    .unwrap();
    let label = workspace_label();
    let m = f.main_on(&label, true);
    let asks = record(&m, ASK);
    let call = f.send_of(&f.root, post_json, from_window.then_some(label.as_str()));
    let ask = nth(&asks, 1);
    until("a notification", || {
        (!f.a.notes.0.lock().unwrap().is_empty()).then_some(())
    });
    answer(&m, &ask, false).unwrap();
    f.a.join(call);
    let notes = f.a.notes.0.lock().unwrap().clone();
    notes.into_iter().map(|(_, body)| body).collect()
}

#[test]
fn ac28_d_the_unfocused_app_names_the_assistant_in_its_language() {
    let en = notified("en", true);
    let want = "Sendrook Assistant wants to send Post JSON";
    assert!(en.iter().any(|b| b == want), "{en:?}");
    let vi = notified("vi", true);
    assert!(vi.iter().any(|b| b.contains("Trợ lý Sendrook")), "{vi:?}");
}

#[test]
fn ac28_d_an_outside_client_is_named_as_it_calls_itself() {
    let vi = notified("vi", false);
    assert!(!vi.iter().any(|b| b.contains("Trợ lý Sendrook")), "{vi:?}");
    assert!(
        vi.iter().any(|b| b.contains("Sendrook Assistant")),
        "{vi:?}"
    );
}

#[test]
fn ac40_c_a_client_of_the_listener_is_not_in_the_app() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let asks = record(&m, ASK);
    let (port, token) = serve(&m);
    let seen = activity(&m);
    let args = json!({ "workspace": f.root, "request_id": f.ws.get_json.to_string() });
    let mut tcp = http_open(port, &token, "send_request", args);
    let ask = nth(&asks, 1);
    assert_eq!(ask["in_app"], json!(false), "{ask}");
    answer(&m, &ask, false).unwrap();
    tcp.read_to_end(&mut Vec::new()).unwrap();
    let rows = new_rows(&m, &seen);
    assert!(in_app(&rows).is_empty(), "{rows:?}");
    assert!(rows.iter().all(|r| r["client"] == "test"), "{rows:?}");
    until("the client in the status", || {
        (status(&m)["client"] == "test").then_some(())
    });
}

/// Fake asker: records every ask and denies it.
#[derive(Default)]
struct Recorder(Mutex<Vec<PermissionAsk>>);

impl PermissionAsker for Recorder {
    fn ask(&self, ask: PermissionAsk, _: CancellationToken) -> BoxFuture<'_, Decision> {
        self.0.lock().unwrap().push(ask);
        Box::pin(async { Decision::Deny })
    }
}

type Added = (Vec<PermissionAsk>, Vec<McpActivity>);

/// A `Toolbox` over W (an engine of its own, W trusted) with a `Recorder`: sends
/// `Get json` from window `origin`, giving the asks and activity rows that call added.
fn toolbox(f: &Fx) -> impl Fn(Option<&str>) -> Added + '_ {
    let data = tempfile::tempdir().unwrap();
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
    let root = PathBuf::from(&f.root);
    f.a.rt.block_on(async {
        engine.open_workspace(&root).await.unwrap();
        engine
            .set_workspace_trust(TrustDecision::Trust)
            .await
            .unwrap();
    });
    let ws = Arc::new(OneWorkspace::new(root, Arc::new(engine)));
    let (asker, act) = (Arc::new(Recorder::default()), Arc::new(Activity::new()));
    let tools = Toolbox::new(ws, asker.clone(), act.clone());
    move |origin| {
        let _keep = &data;
        let (asked, logged) = (asker.0.lock().unwrap().len(), act.list());
        let args = json!({ "workspace": f.root, "request_id": f.ws.get_json.to_string() });
        let call = tools.call("send_request", args, cx(origin));
        f.a.rt.block_on(call).expect("a tool result");
        let asks = asker.0.lock().unwrap()[asked..].to_vec();
        let rows = act.list().into_iter().filter(|r| !logged.contains(r));
        (asks, rows.collect())
    }
}

#[test]
fn ac26_f_toolbox_puts_the_origin_of_the_call_in_the_ask() {
    let f = fx(LONG);
    let send = toolbox(&f);
    let (asks, _) = send(Some("main"));
    assert!(!asks.is_empty(), "no ask");
    for ask in &asks {
        assert_eq!(ask.origin, Some("main".to_owned()), "origin Some: {ask:?}");
    }
    let (asks, _) = send(None);
    assert!(!asks.is_empty(), "no ask");
    for ask in &asks {
        assert_eq!(ask.origin, None, "origin None: {ask:?}");
    }
}

#[test]
fn ac28_c_toolbox_logs_a_call_with_an_origin_in_app() {
    let f = fx(LONG);
    let send = toolbox(&f);
    let (_, rows) = send(Some("main"));
    assert!(!rows.is_empty(), "no activity row");
    for row in &rows {
        assert!(row.in_app, "origin Some: {row:?}");
    }
    let (_, rows) = send(None);
    assert!(!rows.is_empty(), "no activity row");
    for row in &rows {
        assert!(!row.in_app, "origin None: {row:?}");
    }
}
