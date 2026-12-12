//! Fixtures of the run tests: the `shop-api` workspace (collections `Shop`, `Broken`,
//! `Slow`, `Empty`; environments `Staging`, selected, and `Secure` with the secret
//! `token`) on a local HTTP server, an engine with a data dir (history on), and a
//! `run` helper that collects the progress events. `Down` holds user info and an
//! `api_key` query in its URL ([`DOWN_CREDENTIALS`]), whose port is out of range: its
//! error (`http.invalid_url`) names the URL as written.

#![allow(dead_code)]

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// The M3/M5A builders and server, loaded once for the binary through `data_scope`.
use super::data_scope as m3;
use m3::{
    Reply, Server, both, collection, environment, folder, json_body, post, pre, query_pairs,
    request, save_workspace, scripted, serve, team_options, var, var_prompt, with_headers,
};
use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, MemoryStore, SecretError, SecretStore,
    SharedOptions, mpsc,
};
use sendrook_model::{
    Diagnostic, EnvironmentSelection, Id, Item, RunData, RunEvent, RunItem, RunOptions, RunReport,
    RunTarget, SecretScope, SendContext, TrustDecision, UntrustedScripts, Variable, Variables,
    Workspace,
};
use sendrook_script::Limits;
use tempfile::TempDir;

/// The secret value of `token` in environment `Secure`.
pub const SECRET: &str = "s3cret";

/// The password and `api_key` typed into the URL of `Down`.
pub const DOWN_CREDENTIALS: [&str; 2] = ["pw-down", "key-down"];

/// A secret store that is always locked.
pub struct LockedStore;

impl SecretStore for LockedStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Locked)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }
}

const CUSTOMERS_PRE: &str = r#"pm.collectionVariables.set("seen", String(Number(pm.collectionVariables.get("seen")) + 1));"#;
const GET_CUSTOMER_POST: &str = r#"pm.test("status 200", () => pm.response.to.have.status(200)); pm.environment.set("last", pm.response.json().id); console.log("token", pm.environment.get("token"));"#;
const CREATE_ORDER_PRE: &str = r#"pm.variables.set("it", String(pm.info.iteration)); pm.variables.set("count", String(pm.info.iterationCount)); pm.variables.set("keys", Object.keys(pm.iterationData.toObject()).join("+"));"#;
const CREATE_ORDER_POST: &str = r#"pm.test("echo customer", () => pm.expect(pm.response.json().json.customer).to.eql(pm.iterationData.has("customer") ? pm.iterationData.get("customer") : pm.environment.get("customer")));"#;
const MISSING_POST: &str = r#"pm.test("found", () => pm.response.to.have.status(200));"#;
const THROWS_PRE: &str = r#"throw new Error("boom");"#;
const LATE_POST: &str = "pm.test(\"first\", () => {});\nthrow new Error(\"late\");";
const PING_POST: &str =
    r#"pm.test("ping < ok & \"fast\"", () => pm.response.to.have.status(200));"#;

/// `GET /customers/<id>` `{"id": "<id>"}` (header `x-seen-token` echoes the request's
/// `x-token`), `POST /echo` `{"json", "args", "headers"}`,
/// `GET /plain` `ok`, `GET /status/404` 404, `GET /bin` the bytes `00 ff`,
/// `GET /slow` `ok` after 1.5 s. Every arrival is stamped into `arrivals`.
fn shop_server(arrivals: Arc<Arrivals>) -> Server {
    serve(move |hit| {
        arrivals.arrived(hit);
        shop_reply(hit)
    })
}

/// When each request reached the server, and a signal for the arrival of `/slow`.
#[derive(Default)]
pub struct Arrivals {
    times: Mutex<Vec<(String, Instant)>>,
    slow: tokio::sync::Notify,
}

impl Arrivals {
    fn arrived(&self, hit: &m3::Hit) {
        self.times
            .lock()
            .unwrap()
            .push((hit.target.clone(), Instant::now()));
        if hit.path() == "/slow" {
            self.slow.notify_one();
        }
    }

