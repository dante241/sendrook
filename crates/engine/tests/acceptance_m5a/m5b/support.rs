//! Shared fixture of the runner suite: the local server of the "Fixture chung" (every
//! request recorded with its arrival time), the `shop-api` workspace (collections `Shop`,
//! `Broken`, `Slow`, `Empty`; environments `Staging` and `Secure`), its untrusted copy,
//! the data files and an engine over an in-memory secret store and a temp data dir
//! (history on). Everything lives in temp directories removed on drop.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, mpsc};
use sendrook_model::{
    Id, Item, RunData, RunEvent, RunItem, RunOptions, RunReport, RunTarget, SecretScope,
    TrustDecision, Variables, Workspace,
};
use sendrook_storage::MemoryStore;
use tempfile::TempDir;

pub use crate::support::*;

// ---------------------------------------------------------------- scripts of the fixture

pub const CUSTOMERS_PRE: &str = r#"pm.collectionVariables.set("seen", String(Number(pm.collectionVariables.get("seen")) + 1));"#;
pub const GET_CUSTOMER_POST: &str = r#"pm.test("status 200", () => pm.response.to.have.status(200)); pm.environment.set("last", pm.response.json().id); console.log("token", pm.environment.get("token"));"#;
pub const CREATE_ORDER_PRE: &str = r#"pm.variables.set("it", String(pm.info.iteration)); pm.variables.set("count", String(pm.info.iterationCount)); pm.variables.set("keys", Object.keys(pm.iterationData.toObject()).join("+"));"#;
pub const CREATE_ORDER_POST: &str = r#"pm.test("echo customer", () => pm.expect(pm.response.json().json.customer).to.eql(pm.iterationData.has("customer") ? pm.iterationData.get("customer") : pm.environment.get("customer")));"#;
pub const PING_POST: &str =
    r#"pm.test("ping < ok & \"fast\"", () => pm.response.to.have.status(200));"#;
pub const ORDER_BODY: &str =
    r#"{"customer":"{{customer}}","tier":"{{tier}}","seen":"{{seen}}","last":"{{last}}"}"#;

pub const CUSTOMERS_CSV: &[u8] = b"customer,tier\r\nacme,\"gold, plus\"\r\nglobex,silver\r\n";
pub const CUSTOMERS_JSON: &str = r#"[{"customer":"acme","tier":"gold, plus","n":1,"vip":true,"meta":null},{"customer":"globex","tier":"silver","n":2.5,"vip":false,"meta":{"a":[1]}}]"#;

// ---------------------------------------------------------------- server

/// Arrival time and target (path + query) of every request, in arrival order.
pub type Arrivals = Arc<Mutex<Vec<(Instant, String)>>>;

/// The fixture server: `GET /customers/<id>` → `{"id":"<id>"}` (header `X-Seen-Token` echoes
/// the request's `X-Token`), `POST /echo`, `GET /plain`,
/// `GET /status/404`, `GET /bin` (`00 FF`), `GET /slow` (after 1.5 s).
pub fn shop_server() -> (Server, Arrivals) {
    let arrivals: Arrivals = Arc::default();
    let rec = arrivals.clone();
    let server = serve(move |hit| {
        rec.lock()
            .unwrap()
            .push((Instant::now(), hit.target.clone()));
        route(hit)
    });
    (server, arrivals)
}

fn route(hit: &Hit) -> Reply {
    match (hit.method.as_str(), hit.path()) {
        ("GET", p) if p.starts_with("/customers/") => Reply::json(
            200,
            &serde_json::json!({ "id": &p["/customers/".len()..] }).to_string(),
        )
        .header("X-Seen-Token", &hit.header("x-token").unwrap_or_default()),
        ("GET", "/bin") => {
            Reply::new(200, vec![0x00, 0xFF]).header("Content-Type", "application/octet-stream")
        }
        ("POST", "/echo") => {
            let json: serde_json::Value =
                serde_json::from_slice(&hit.body).unwrap_or(serde_json::Value::Null);
            let args: serde_json::Map<String, serde_json::Value> = query_pairs(&hit.target)
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(v)))
                .collect();
            let headers: serde_json::Map<String, serde_json::Value> = hit
                .headers
                .iter()
                .map(|(k, v)| (k.to_lowercase(), serde_json::Value::String(v.clone())))
                .collect();
            let body = serde_json::json!({ "json": json, "args": args, "headers": headers });
            Reply::json(200, &body.to_string())
        }
        ("GET", "/plain") => Reply::ok(),
        ("GET", "/status/404") => Reply::new(404, ""),
        ("GET", "/slow") => Reply::ok().delayed(Duration::from_millis(1500)),
        _ => Reply::new(404, ""),
    }
}

