//! Tests of the `send_request` tool of Toolbox X over workspace W (trusted), with fake
//! workspaces F, scripted asker K, server S and hole H (accepts, never answers). Every
//! structured content that is not an error is checked against the tool's
//! `outputSchema` with `boon`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-11.e (send part) | every `call_ok` |
//! | AC-16.a–i | `ac16_*` |
//! | AC-17.b–e | `ac17_*` |
//! | AC-18.b–c | `ac18_*` |
//! | AC-19.a–b (send part) | `ac19_*` |

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use boon::{Compiler, Draft, Schemas};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolResult, Tools};
use sendrook_model::{
    Auth, BearerAuth, Body, EnvironmentSelection, Extra, Id, KeyValue, McpActivity, McpOutcome,
    NewItem, ParentRef, RawLang, RequestEdit, RequestKind, SecretScope, SendContext, Variable,
    WorkspaceTemplate,
};
use sendrook_test_support::ai::EchoServer;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::service::Activity;
use crate::tools::{Decision, PermissionAsk, PermissionAsker, Toolbox, Workspaces};

const CLIENT: &str = "probe-client";
const TOKEN: &str = "s3cret";
const QUERY_KEY: &str = "k-query-1";
const HEADER_KEY: &str = "k-header-1";
const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
const WAIT: Duration = Duration::from_secs(10);

/// Fake workspaces F: `trusted()` is the given roots, `open` the engine of a root.
struct FakeWorkspaces {
    roots: Vec<(PathBuf, Arc<Engine>)>,
}

impl Workspaces for FakeWorkspaces {
    fn trusted(&self) -> Vec<PathBuf> {
        self.roots.iter().map(|(root, _)| root.clone()).collect()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        let found = (self.roots.iter())
            .find(|(r, _)| r == root)
            .map(|(_, e)| Arc::clone(e));
        Box::pin(async move { Ok(found.expect("open of a root F was given")) })
    }
}

/// Fake asker K: answers each ask with the next decision of its script; with the
/// script empty it waits until a decision is added or `cancel` fires (then it records
/// the cancel and answers `Deny`). Records every ask.
#[derive(Default)]
struct FakeAsker {
    script: Mutex<VecDeque<Decision>>,
    asks: Mutex<Vec<PermissionAsk>>,
    saw_cancel: AtomicBool,
}

impl FakeAsker {
    fn scripted(decisions: Vec<Decision>) -> Self {
        Self {
            script: Mutex::new(decisions.into()),
            ..Self::default()
        }
    }

    fn answer(&self, decision: Decision) {
        self.script.lock().unwrap().push_back(decision);
    }

    fn asks(&self) -> Vec<PermissionAsk> {
        self.asks.lock().unwrap().clone()
    }

    fn saw_cancel(&self) -> bool {
        self.saw_cancel.load(Ordering::SeqCst)
    }