    /// `(path with query, arrival)` of every request so far, in arrival order.
    pub fn all(&self) -> Vec<(String, Instant)> {
        self.times.lock().unwrap().clone()
    }

    /// Resolves once the server has received `/slow` (also when it already has).
    pub async fn slow(&self) {
        self.slow.notified().await;
    }
}

fn shop_reply(hit: &m3::Hit) -> Reply {
    match (hit.method.as_str(), hit.path()) {
        ("GET", path) if path.starts_with("/customers/") => {
            let id = &path["/customers/".len()..];
            Reply::json(200, &serde_json::json!({ "id": id }).to_string())
                .header("X-Seen-Token", &hit.header("x-token").unwrap_or_default())
        }
        ("POST", "/echo") => {
            let json: serde_json::Value =
                serde_json::from_slice(&hit.body).unwrap_or(serde_json::Value::Null);
            let args: serde_json::Map<String, serde_json::Value> = query_pairs(&hit.target)
                .into_iter()
                .map(|(k, v)| (k, v.into()))
                .collect();
            let headers: serde_json::Map<String, serde_json::Value> = hit
                .headers
                .iter()
                .map(|(k, v)| (k.to_lowercase(), v.clone().into()))
                .collect();
            let body = serde_json::json!({ "json": json, "args": args, "headers": headers });
            Reply::json(200, &body.to_string())
        }
        ("GET", "/plain") => Reply::ok(),
        ("GET", "/bin") => {
            Reply::new(200, vec![0x00, 0xff]).header("Content-Type", "application/octet-stream")
        }
        ("GET", "/slow") => Reply::ok().delayed(Duration::from_millis(1500)),
        _ => Reply::new(404, ""),
    }
}

fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

/// The `shop-api` model for a server at `base`.
fn shop_model(base: &str) -> Workspace {
    let at = |path: &str| format!("{base_url}{path}", base_url = "{{baseUrl}}");
    let get_customer = scripted(
        with_headers(
            request("Get customer", "GET", &at("/customers/{{customer}}")),
            &[("X-Token", "{{token}}")],
        ),
        post(GET_CUSTOMER_POST),
    );
    let create_order = scripted(
        json_body(
            with_headers(
                request("Create order", "POST", &at("/echo")),
                &[
                    ("X-It", "{{it}}"),
                    ("X-Count", "{{count}}"),
                    ("X-Keys", "{{keys}}"),
                ],
            ),
            r#"{"customer":"{{customer}}","tier":"{{tier}}","seen":"{{seen}}","last":"{{last}}"}"#,
        ),
        both(CREATE_ORDER_PRE, CREATE_ORDER_POST),
    );
    let mut customers = folder("Customers", vec![Item::Request(get_customer)]);
    customers.scripts = pre(CUSTOMERS_PRE);
    let admin = folder(
        "Admin",
        vec![
            Item::Request(request("Stats", "GET", &at("/plain?it={{it}}"))),
            Item::Request(request("Binary", "GET", &at("/bin"))),
        ],
    );
    let mut shop = collection(
        "Shop",
        vec![
            Item::Folder(customers),
            Item::Request(create_order),
            Item::Folder(admin),
        ],
    );
    shop.variables = vec![var("seen", "0")];

    let broken = collection(
        "Broken",
        vec![
            Item::Request(scripted(
                request("Missing", "GET", &at("/status/404")),
                post(MISSING_POST),
            )),
            Item::Request(request(
                "Down",
                "GET",
                &format!(
                    "http://user:{}@127.0.0.1:99999/?api_key={}",
                    DOWN_CREDENTIALS[0], DOWN_CREDENTIALS[1]
                ),
            )),
            Item::Request(scripted(
                request("Throws", "GET", &at("/plain")),
                pre(THROWS_PRE),
            )),
            Item::Request(scripted(
                request("Late", "GET", &at("/plain")),
                post(LATE_POST),
            )),
            Item::Request(scripted(
                request("Ping", "GET", &at("/plain")),
                post(PING_POST),
            )),
            Item::Request(request("Needs prompt", "GET", &at("/plain?who={{who}}"))),
            Item::Request(request("Never", "GET", &at("/plain?never=1"))),
        ],
    );
    let slow = collection(
        "Slow",
        vec![
            Item::Request(request("Slow", "GET", &at("/slow"))),
            Item::Request(request("After", "GET", &at("/plain?after=1"))),
        ],
    );
    let empty = collection("Empty", vec![]);

    let common = |token: Variable| {
        vec![
            var("baseUrl", base),
            var("customer", "anon"),
            var("tier", "basic"),
            token,
        ]
    };
    let mut staging = environment("Staging", common(var("token", "t-plain")));
    staging.variables.push(var_prompt("who", ""));
    let secure = environment("Secure", common(secret_var("token")));

    let mut ws = m3::workspace(vec![shop, broken, slow, empty]);
    ws.name = "shop-api".into();
    ws.environments = vec![staging, secure];
    ws
}