// ---------------------------------------------------------------- shop-api

/// Ids of the `shop-api` items.
#[derive(Clone, Copy, Debug)]
pub struct ShopIds {
    pub staging: Id,
    pub secure: Id,
    pub shop: Id,
    pub customers: Id,
    pub get_customer: Id,
    pub create_order: Id,
    pub admin: Id,
    pub stats: Id,
    pub binary: Id,
    pub broken: Id,
    pub missing: Id,
    pub down: Id,
    pub throws: Id,
    pub late: Id,
    pub ping: Id,
    pub needs_prompt: Id,
    pub never: Id,
    pub slow_collection: Id,
    pub slow: Id,
    pub after: Id,
    pub empty: Id,
}

/// The `shop-api` model for a server at `base`.
pub fn shop_model(base: &str) -> (Workspace, ShopIds) {
    let get_customer = scripted(
        with_headers(
            request("Get customer", "GET", &at("/customers/{{customer}}")),
            &[("X-Token", "{{token}}")],
        ),
        post(GET_CUSTOMER_POST),
    );
    let create_order = scripted(
        with_headers(
            json_body(request("Create order", "POST", &at("/echo")), ORDER_BODY),
            &[
                ("X-It", "{{it}}"),
                ("X-Count", "{{count}}"),
                ("X-Keys", "{{keys}}"),
            ],
        ),
        both(CREATE_ORDER_PRE, CREATE_ORDER_POST),
    );
    let stats = request("Stats", "GET", &at("/plain?it={{it}}"));
    let binary = request("Binary", "GET", &at("/bin"));
    let mut customers = folder("Customers", vec![Item::Request(get_customer.clone())]);
    customers.scripts = pre(CUSTOMERS_PRE);
    let admin = folder(
        "Admin",
        vec![Item::Request(stats.clone()), Item::Request(binary.clone())],
    );
    let mut shop = collection(
        "Shop",
        vec![
            Item::Folder(customers.clone()),
            Item::Request(create_order.clone()),
            Item::Folder(admin.clone()),
        ],
    );
    shop.variables = vec![var("seen", "0")];

    let missing = scripted(
        request("Missing", "GET", &at("/status/404")),
        post(MISSING_POST),
    );
    let down = request("Down", "GET", "http://127.0.0.1:1/");
    let throws = scripted(request("Throws", "GET", &at("/plain")), pre(BROKEN_PRE));
    let late = scripted(
        request("Late", "GET", &at("/plain")),
        post(POST_BROKEN_POST),
    );
    let ping = scripted(request("Ping", "GET", &at("/plain")), post(PING_POST));
    let needs_prompt = request("Needs prompt", "GET", &at("/plain?who={{who}}"));
    let never = request("Never", "GET", &at("/plain?never=1"));
    let broken = collection(
        "Broken",
        [
            &missing,
            &down,
            &throws,
            &late,
            &ping,
            &needs_prompt,
            &never,
        ]
        .into_iter()
        .map(|r| Item::Request(r.clone()))
        .collect(),
    );

    let slow = request("Slow", "GET", &at("/slow"));
    let after = request("After", "GET", &at("/plain?after=1"));
    let slow_collection = collection(
        "Slow",
        vec![Item::Request(slow.clone()), Item::Request(after.clone())],
    );
    let empty = collection("Empty", vec![]);

    let common = |token| {
        vec![
            var("baseUrl", base),
            var("customer", "anon"),
            var("tier", "basic"),
            token,
        ]
    };
    let mut staging_vars = common(var("token", "t-plain"));
    staging_vars.push(var_prompt("who", ""));
    let staging = environment("Staging", staging_vars);
    let secure = environment("Secure", common(secret_var("token")));

    let ids = ShopIds {
        staging: staging.id,
        secure: secure.id,
        shop: shop.id,
        customers: customers.id,
        get_customer: get_customer.id,
        create_order: create_order.id,
        admin: admin.id,
        stats: stats.id,
        binary: binary.id,
        broken: broken.id,
        missing: missing.id,
        down: down.id,
        throws: throws.id,
        late: late.id,
        ping: ping.id,
        needs_prompt: needs_prompt.id,
        never: never.id,
        slow_collection: slow_collection.id,
        slow: slow.id,
        after: after.id,
        empty: empty.id,
    };
    let mut ws = workspace(vec![shop, broken, slow_collection, empty]);
    ws.name = "shop-api".into();
    ws.environments = vec![staging, secure];
    (ws, ids)
}

