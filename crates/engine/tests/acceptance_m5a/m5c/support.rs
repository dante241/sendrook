//! Shared fixture of the assertion + runner suite ("Fixture chung"): the local server that
//! records every request before it answers, the `shop-api` workspace (collection `Shop`
//! with its requests, an empty folder `Orders`, environment `Staging` with the secret
//! `token` = `s3cret` and the prompt variable `order_id`), the spec and schema files the
//! assertions read, its untrusted copy and the data file, all in temp folders. Assertions
//! are set by each test through `RequestEdit::Assertions` + `save_request`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, mpsc};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Extra, Id, Item, RequestEdit, RunData, RunEvent, RunOptions,
    RunReport, RunTarget, SecretScope, SendContext, TestResult, TestSource, TrustDecision,
    UntrustedScripts, Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::MemoryStore;
use tempfile::TempDir;

pub use crate::support::*;

pub const SCRIPTED_POST: &str = r#"pm.test("s", () => pm.expect(pm.response.code).to.equal(200));"#;
pub const JSON_BODY: &str = r#"{"json":{"roles":["admin","dev"],"id":7,"name":"Ann"},"items":[{"id":1},{"id":3}],"price":12.5}"#;
pub const DATA_CSV: &str = "code,expected_status\n404,404\n200,200\n";

// ---------------------------------------------------------------- server

/// The fixture server of the clauses (see the module docs of `mod.rs`).
pub fn shop_server() -> Server {
    serve(route)
}