/// The open `shop-api`: its folder, data dir (settings + history), secret store, server
/// and engine (`Staging` selected; `Secure`'s `token` = `s3cret`).
pub struct Shop {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub arrivals: Arc<Arrivals>,
    pub engine: Engine,
    pub ws: Workspace,
}

/// `shop-api`, trusted.
pub async fn shop() -> Shop {
    let s = shop_untrusted().await;
    s.engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    s
}

/// `shop-api`, not trusted.
pub async fn shop_untrusted() -> Shop {
    let arrivals = Arc::new(Arrivals::default());
    let server = shop_server(arrivals.clone());
    let ws = shop_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    let store = m3::store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
    let s = Shop {
        dir,
        data,
        store,
        server,
        arrivals,
        engine,
        ws,
    };
    s.engine
        .select_environment(Some(s.env("Staging")))
        .await
        .unwrap();
    s.engine
        .secret_set(
            SecretScope::Environment {
                id: s.env("Secure"),
            },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    s
}

impl Shop {
    /// A second engine on the same folder and data dir (so trusted alike, `Staging`
    /// selected) whose secret store is locked.
    pub async fn locked_engine(&self) -> Engine {
        let engine = Engine::with_shared(
            EngineShared::new(SharedOptions {
                secret_store: Some(Arc::new(LockedStore) as Arc<dyn SecretStore>),
                ..team_options(&self.store, self.data.path(), Limits::default())
            })
            .unwrap(),
        );
        engine.open_workspace(self.dir.path()).await.unwrap();
        engine
            .select_environment(Some(self.env("Staging")))
            .await
            .unwrap();
        engine
    }

    /// Id of the environment `name`.
    pub fn env(&self, name: &str) -> Id {
        self.ws
            .environments
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("no environment {name}"))
            .id
    }

    /// Id of the collection `name`.
    pub fn collection(&self, name: &str) -> Id {
        self.ws
            .collections
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no collection {name}"))
            .id
    }

    /// Id of the folder `name`, at any depth.
    pub fn folder(&self, name: &str) -> Id {
        self.find(|i| matches!(i, Item::Folder(f) if f.name == name))
            .unwrap_or_else(|| panic!("no folder {name}"))
    }

    /// Id of the request `name`, at any depth.
    pub fn req(&self, name: &str) -> Id {
        self.find(|i| matches!(i, Item::Request(r) if r.name == name))
            .unwrap_or_else(|| panic!("no request {name}"))
    }

    /// Ids of the requests `names`, in that order.
    pub fn reqs(&self, names: &[&str]) -> Vec<Id> {
        names.iter().map(|n| self.req(n)).collect()
    }

    fn find(&self, pred: impl Fn(&Item) -> bool + Copy) -> Option<Id> {
        fn walk(items: &[Item], pred: impl Fn(&Item) -> bool + Copy) -> Option<Id> {
            items.iter().find_map(|i| {
                if pred(i) {
                    return Some(match i {
                        Item::Folder(f) => f.id,
                        Item::Request(r) => r.id,
                    });
                }
                match i {
                    Item::Folder(f) => walk(&f.items, pred),
                    Item::Request(_) => None,
                }
            })
        }
        self.ws
            .collections
            .iter()
            .find_map(|c| walk(&c.items, pred))
    }

    /// Runs `target` with `cancel` while `driver` reads the progress events as they come;
    /// returns the result, the instant the run returned, and what `driver` returned.
    pub async fn run_driven<T, F: Future<Output = T>>(
        &self,
        target: RunTarget,
        options: RunOptions,
        cancel: CancellationToken,
        driver: impl FnOnce(mpsc::Receiver<RunEvent>) -> F,
    ) -> (Result<RunReport, EngineError>, Instant, T) {
        let (tx, rx) = mpsc::channel(1024);
        let run = async {
            let result = self
                .engine
                .run_collection(target, options, tx, cancel)
                .await;
            (result, Instant::now())
        };
        let ((result, returned), out) = tokio::join!(run, driver(rx));
        (result, returned, out)
    }

    /// Runs `target` and returns the result with every progress event, in order.
    pub async fn run_events(
        &self,
        target: RunTarget,
        options: RunOptions,
    ) -> (Result<RunReport, EngineError>, Vec<RunEvent>) {
        let (tx, mut rx) = mpsc::channel(1024);
        let result = self
            .engine
            .run_collection(target, options, tx, CancellationToken::new())
            .await;
        let mut events = Vec::new();
        while let Ok(e) = rx.try_recv() {
            events.push(e);
        }
        (result, events)
    }

    pub async fn run(
        &self,
        target: RunTarget,
        options: RunOptions,
    ) -> Result<RunReport, EngineError> {
        self.run_events(target, options).await.0
    }

    /// Runs `target` with `options` and expects a report.
    pub async fn report(&self, target: RunTarget, options: RunOptions) -> RunReport {
        self.run(target, options).await.expect("run failed")
    }

    /// Runs the item `id` with default options and expects a report.
    pub async fn report_of(&self, id: Id) -> RunReport {
        self.report(RunTarget::Item(id), RunOptions::default())
            .await
    }
}