/// The open, trusted `shop-api` with `Staging` selected and `Secure`'s `token` = `s3cret`.
pub struct Shop {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub arrivals: Arrivals,
    pub engine: Engine,
    pub ids: ShopIds,
}

pub async fn shop() -> Shop {
    shop_with(|_, _| {}).await
}

/// `shop-api` with `edit` applied to the model before it is written.
pub async fn shop_with(edit: impl FnOnce(&mut Workspace, &ShopIds)) -> Shop {
    let (server, arrivals) = shop_server();
    let (mut ws, ids) = shop_model(&server.base);
    edit(&mut ws, &ids);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Default::default())).unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.staging)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.secure },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Shop {
        dir,
        data,
        store,
        server,
        arrivals,
        engine,
        ids,
    }
}

impl Shop {
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Opens a copy of the workspace in another folder (not trusted) on the same engine.
    pub async fn open_copy(&self) -> TempDir {
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("shop-api");
        copy_tree(self.root(), &copy);
        self.engine.open_workspace(&copy).await.unwrap();
        self.engine
            .select_environment(Some(self.ids.staging))
            .await
            .unwrap();
        other
    }

    pub async fn run(
        &self,
        target: RunTarget,
        options: RunOptions,
    ) -> Result<RunReport, EngineError> {
        self.run_events(target, options).await.0
    }

    /// Runs and expects a report.
    pub async fn report(&self, target: RunTarget, options: RunOptions) -> RunReport {
        self.run(target, options)
            .await
            .expect("run_collection failed")
    }

    /// Runs with a live receiver and returns every event sent.
    pub async fn run_events(
        &self,
        target: RunTarget,
        options: RunOptions,
    ) -> (Result<RunReport, EngineError>, Vec<RunEvent>) {
        let (tx, mut rx) = mpsc::channel(1024);
        let report = self
            .engine
            .run_collection(target, options, tx, CancellationToken::new())
            .await;
        let mut events = vec![];
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        (report, events)
    }

    pub fn arrivals(&self) -> Vec<(Instant, String)> {
        self.arrivals.lock().unwrap().clone()
    }

    /// Whether the server received a request whose target contains `needle`.
    pub fn received(&self, needle: &str) -> bool {
        self.arrivals().iter().any(|(_, t)| t.contains(needle))
    }

    /// Waits until the server received a request on `path`.
    pub async fn arrived(&self, path: &str) {
        while hits_on(&self.server, path).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

pub fn item(id: Id) -> RunTarget {
    RunTarget::Item(id)
}

/// Every item of the report, iteration by iteration.
pub fn all_items(report: &RunReport) -> Vec<&RunItem> {
    report.iterations.iter().flat_map(|i| &i.items).collect()
}

pub fn item_names(report: &RunReport) -> Vec<String> {
    all_items(report).iter().map(|i| i.name.clone()).collect()
}

/// The first item named `name`.
pub fn named<'a>(report: &'a RunReport, name: &str) -> &'a RunItem {
    all_items(report)
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no item {name}"))
}

pub fn error_code(item: &RunItem) -> String {
    item.error
        .as_ref()
        .map(|e| e.code.clone())
        .unwrap_or_default()
}

/// Bodies the server received on `/echo`, as JSON, in arrival order.
pub fn echo_bodies(server: &Server) -> Vec<serde_json::Value> {
    hits_on(server, "/echo")
        .iter()
        .map(|h| serde_json::from_slice(&h.body).unwrap_or(serde_json::Value::Null))
        .collect()
}

// ---------------------------------------------------------------- data files

/// Writes `bytes` as `dir/name` and returns the path.
pub fn data_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

/// `customers.csv` loaded through `load_run_data`.
pub fn customers_csv() -> RunData {
    let dir = tempfile::tempdir().unwrap();
    sendrook_engine::load_run_data(&data_file(dir.path(), "customers.csv", CUSTOMERS_CSV)).unwrap()
}

pub fn row(pairs: &[(&str, &str)]) -> Variables {
    vars(pairs)
}

pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