    async fn wait_asks(&self, n: usize) {
        let start = Instant::now();
        while self.asks.lock().unwrap().len() < n {
            assert!(start.elapsed() < WAIT, "K never got {n} asks");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl PermissionAsker for FakeAsker {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        self.asks.lock().unwrap().push(ask);
        Box::pin(async move {
            loop {
                if let Some(decision) = self.script.lock().unwrap().pop_front() {
                    return decision;
                }
                if cancel.is_cancelled() {
                    self.saw_cancel.store(true, Ordering::SeqCst);
                    return Decision::Deny;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
    }
}

/// Workspace W.
struct Ws {
    root: PathBuf,
    engine: Arc<Engine>,
    dev: Id,
    prod: Id,
    post_json: Id,
    echo: Id,
    big: Id,
    png: Id,
    hang: Id,
    chat: Id,
}

/// Server S, hole H, workspace W behind fake F, asker K, Toolbox X and its activity.
struct Fx {
    _tmp: TempDir,
    s: EchoServer,
    w: Ws,
    k: Arc<FakeAsker>,
    act: Arc<Activity>,
    x: Toolbox,
}

fn var(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

/// Adds an HTTP request `name` under `parent` with `edits`, saved.
async fn add(e: &Engine, parent: ParentRef, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = e
        .create_request(parent, name, None, RequestKind::Http)
        .await
        .unwrap();
    for edit in edits {
        e.edit_request(id, edit).await.unwrap();
    }
    e.save_request(id).await.unwrap();
    id
}

/// Adds environment `name` with `variables`; returns its id.
async fn add_env(e: &Engine, name: &str, variables: Vec<Variable>) -> Id {
    let revision = e.environments().await.unwrap().revision;
    let snapshot = e.create_environment(name.into(), revision).await.unwrap();
    let mut env = (snapshot.environments.iter())
        .find(|env| env.name == name)
        .unwrap()
        .clone();
    env.variables = variables;
    let id = env.id;
    e.save_environment(env, snapshot.revision).await.unwrap();
    id
}

/// Hole H: a loopback listener that accepts connections and never answers.
async fn hole() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    format!("http://{addr}/")
}

/// Workspace W at `root`: `Dev` (selected, `base = <base>`, secret `token = s3cret`),
/// `Prod`; `Shop` → `Auth` → `Post JSON`, `Echo`; `Shop` → `Big`, `Png`, `Hang`
/// (`hang`), `Chat` (WebSocket).
async fn shop(shared: &Arc<EngineShared>, root: PathBuf, base: &str, hang: &str) -> Ws {
    let e = Engine::with_shared(Arc::clone(shared));
    e.create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let dev = add_env(
        &e,
        "Dev",
        vec![var("base", base, false), var("token", "", true)],
    )
    .await;
    let prod = add_env(&e, "Prod", vec![var("base", "http://127.0.0.1:9", false)]).await;
    e.secret_set(
        SecretScope::Environment { id: dev },
        "token".into(),
        TOKEN.into(),
    )
    .await
    .unwrap();
    e.select_environment(Some(dev)).await.unwrap();
    let (collection, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (auth, _) = e
        .create_item(
            ParentRef::Collection(collection),
            NewItem::Folder,
            "Auth",
            None,
        )
        .await
        .unwrap();
    let credentialed = |path: &str, body: String| {
        vec![
            RequestEdit::Method("POST".into()),
            RequestEdit::Url(format!("{{{{base}}}}{path}?api_key={QUERY_KEY}")),
            RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Extra::new(),
            })),
            RequestEdit::Body(Body::Raw {
                lang: RawLang::Json,
                text: body,
                extra: Extra::new(),
            }),
        ]
    };
    let post_body = format!(
        r#"{{"name":"Sendrook","jwt":"{JWT}","key":"-----BEGIN PRIVATE KEY-----\nMIIBVQ\n-----END PRIVATE KEY-----"}}"#
    );
    let in_auth = ParentRef::Folder(auth);
    let post_json = add(&e, in_auth, "Post JSON", credentialed("/post", post_body)).await;
    let echo_body = r#"{"t":"{{token}}"}"#.to_owned();
    let echo = add(&e, in_auth, "Echo", credentialed("/echo", echo_body)).await;
    let in_shop = ParentRef::Collection(collection);
    let get = |url: &str| vec![RequestEdit::Url(url.into())];
    let big = add(&e, in_shop, "Big", get("{{base}}/big")).await;
    let png = add(&e, in_shop, "Png", get("{{base}}/png")).await;
    let hang = add(&e, in_shop, "Hang", get(hang)).await;
    let (chat, _) = e
        .create_request(in_shop, "Chat", None, RequestKind::Websocket)
        .await
        .unwrap();
    e.edit_request(chat, RequestEdit::Url("ws://127.0.0.1:9/".into()))
        .await
        .unwrap();
    e.save_request(chat).await.unwrap();
    Ws {
        root,
        engine: Arc::new(e),
        dev,
        prod,
        post_json,
        echo,
        big,
        png,
        hang,
        chat,
    }
}

impl Fx {
    async fn start(script: Vec<Decision>) -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let shared = EngineShared::new(SharedOptions {
            settings_path: Some(tmp.path().join("cfg").join("settings.json")),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let s = EchoServer::start().await;
        let h = hole().await;
        let w = shop(&shared, tmp.path().join("w"), &s.url(), &h).await;
        let roots = vec![(w.root.clone(), Arc::clone(&w.engine))];
        let k = Arc::new(FakeAsker::scripted(script));
        let act = Arc::new(Activity::new());
        let x = Toolbox::new(
            Arc::new(FakeWorkspaces { roots }),
            Arc::clone(&k) as Arc<dyn PermissionAsker>,
            Arc::clone(&act),
        );
        Fx {
            _tmp: tmp,
            s,
            w,
            k,
            act,
            x,
        }
    }

    fn cx(&self, cancel: &CancellationToken) -> CallCx {
        CallCx {
            client: CLIENT.into(),
            cancel: cancel.clone(),
        }
    }

    async fn send(&self, args: Value) -> ToolResult {
        let cx = self.cx(&CancellationToken::new());
        self.x.call("send_request", args, cx).await.unwrap()
    }

    /// The structured content of a send that must not fail, checked against the
    /// tool's `outputSchema`.
    async fn send_ok(&self, args: Value) -> Value {
        let r = self.send(args).await;
        assert!(!r.is_error, "{}", r.structured);
        let def = (self.x.list().into_iter())
            .find(|d| d.name == "send_request")
            .unwrap();
        let mut compiler = Compiler::new();
        compiler.set_default_draft(Draft::V2020_12);
        let mut schemas = Schemas::new();
        let url = "http://tools.test/send_request/out.json";
        compiler.add_resource(url, def.output_schema).unwrap();
        let index = compiler.compile(url, &mut schemas).unwrap();
        if let Err(e) = schemas.validate(&r.structured, index) {
            panic!("send_request: {e}\n{}", r.structured);
        }
        r.structured
    }

    fn on(&self, id: Id) -> Value {
        json!({"workspace": self.w.root, "request_id": id.to_string()})
    }

    fn last(&self) -> McpActivity {
        self.act.list().last().cloned().expect("an activity row")
    }
}

/// Asserts an error result of `code` with `args` (when given).
fn assert_error(r: &ToolResult, code: &str, args: Option<Value>) {
    assert!(r.is_error, "{}", r.structured);
    assert_eq!(r.structured["code"], code, "{}", r.structured);
    assert!(r.structured["message"].is_string(), "{}", r.structured);
    if let Some(a) = args {
        assert_eq!(r.structured["args"], a, "{}", r.structured);
    }
}

fn assert_no_secret(text: &str) {
    for secret in [TOKEN, HEADER_KEY, QUERY_KEY] {
        assert!(!text.contains(secret), "{secret} in:\n{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_nothing_is_sent_while_waiting() {
    let fx = Fx::start(vec![]).await;
    let answer = async {
        fx.k.wait_asks(1).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(fx.s.hits(), 0);
        fx.k.answer(Decision::Allow);
    };
    let (v, ()) = tokio::join!(fx.send_ok(fx.on(fx.w.post_json)), answer);
    assert_eq!(v["status"], json!(200), "{v}");
    assert_eq!(fx.s.hits(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_one_ask_describes_the_send() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    fx.send(fx.on(fx.w.post_json)).await;
    let asks = fx.k.asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    let a = &asks[0];
    assert_eq!(a.client, CLIENT);
    assert_eq!(a.workspace, fx.w.root);
    assert_eq!(a.request_name, "Post JSON");
    assert_eq!(a.method.as_deref(), Some("POST"));
    assert_eq!(a.kind, RequestKind::Http);
    assert_eq!(a.environment.as_deref(), Some("Dev"));
    assert!(!a.unsaved);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_snippet_is_a_masked_curl() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    fx.send(fx.on(fx.w.post_json)).await;
    let snippet = fx.k.asks()[0].snippet.clone();
    assert!(snippet.starts_with("curl"), "{snippet}");
    assert!(snippet.contains("***"), "{snippet}");
    assert_no_secret(&snippet);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_chosen_environment_is_asked_and_used() {
    let fx = Fx::start(vec![Decision::Allow, Decision::Allow]).await;
    for env in [json!("Prod"), json!(fx.w.prod.to_string())] {
        let mut args = fx.on(fx.w.post_json);
        args["environment"] = env.clone();
        let r = fx.send(args).await;
        assert!(r.is_error, "{env}: {}", r.structured);
        let code = r.structured["code"].as_str().unwrap_or_default();
        assert!(code.starts_with("http."), "{env}: {}", r.structured);
        let row = fx.last();
        assert_eq!(row.outcome, McpOutcome::Error);
        assert_eq!(row.code.as_deref(), Some(code));
        assert_eq!(row.status, None);
    }
    let asks = fx.k.asks();
    assert_eq!(asks.len(), 2);
    for a in asks {
        assert_eq!(a.environment.as_deref(), Some("Prod"));
        assert!(a.snippet.contains("127.0.0.1:9"), "{}", a.snippet);
    }
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_deny_never_reaches_the_server() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    let r = fx.send(fx.on(fx.w.post_json)).await;
    assert_error(
        &r,
        "mcp_server.permission_denied",
        Some(json!({"request": "Post JSON"})),
    );
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_timeout_unavailable_busy_never_reach_the_server() {
    let fx = Fx::start(vec![
        Decision::Timeout { seconds: 45 },
        Decision::Unavailable,
        Decision::Busy,
    ])
    .await;
    let args = fx.on(fx.w.post_json);
    let r = fx.send(args.clone()).await;
    assert_error(
        &r,
        "mcp_server.permission_timeout",
        Some(json!({"request": "Post JSON", "seconds": "45"})),
    );
    let r = fx.send(args.clone()).await;
    assert_error(&r, "mcp_server.permission_unavailable", None);
    let r = fx.send(args).await;
    assert_error(&r, "mcp_server.busy", None);
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_g_unsupported_kind_is_never_asked() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let r = fx.send(fx.on(fx.w.chat)).await;
    assert_error(&r, "mcp_server.kind_unsupported", None);
    assert!(fx.k.asks().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_h_unsaved_draft_is_asked_and_sent() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let edit = RequestEdit::Url("{{base}}/echo?v=draft".into());
    fx.w.engine.edit_request(fx.w.echo, edit).await.unwrap();
    let v = fx.send_ok(fx.on(fx.w.echo)).await;
    let a = &fx.k.asks()[0];
    assert!(a.unsaved);
    assert!(a.snippet.contains("v=draft"), "{}", a.snippet);
    let body: Value = serde_json::from_str(v["body"].as_str().unwrap()).unwrap();
    let query = body["query"].to_string();
    assert!(query.contains("v=draft"), "{query}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_i_unknown_environment_is_refused_before_asking() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let mut args = fx.on(fx.w.post_json);
    args["environment"] = json!("Nope");
    let r = fx.send(args).await;
    assert_error(&r, "mcp_server.not_found", Some(json!({"id": "Nope"})));
    assert!(fx.k.asks().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_allowed_send_returns_the_masked_answer() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let v = fx.send_ok(fx.on(fx.w.post_json)).await;
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    for k in [
        "status",
        "elapsed_ms",
        "url",
        "headers",
        "body",
        "body_size",
        "truncated",
        "binary",
        "content_type",
    ] {
        assert!(keys.contains(&k), "{k}: {v}");
    }
    assert_eq!(v["status"], json!(200));
    assert!(v["elapsed_ms"].is_u64(), "{v}");
    assert!(v["body_size"].as_u64().unwrap() > 0, "{v}");
    let headers = v["headers"].as_array().unwrap();
    assert!(!headers.is_empty(), "{v}");
    for h in headers {
        assert!(h["name"].is_string() && h["value"].is_string(), "{h}");
    }
    assert_eq!(v["truncated"], json!(false));
    assert_eq!(v["binary"], json!(false));
    assert_eq!(v["content_type"], "application/json");
    assert!(v["url"].as_str().unwrap().contains("api_key=***"), "{v}");
    let body = v["body"].as_str().unwrap();
    assert!(body.contains("***") && !body.contains(JWT), "{body}");
    assert_eq!(fx.s.hits(), 1);
    assert_no_secret(&v.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_big_body_is_truncated_at_the_cap() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let v = fx.send_ok(fx.on(fx.w.big)).await;
    assert_eq!(v["truncated"], json!(true));
    assert_eq!(v["body_size"], json!(40960));
    assert!(v["body"].as_str().unwrap().len() <= 32768);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_binary_body_is_left_out() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let v = fx.send_ok(fx.on(fx.w.png)).await;
    assert_eq!(v["binary"], json!(true));
    assert_eq!(v["body_size"], json!(2000));
    assert!(v.get("body").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_server_gets_real_values_the_tool_hides_them() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(fx.w.dev),
        ..SendContext::default()
    };
    let plain =
        fx.w.engine
            .send_json(fx.w.echo, ctx, CancellationToken::new())
            .await
            .unwrap();
    let reflected = plain["response"]["body"]["text"].as_str().unwrap();
    for v in [TOKEN, HEADER_KEY, QUERY_KEY] {
        assert!(reflected.contains(v), "{v} not reflected:\n{reflected}");
    }
    let v = fx.send_ok(fx.on(fx.w.echo)).await;
    let text = v.to_string();
    assert_no_secret(&text);
    assert!(text.contains("***"), "{text}");
    assert_eq!(fx.s.hits(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_cancel_while_asking_reaches_the_asker() {
    let fx = Fx::start(vec![]).await;
    let cancel = CancellationToken::new();
    let call =
        fx.x.call("send_request", fx.on(fx.w.post_json), fx.cx(&cancel));
    let trigger = async {
        fx.k.wait_asks(1).await;
        cancel.cancel();
    };
    let (r, ()) = tokio::time::timeout(WAIT, async { tokio::join!(call, trigger) })
        .await
        .expect("the call ends");
    assert!(r.is_err(), "a result: {r:?}");
    assert!(fx.k.saw_cancel());
    assert_eq!(fx.s.hits(), 0);
    assert_eq!(fx.last().outcome, McpOutcome::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_cancel_during_the_send_ends_it() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let cancel = CancellationToken::new();
    let call = fx.x.call("send_request", fx.on(fx.w.hang), fx.cx(&cancel));
    let trigger = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };
    let r: Result<ToolResult, CallError> = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::join!(call, trigger).0
    })
    .await
    .expect("ends within 2 s after the cancel");
    assert!(r.is_err(), "a result: {r:?}");
    assert_eq!(fx.k.asks().len(), 1);
    let row = fx.last();
    assert_eq!(row.outcome, McpOutcome::Cancelled);
    assert_eq!(row.request.as_deref(), Some("Hang"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_send_outcomes_are_logged() {
    let fx = Fx::start(vec![
        Decision::Allow,
        Decision::Deny,
        Decision::Timeout { seconds: 45 },
    ])
    .await;
    let args = fx.on(fx.w.post_json);
    let workspace = Some(fx.w.root.display().to_string());

    fx.send_ok(args.clone()).await;
    let row = fx.last();
    assert_eq!(row.client, CLIENT);
    assert!(row.at_ms > 0);
    assert_eq!(row.tool, "send_request");
    assert_eq!(row.workspace, workspace);
    assert_eq!(row.request.as_deref(), Some("Post JSON"));
    assert_eq!(row.outcome, McpOutcome::Ok);
    assert_eq!(row.code, None);
    assert_eq!(row.status, Some(200));

    fx.send(args.clone()).await;
    let row = fx.last();
    assert_eq!(row.request.as_deref(), Some("Post JSON"));
    assert_eq!(row.outcome, McpOutcome::Denied);
    assert_eq!(row.code.as_deref(), Some("mcp_server.permission_denied"));
    assert_eq!(row.status, None);

    fx.send(args).await;
    let row = fx.last();
    assert_eq!(row.outcome, McpOutcome::Timeout);

    let rows = fx.act.list();
    assert_eq!(rows.len(), 3);
    assert!(rows.windows(2).all(|p| p[0].seq < p[1].seq), "{rows:?}");
}