/// Run options whose sends use `mode` for scripts of an untrusted workspace.
pub fn mode(mode: UntrustedScripts) -> RunOptions {
    RunOptions {
        context: SendContext {
            untrusted_scripts: mode,
            ..SendContext::default()
        },
        ..RunOptions::default()
    }
}

/// Run options using environment `id`.
pub fn with_env(id: Id) -> RunOptions {
    RunOptions {
        context: SendContext {
            environment: EnvironmentSelection::Id(id),
            ..SendContext::default()
        },
        ..RunOptions::default()
    }
}

pub fn row(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// `customers.csv`: `acme` (`gold, plus`), then `globex` (`silver`).
pub fn customers() -> RunData {
    RunData {
        name: "customers.csv".into(),
        rows: vec![
            row(&[("customer", "acme"), ("tier", "gold, plus")]),
            row(&[("customer", "globex"), ("tier", "silver")]),
        ],
    }
}

/// Options running `customers.csv` with `iterations`.
pub fn with_customers(iterations: Option<u32>) -> RunOptions {
    RunOptions {
        iterations,
        data: Some(customers()),
        ..RunOptions::default()
    }
}

/// Every item of the report, iteration by iteration.
pub fn items(report: &RunReport) -> Vec<&RunItem> {
    report.iterations.iter().flat_map(|i| &i.items).collect()
}

/// The item `name` of iteration `iteration`.
pub fn item<'a>(report: &'a RunReport, iteration: usize, name: &str) -> &'a RunItem {
    report.iterations[iteration]
        .items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no item {name} in iteration {iteration}"))
}

pub fn names(report: &RunReport) -> Vec<&str> {
    items(report).iter().map(|i| i.name.as_str()).collect()
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<&str> {
    warnings.iter().map(|d| d.code.as_str()).collect()
}

/// Code and args of an error that happened before any send.
pub fn early_err(
    r: Result<RunReport, EngineError>,
) -> (String, std::collections::BTreeMap<String, String>) {
    let e = r.expect_err("expected the run to fail before sending");
    (e.code().to_string(), e.args())
}
