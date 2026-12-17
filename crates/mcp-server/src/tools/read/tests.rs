//! Tests of the tool definitions and the read tools of Toolbox X over workspaces W
//! (trusted), U (not trusted) and N (trusted, 450 requests), with fake workspaces F and
//! fake asker K. Every structured content that is not an error is checked against the
//! tool's `outputSchema` with `boon`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-11.a–e | `ac11_*` (AC-11.e also in every `call_ok`) |
//! | AC-12.a–c | `ac12_*` |
//! | AC-13.a–e | `ac13_*` |
//! | AC-14.b–d | `ac14_*` |
//! | AC-15.b–c | `ac15_*` |

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use boon::{Compiler, Draft, Schemas};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::{BoxFuture, CallCx, ToolResult, Tools};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, NewItem, ParentRef, RawLang, RequestEdit,
    RequestKind, SecretScope, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_test_support::ai::EchoServer;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::PAGE_SIZE;
use crate::service::Activity;
use crate::tools::{Decision, PermissionAsk, PermissionAsker, Toolbox, Workspaces};

const CLIENT: &str = "probe-client";
const TOKEN: &str = "s3cret";
const QUERY_KEY: &str = "k-query-1";
const HEADER_KEY: &str = "k-header-1";
const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
const PEM_BODY: &str = "MIIBVQ";
const TOOLS: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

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

/// Fake asker K: records every ask and denies it.
#[derive(Default)]
struct FakeAsker {
    asks: Mutex<Vec<PermissionAsk>>,
}

impl PermissionAsker for FakeAsker {
    fn ask(&self, ask: PermissionAsk, _cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        self.asks.lock().unwrap().push(ask);
        Box::pin(async { Decision::Deny })
    }
}

/// A workspace shaped like W.
struct Ws {
    root: PathBuf,
    engine: Arc<Engine>,
    dev: Id,
    prod: Id,
    auth: Id,
    post_json: Id,
    chat: Id,
}

/// Server S, workspaces W, U (and N when asked for) behind fake F, asker K and Toolbox X.
struct Fx {
    _tmp: TempDir,
    s: EchoServer,
    w: Ws,
    u: Ws,
    n: Option<PathBuf>,
    k: Arc<FakeAsker>,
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

/// Workspace W at `root`: `Dev` (selected, `base = <base>`, secret `token = s3cret`),
/// `Prod`; `Shop` → `Auth` → `Post JSON`, `Echo`; `Shop` → `Get uuid`, `Big`, `Png`,
/// `Hang`, `Chat` (WebSocket).
async fn shop(shared: &Arc<EngineShared>, root: PathBuf, base: &str) -> Ws {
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
        r#"{{"name":"Sendrook","jwt":"{JWT}","key":"-----BEGIN PRIVATE KEY-----\n{PEM_BODY}\n-----END PRIVATE KEY-----"}}"#
    );
    let in_auth = ParentRef::Folder(auth);
    let post_json = add(&e, in_auth, "Post JSON", credentialed("/post", post_body)).await;
    let echo_body = r#"{"t":"{{token}}"}"#.to_owned();
    add(&e, in_auth, "Echo", credentialed("/echo", echo_body)).await;
    let in_shop = ParentRef::Collection(collection);
    for (name, url) in [
        ("Get uuid", "{{base}}/uuid"),
        ("Big", "{{base}}/big"),
        ("Png", "{{base}}/png"),
        ("Hang", "http://127.0.0.1:9/"),
    ] {
        add(&e, in_shop, name, vec![RequestEdit::Url(url.into())]).await;
    }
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
        auth,
        post_json,
        chat,
    }
}