fn order_reply(rest: &str) -> Reply {
    match rest.split_once('/') {
        Some((_, "bad")) => Reply::json(200, r#"{"id":5}"#),
        Some((id, "hal")) => Reply::new(200, format!(r#"{{"id":"{id}","total":"x"}}"#))
            .header("Content-Type", "application/hal+json"),
        None if rest == "missing" => Reply::json(404, r#"{"error":"not found"}"#),
        None => Reply::json(
            200,
            &format!(r#"{{"id":"{rest}","total":12.5,"note":null}}"#),
        ),
        Some(_) => Reply::new(404, ""),
    }
}

fn route(hit: &Hit) -> Reply {
    let path = hit.path();
    if let Some(n) = path.strip_prefix("/status/") {
        let n: u16 = n.parse().unwrap_or(500);
        return Reply::json(n, &format!(r#"{{"code":{n}}}"#));
    }
    match path {
        "/json" => Reply::json(200, JSON_BODY)
            .header("X-Trace", "abc")
            .header("X-Count", "7"),
        "/orders/summary" => Reply::json(200, r#"{"count":2}"#),
        "/login" => Reply::json(200, r#"{"token":"t1"}"#).header("Set-Cookie", "sid=c00kie"),
        "/slow" => Reply::json(200, "{}").delayed(Duration::from_millis(1200)),
        "/big" => Reply::json(200, &format!(r#"{{"a":"{}"}}"#, "x".repeat(BIG_BYTES))),
        "/text" => Reply::new(200, "hello world").header("Content-Type", "text/plain"),
        "/schema.json" => Reply::json(200, r#"{"type":"object"}"#),
        p => match p.strip_prefix("/v1").unwrap_or(p).strip_prefix("/orders/") {
            Some(rest) => order_reply(rest),
            None => Reply::new(404, ""),
        },
    }
}

// ---------------------------------------------------------------- shop-api

#[derive(Clone, Copy, Debug)]
pub struct ShopIds {
    pub staging: Id,
    pub shop: Id,
    pub orders: Id,
    pub get_json: Id,
    pub get_order: Id,
    pub bad_order: Id,
    pub big: Id,
    pub text: Id,
    pub slow: Id,
    pub status: Id,
    pub scripted: Id,
    pub login: Id,
    pub me: Id,
    pub prompted: Id,
}

/// Names of the requests of `Shop`, in tree order.
pub const SHOP_REQUESTS: [&str; 11] = [
    "Get json",
    "Get order",
    "Bad order",
    "Big",
    "Text",
    "Slow",
    "Status",
    "Scripted",
    "Login",
    "Me",
    "Prompted",
];

pub fn shop_model(base: &str) -> (Workspace, ShopIds) {
    let get_json = request("Get json", "GET", &at("/json"));
    let get_order = request("Get order", "GET", &at("/orders/{{id}}"));
    let bad_order = request("Bad order", "GET", &at("/orders/5/bad"));
    let big = request("Big", "GET", &at("/big"));
    let text = request("Text", "GET", &at("/text"));
    let slow = request("Slow", "GET", &at("/slow"));
    let status = request("Status", "GET", &at("/status/{{code}}"));
    let scripted = scripted(
        request("Scripted", "GET", &at("/json")),
        post(SCRIPTED_POST),
    );
    let login = request("Login", "GET", &at("/login"));
    let me = with_headers(
        request("Me", "GET", &at("/json")),
        &[(
            "Authorization",
            r#"Bearer {{response("Login", "missing").body.token}}"#,
        )],
    );
    let prompted = request("Prompted", "GET", &at("/orders/{{order_id}}"));
    let orders = folder("Orders", vec![]);
    let mut items: Vec<Item> = [
        &get_json, &get_order, &bad_order, &big, &text, &slow, &status, &scripted, &login, &me,
        &prompted,
    ]
    .into_iter()
    .map(|r| Item::Request(r.clone()))
    .collect();
    items.push(Item::Folder(orders.clone()));
    let mut shop = collection("Shop", items);
    shop.variables = vec![var("id", "A1"), var("code", "200")];
    let staging = environment(
        "Staging",
        vec![
            var("baseUrl", base),
            var("expected_status", "200"),
            secret_var("token"),
            var_prompt("order_id", "A1"),
        ],
    );
    let ids = ShopIds {
        staging: staging.id,
        shop: shop.id,
        orders: orders.id,
        get_json: get_json.id,
        get_order: get_order.id,
        bad_order: bad_order.id,
        big: big.id,
        text: text.id,
        slow: slow.id,
        status: status.id,
        scripted: scripted.id,
        login: login.id,
        me: me.id,
        prompted: prompted.id,
    };
    // A workspace with scripts and no assertion is written as format 5.
    let mut ws = workspace_v(5, vec![shop]);
    ws.name = "shop-api".into();
    ws.environments = vec![staging];
    (ws, ids)
}

/// `openapi: <version>` spec of the orders API served at `server`; the `/orders/{id}/hal`
/// response has the one media key `hal_media`; `Order` requires `required`.
pub fn orders_spec(version: &str, server: &str, hal_media: &str, required: &str) -> String {
    let note = if version.starts_with("3.1") {
        r#"{type: [string, "null"]}"#
    } else {
        "{type: string, nullable: true}"
    };
    let ok = |schema: &str, media: &str| {
        format!(
            "          description: ok\n          content:\n            \"{media}\":\n              schema: {schema}\n"
        )
    };
    let order = "{$ref: '#/components/schemas/Order'}";
    format!(
        "openapi: {version}\ninfo: {{title: Orders, version: '1'}}\nservers:\n  - url: \"{server}\"\npaths:\n  /orders/{{id}}:\n    get:\n      parameters:\n        - {{name: id, in: path, required: true, schema: {{type: string}}}}\n      responses:\n        '200':\n{}        4XX:\n{}  /orders/summary:\n    get:\n      responses:\n        '200':\n{}  /orders/{{id}}/bad:\n    get:\n      responses:\n        '200':\n{}  /orders/{{id}}/hal:\n    get:\n      responses:\n        '200':\n{}components:\n  schemas:\n    Order:\n      type: object\n      required: [{required}]\n      properties:\n        id: {{type: string}}\n        total: {{type: number}}\n        note: {note}\n",
        ok(order, "application/json"),
        ok("{type: object, required: [error]}", "application/json"),
        ok("{type: object, required: [count]}", "application/json"),
        ok(order, "application/json"),
        ok(order, hal_media),
    )
}

pub const ORDER_SCHEMA: &str = r#"{"type":"object","required":["id","total"],"properties":{"id":{"type":"string"},"total":{"type":"number"}}}"#;
pub const JSON_SCHEMA: &str = r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","required":["json","items"],"properties":{"json":{"type":"object","properties":{"id":{"type":"integer"}}}}}"#;

/// Writes the spec and schema files of the fixture into the workspace at `root` (and
/// `outside.json` next to it).
pub fn write_specs(root: &Path, base: &str) {
    let put = |rel: &str, text: &str| write_file(&root.join(rel), text.as_bytes());
    let root_url = format!("{base}/");
    put(
        "specs/orders.yaml",
        &orders_spec("3.0.3", &root_url, "application/json", "id, total"),
    );
    put(
        "specs/orders-v1.yaml",
        &orders_spec(
            "3.0.3",
            &format!("{base}/v1"),
            "application/json",
            "id, total",
        ),
    );
    put(
        "specs/orders31.yaml",
        &orders_spec("3.1.0", &root_url, "application/json", "id, total"),
    );
    put(
        "specs/hal-plus.yaml",
        &orders_spec("3.0.3", &root_url, "application/*+json", "id, total"),
    );
    put(
        "specs/hal-any.yaml",
        &orders_spec("3.0.3", &root_url, "*/*", "id, total"),
    );
    put(
        "specs/swagger.json",
        r#"{"swagger": "2.0", "info": {"title": "Old", "version": "1"}, "paths": {}}"#,
    );
    put("schemas/json.json", JSON_SCHEMA);
    put("schemas/order.json", ORDER_SCHEMA);
    put("schemas/broken.json", "{not json");
    put(
        "schemas/remote.json",
        &format!(r#"{{"$ref": "{base}/schema.json"}}"#),
    );
    write_file(
        &root.parent().unwrap().join("outside.json"),
        br#"{"type":"object"}"#,
    );
}

// ---------------------------------------------------------------- fixture

/// The open, trusted `shop-api` (`Staging` selected, `token` = `s3cret`) under `tmp/shop-api`.
pub struct Fx {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub engine: Engine,
    pub ids: ShopIds,
}

pub async fn fixture() -> Fx {
    fixture_with(|_, _| {}).await
}

/// `shop-api` with `edit` applied to the model before it is written.
pub async fn fixture_with(edit: impl FnOnce(&mut Workspace, &ShopIds)) -> Fx {
    let server = shop_server();
    let (mut ws, ids) = shop_model(&server.base);
    edit(&mut ws, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shop-api");
    fs::create_dir_all(&root).unwrap();
    save_workspace(&root, &ws);
    write_specs(&root, &server.base);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.staging)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.staging },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Fx {
        tmp,
        root,
        data,
        store,
        server,
        engine,
        ids,
    }
}

impl Fx {
    pub async fn edit(&self, id: Id, edit: RequestEdit) {
        self.engine.edit_request(id, edit).await.unwrap();
    }

    /// Sets the assertion rows of `id` and saves it.
    pub async fn set(&self, id: Id, rows: Vec<Assertion>) {
        self.edit(id, RequestEdit::Assertions(rows)).await;
        self.engine.save_request(id).await.unwrap();
    }

    /// Points `id` at `{{baseUrl}}<path>` and saves it.
    pub async fn set_url(&self, id: Id, path: &str) {
        self.edit(id, RequestEdit::Url(at(path))).await;
        self.engine.save_request(id).await.unwrap();
    }

    pub async fn send_ctx(&self, id: Id, ctx: SendContext) -> Done {
        done(
            self.engine
                .execute(id, ctx, CancellationToken::new())
                .await
                .unwrap(),
        )
    }

    pub async fn send(&self, id: Id) -> Done {
        self.send_ctx(id, SendContext::default()).await
    }

    /// Sets `rows` on `id`, sends it and returns its assertion results.
    pub async fn checks(&self, id: Id, rows: Vec<Assertion>) -> Vec<TestResult> {
        self.set(id, rows).await;
        asserted(&self.send(id).await.tests)
    }

    /// [`Fx::checks`] on `Status` pointed at `path`.
    pub async fn checks_at(&self, path: &str, rows: Vec<Assertion>) -> Vec<TestResult> {
        self.set_url(self.ids.status, path).await;
        self.checks(self.ids.status, rows).await
    }

    /// The one assertion result of `row` on `Status` pointed at `path`.
    pub async fn check_at(&self, path: &str, row: Assertion) -> TestResult {
        let mut all = self.checks_at(path, vec![row]).await;
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    /// Opens a copy of the workspace in another folder (not trusted) on the same engine.
    pub async fn open_copy(&self) -> TempDir {
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("shop-api");
        copy_dir(&self.root, &copy);
        self.engine.open_workspace(&copy).await.unwrap();
        self.engine
            .select_environment(Some(self.ids.staging))
            .await
            .unwrap();
        other
    }

    /// Runs with a live receiver and returns every event sent.
    pub async fn run(
        &self,
        target: RunTarget,
        options: RunOptions,
    ) -> (Result<RunReport, EngineError>, Vec<RunEvent>) {
        self.run_until(target, options, |_| false, None).await
    }

    pub async fn report(&self, target: RunTarget, options: RunOptions) -> RunReport {
        self.run(target, options).await.0.expect("run failed")
    }

    /// Runs and cancels at the first event matching `when` (once the server received a
    /// request on `arrival`, if given).
    pub async fn run_until(
        &self,
        target: RunTarget,
        options: RunOptions,
        when: impl Fn(&RunEvent) -> bool,
        arrival: Option<&str>,
    ) -> (Result<RunReport, EngineError>, Vec<RunEvent>) {
        let (tx, mut rx) = mpsc::channel(1024);
        let cancel = CancellationToken::new();
        let run = self
            .engine
            .run_collection(target, options, tx, cancel.clone());
        let watch = async {
            let mut events = vec![];
            while let Some(e) = rx.recv().await {
                if !cancel.is_cancelled() && when(&e) {
                    if let Some(path) = arrival {
                        while self.server.count_path(path) == 0 {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                    }
                    cancel.cancel();
                }
                events.push(e);
            }
            events
        };
        tokio::join!(run, watch)
    }

    /// `data.csv` of the fixture, written into the temp folder and loaded.
    pub fn data_csv(&self) -> RunData {
        let path = self.tmp.path().join("data.csv");
        fs::write(&path, DATA_CSV).unwrap();
        sendrook_engine::load_run_data(&path).unwrap()
    }
}

pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn item(id: Id) -> RunTarget {
    RunTarget::Item(id)
}

pub fn in_mode(mode: UntrustedScripts) -> SendContext {
    ctx(mode)
}

// ---------------------------------------------------------------- rows and results

pub fn row(target: AssertTarget, op: AssertOp, expected: &str) -> Assertion {
    Assertion {
        target,
        op,
        expected: expected.into(),
        enabled: true,
        extra: Extra::new(),
    }
}

pub fn status(op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::Status, op, expected)
}

pub fn header(name: &str, op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::Header { name: name.into() }, op, expected)
}

pub fn time(op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::ResponseTime, op, expected)
}

pub fn json(path: &str, op: AssertOp, expected: &str) -> Assertion {
    row(AssertTarget::JsonPath { path: path.into() }, op, expected)
}

pub fn schema(path: &str) -> Assertion {
    row(AssertTarget::Schema { path: path.into() }, AssertOp::Eq, "")
}

pub fn openapi(path: &str) -> Assertion {
    row(
        AssertTarget::OpenApi { path: path.into() },
        AssertOp::Eq,
        "",
    )
}

/// The assertion results among `tests`, in order.
pub fn asserted(tests: &[TestResult]) -> Vec<TestResult> {
    tests
        .iter()
        .filter(|t| t.source == TestSource::Assertion)
        .cloned()
        .collect()
}

/// `reason.code` of a result (empty without a reason).
pub fn reason(t: &TestResult) -> String {
    t.reason
        .as_ref()
        .map(|d| d.code.clone())
        .unwrap_or_default()
}

pub fn reason_arg(t: &TestResult, key: &str) -> String {
    t.reason
        .as_ref()
        .and_then(|d| d.args.get(key).cloned())
        .unwrap_or_default()
}

pub fn names(tests: &[TestResult]) -> Vec<String> {
    tests.iter().map(|t| t.name.clone()).collect()
}

/// Asserts a failed result with reason `code`.
#[track_caller]
pub fn fails_with(t: &TestResult, code: &str) {
    assert!(!t.passed, "{t:?}");
    assert_eq!(reason(t), code, "{t:?}");
}

#[track_caller]
pub fn passes(t: &TestResult) {
    assert!(t.passed, "{t:?}");
}