/// Workspace N at `root`: collection `Many` with `R000`…`R449`.
async fn many(shared: &Arc<EngineShared>, root: &Path, base: &str) -> Arc<Engine> {
    let e = Engine::with_shared(Arc::clone(shared));
    e.create_workspace(root, "Many", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let dev = add_env(&e, "Dev", vec![var("base", base, false)]).await;
    e.select_environment(Some(dev)).await.unwrap();
    let (collection, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "Many", None)
        .await
        .unwrap();
    for i in 0..450 {
        let url = RequestEdit::Url("{{base}}/uuid".into());
        add(
            &e,
            ParentRef::Collection(collection),
            &format!("R{i:03}"),
            vec![url],
        )
        .await;
    }
    Arc::new(e)
}

impl Fx {
    async fn start() -> Fx {
        Self::build(false).await
    }

    async fn with_n() -> Fx {
        Self::build(true).await
    }

    async fn build(with_n: bool) -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let shared = EngineShared::new(SharedOptions {
            settings_path: Some(tmp.path().join("cfg").join("settings.json")),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let s = EchoServer::start().await;
        let w = shop(&shared, tmp.path().join("w"), &s.url()).await;
        let u = shop(&shared, tmp.path().join("u"), &s.url()).await;
        u.engine
            .set_workspace_trust(TrustDecision::Revoke)
            .await
            .unwrap();
        let mut roots = vec![
            (w.root.clone(), Arc::clone(&w.engine)),
            (u.root.clone(), Arc::clone(&u.engine)),
        ];
        let n = if with_n {
            let root = tmp.path().join("n");
            roots.push((root.clone(), many(&shared, &root, &s.url()).await));
            Some(root)
        } else {
            None
        };
        let k = Arc::new(FakeAsker::default());
        let x = Toolbox::new(
            Arc::new(FakeWorkspaces { roots }),
            Arc::clone(&k) as Arc<dyn PermissionAsker>,
            Arc::new(Activity::new()),
        );
        Fx {
            _tmp: tmp,
            s,
            w,
            u,
            n,
            k,
            x,
        }
    }

    fn n_root(&self) -> &Path {
        self.n.as_deref().unwrap()
    }

    async fn call(&self, tool: &str, args: Value) -> ToolResult {
        let cx = CallCx {
            client: CLIENT.into(),
            cancel: CancellationToken::new(),
        };
        self.x.call(tool, args, cx).await.unwrap()
    }

    /// The structured content of a call that must not fail, checked against the
    /// tool's `outputSchema`.
    async fn call_ok(&self, tool: &str, args: Value) -> Value {
        let r = self.call(tool, args).await;
        assert!(!r.is_error, "{tool}: {}", r.structured);
        let def = (self.x.list().into_iter())
            .find(|d| d.name == tool)
            .unwrap();
        let mut compiler = Compiler::new();
        compiler.set_default_draft(Draft::V2020_12);
        let mut schemas = Schemas::new();
        let url = format!("http://tools.test/{tool}/out.json");
        compiler.add_resource(&url, def.output_schema).unwrap();
        let index = compiler.compile(&url, &mut schemas).unwrap();
        if let Err(e) = schemas.validate(&r.structured, index) {
            panic!("{tool}: {e}\n{}", r.structured);
        }
        r.structured
    }

    fn on(&self, ws: &Ws, id: Id) -> Value {
        json!({"workspace": ws.root, "request_id": id.to_string()})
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

/// Every request node of `nodes` in tree order.
fn requests(nodes: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for n in nodes.as_array().into_iter().flatten() {
        if n["kind"] == "request" {
            out.push(n.clone());
        }
        out.extend(requests(&n["children"]));
    }
    out
}

/// The node named `name` anywhere in `nodes`.
fn node(nodes: &Value, name: &str) -> Option<Value> {
    for n in nodes.as_array().into_iter().flatten() {
        if n["name"] == name {
            return Some(n.clone());
        }
        if let Some(found) = node(&n["children"], name) {
            return Some(found);
        }
    }
    None
}

fn names(nodes: &[Value]) -> Vec<String> {
    nodes
        .iter()
        .map(|n| n["name"].as_str().unwrap().to_owned())
        .collect()
}

fn root(p: &Path) -> Value {
    json!(p.display().to_string())
}

/// All pages of `list_collections {workspace}`.
async fn pages(fx: &Fx, workspace: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let mut args = json!({"workspace": workspace});
    loop {
        let page = fx.call_ok("list_collections", args.clone()).await;
        let next = page.get("nextCursor").cloned();
        out.push(page);
        match next {
            Some(c) => args["cursor"] = c,
            None => return out,
        }
        assert!(out.len() < 10, "endless pages");
    }
}

fn tool_defs(fx: &Fx) -> Vec<Value> {
    (fx.x.list().into_iter())
        .map(|d| {
            json!({"name": d.name, "title": d.title, "description": d.description,
                "inputSchema": d.input_schema, "outputSchema": d.output_schema,
                "annotations": d.annotations})
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_four_tools_in_order() {
    let fx = Fx::start().await;
    let got: Vec<String> = fx.x.list().into_iter().map(|d| d.name).collect();
    assert_eq!(got, TOOLS);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_every_tool_is_described_with_closed_schemas() {
    let fx = Fx::start().await;
    for t in tool_defs(&fx) {
        for field in ["title", "description"] {
            assert!(
                t[field].as_str().is_some_and(|s| !s.is_empty()),
                "{field}: {t}"
            );
        }
        assert_eq!(t["inputSchema"]["type"], "object", "{t}");
        assert_eq!(
            t["inputSchema"]["additionalProperties"],
            json!(false),
            "{t}"
        );
        assert_eq!(t["outputSchema"]["type"], "object", "{t}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_annotations_mark_reads_and_the_send() {
    let fx = Fx::start().await;
    for t in tool_defs(&fx) {
        let want = match t["name"].as_str().unwrap() {
            "send_request" => json!({"readOnlyHint": false, "destructiveHint": true,
                "idempotentHint": false, "openWorldHint": true}),
            _ => json!({"readOnlyHint": true, "openWorldHint": false}),
        };
        assert_eq!(t["annotations"], want, "{}", t["name"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_required_arguments() {
    let fx = Fx::start().await;
    for t in tool_defs(&fx) {
        let required = &t["inputSchema"]["required"];
        match t["name"].as_str().unwrap() {
            "list_workspaces" => assert!(required.is_null() || *required == json!([])),
            "list_collections" => assert_eq!(*required, json!(["workspace"])),
            _ => assert_eq!(*required, json!(["workspace", "request_id"]), "{t}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_schemas_compile_and_read_outputs_match_them() {
    let fx = Fx::with_n().await;
    let mut compiler = Compiler::new();
    compiler.set_default_draft(Draft::V2020_12);
    let mut schemas = Schemas::new();
    for t in tool_defs(&fx) {
        let name = t["name"].as_str().unwrap();
        for field in ["inputSchema", "outputSchema"] {
            let url = format!("http://tools.test/{name}/{field}.json");
            compiler.add_resource(&url, t[field].clone()).unwrap();
            if let Err(e) = compiler.compile(&url, &mut schemas) {
                panic!("{name} {field}: {e}");
            }
        }
    }
    fx.call_ok("list_workspaces", json!({})).await;
    fx.call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    fx.call_ok(
        "list_collections",
        json!({"workspace": fx.w.root, "query": "uuid"}),
    )
    .await;
    fx.call_ok("get_request", fx.on(&fx.w, fx.w.post_json))
        .await;
    assert_eq!(pages(&fx, fx.n_root()).await.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_only_trusted_workspaces_in_order() {
    let fx = Fx::with_n().await;
    let v = fx.call_ok("list_workspaces", json!({})).await;
    let got: Vec<Value> = (v["workspaces"].as_array().unwrap().iter())
        .map(|w| w["workspace"].clone())
        .collect();
    assert_eq!(got, [root(&fx.w.root), root(fx.n_root())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_workspace_entry_with_its_environments() {
    let fx = Fx::start().await;
    let v = fx.call_ok("list_workspaces", json!({})).await;
    assert_eq!(
        v["workspaces"][0],
        json!({"workspace": root(&fx.w.root), "name": "Shop", "environments": [
            {"id": fx.w.dev.to_string(), "name": "Dev", "active": true},
            {"id": fx.w.prod.to_string(), "name": "Prod", "active": false}]})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_unknown_argument_is_invalid() {
    let fx = Fx::start().await;
    let r = fx.call("list_workspaces", json!({"x": 1})).await;
    assert_error(&r, "mcp_server.invalid_arguments", None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_tree_of_collection_folder_request() {
    let fx = Fx::start().await;
    let v = fx
        .call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    let nodes = &v["nodes"];
    let shop = node(nodes, "Shop").expect("Shop");
    assert_eq!(shop["kind"], "collection");
    let auth = node(&shop["children"], "Auth").expect("Auth in Shop");
    assert_eq!(auth["kind"], "folder");
    let post = node(&auth["children"], "Post JSON").expect("Post JSON in Auth");
    assert_eq!(post["kind"], "request");
    assert_eq!(post["id"], json!(fx.w.post_json.to_string()));
    assert_eq!(post["request_kind"], "http");
    assert_eq!(post["method"], "POST");
    for r in requests(nodes) {
        for field in ["id", "request_kind", "method", "url"] {
            assert!(r.get(field).is_some(), "{field}: {r}");
        }
    }
    let chat = node(nodes, "Chat").unwrap();
    assert_eq!(chat["request_kind"], "websocket");
    assert_eq!(chat["id"], json!(fx.w.chat.to_string()));
    assert!(v.get("nextCursor").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_urls_are_composed_and_redacted() {
    let fx = Fx::start().await;
    let r = fx
        .call("list_collections", json!({"workspace": fx.w.root}))
        .await;
    assert!(!r.is_error, "{}", r.structured);
    let post = node(&r.structured["nodes"], "Post JSON").unwrap();
    assert_eq!(post["url"], "{{base}}/post?api_key=***");
    assert!(!r.structured.to_string().contains(QUERY_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_query_keeps_matching_requests_and_their_parents() {
    let fx = Fx::start().await;
    let v = fx
        .call_ok(
            "list_collections",
            json!({"workspace": fx.w.root, "query": "uuid"}),
        )
        .await;
    assert_eq!(names(&requests(&v["nodes"])), ["Get uuid"]);
    assert!(node(&v["nodes"], "Shop").is_some(), "{v}");
    assert!(node(&v["nodes"], "Post JSON").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_pages_of_200_requests_until_the_end() {
    let fx = Fx::with_n().await;
    let all = pages(&fx, fx.n_root()).await;
    let counts: Vec<usize> = all.iter().map(|p| requests(&p["nodes"]).len()).collect();
    assert_eq!(counts, [PAGE_SIZE, PAGE_SIZE, 50]);
    assert!(all[0]["nextCursor"].is_string());
    assert!(all[1]["nextCursor"].is_string());
    assert!(all[2].get("nextCursor").is_none());
    for page in &all {
        assert_eq!(names(page["nodes"].as_array().unwrap()), ["Many"]);
    }
    let got: Vec<String> = all
        .iter()
        .flat_map(|p| names(&requests(&p["nodes"])))
        .collect();
    let want: Vec<String> = (0..450).map(|i| format!("R{i:03}")).collect();
    assert_eq!(got, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_bad_cursor_unknown_workspace_extra_argument() {
    let fx = Fx::start().await;
    let w = &fx.w.root;
    for (args, code) in [
        (
            json!({"workspace": w, "cursor": "zzz"}),
            "mcp_server.invalid_arguments",
        ),
        (json!({"workspace": "/nope"}), "mcp_server.not_found"),
        (
            json!({"workspace": w, "extra": 1}),
            "mcp_server.invalid_arguments",
        ),
        (json!({}), "mcp_server.invalid_arguments"),
    ] {
        let r = fx.call("list_collections", args).await;
        assert_error(&r, code, None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_get_request_returns_the_masked_request() {
    let fx = Fx::start().await;
    let r = fx.call("get_request", fx.on(&fx.w, fx.w.post_json)).await;
    assert!(!r.is_error, "{}", r.structured);
    let v = &r.structured;
    assert_eq!(v["method"], "POST");
    assert_eq!(v["url"], "{{base}}/post?api_key=***");
    assert_eq!(v["unsaved"], json!(false));
    let header = (v["headers"].as_array().unwrap().iter())
        .find(|h| h["name"] == "X-Api-Key")
        .expect("X-Api-Key");
    assert_eq!(header["value"], "***");
    let param = (v["params"].as_array().unwrap().iter())
        .find(|p| p["name"] == "api_key")
        .expect("api_key");
    assert_eq!(param["value"], "***");
    assert_eq!(v["auth"]["token"], "{{token}}", "{v}");
    let body = v["body"].to_string();
    assert!(!body.contains(JWT) && body.contains("***"), "{body}");
    let text = v.to_string();
    assert_no_secret(&text);
    assert!(!text.contains(PEM_BODY), "{text}");
    fx.call_ok("get_request", fx.on(&fx.w, fx.w.post_json))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_unsaved_draft_is_read() {
    let fx = Fx::start().await;
    let edit = RequestEdit::Url("{{base}}/post2".into());
    fx.w.engine
        .edit_request(fx.w.post_json, edit)
        .await
        .unwrap();
    let v = fx
        .call_ok("get_request", fx.on(&fx.w, fx.w.post_json))
        .await;
    assert!(v["url"].as_str().unwrap().contains("/post2"), "{v}");
    assert_eq!(v["unsaved"], json!(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_unsupported_kind_unknown_id_and_folder() {
    let fx = Fx::start().await;
    let chat = fx.call("get_request", fx.on(&fx.w, fx.w.chat)).await;
    assert_error(
        &chat,
        "mcp_server.kind_unsupported",
        Some(json!({"kind": "websocket"})),
    );
    let unknown = Id::new();
    let r = fx.call("get_request", fx.on(&fx.w, unknown)).await;
    assert_error(
        &r,
        "mcp_server.not_found",
        Some(json!({"id": unknown.to_string()})),
    );
    let folder = fx.call("get_request", fx.on(&fx.w, fx.w.auth)).await;
    assert_error(
        &folder,
        "mcp_server.kind_unsupported",
        Some(json!({"kind": "folder"})),
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_request_takes_an_environment_by_name_or_id_and_refuses_an_unknown_one() {
    let fx = Fx::start().await;
    for env in ["Prod".to_owned(), fx.w.prod.to_string()] {
        let mut args = fx.on(&fx.w, fx.w.post_json);
        args["environment"] = json!(env);
        fx.call_ok("get_request", args).await;
    }
    let mut args = fx.on(&fx.w, fx.w.post_json);
    args["environment"] = json!("Nope");
    let r = fx.call("get_request", args).await;
    assert_error(&r, "mcp_server.not_found", Some(json!({"id": "Nope"})));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_untrusted_workspace_is_refused_before_asking() {
    let fx = Fx::start().await;
    let on_u = fx.on(&fx.u, fx.u.post_json);
    for (tool, args) in [
        ("list_collections", json!({"workspace": fx.u.root})),
        ("get_request", on_u.clone()),
        ("send_request", on_u),
    ] {
        let r = fx.call(tool, args).await;
        assert_error(&r, "workspace.trust_required", None);
    }
    assert!(fx.k.asks.lock().unwrap().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_revoked_trust_applies_to_the_next_call() {
    let fx = Fx::start().await;
    fx.call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    fx.w.engine
        .set_workspace_trust(TrustDecision::Revoke)
        .await
        .unwrap();
    let r = fx
        .call("list_collections", json!({"workspace": fx.w.root}))
        .await;
    assert_error(&r, "workspace.trust_required", None);
    let v = fx.call_ok("list_workspaces", json!({})).await;
    assert_eq!(v["workspaces"], json!([]), "{v}");
}
