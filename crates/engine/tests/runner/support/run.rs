//! Fixtures of the run tests: the `shop-api` workspace (collections `Shop`, `Broken`,
//! `Slow`, `Empty`; environments `Staging`, selected, and `Secure` with the secret
//! `token`) and its recording server from the shared fixture ([`super::shop`]), an
//! engine with a data dir (history on), and a `run` helper that collects the progress
//! events. Here `Down` holds user info and an `api_key` query in its URL
//! ([`DOWN_CREDENTIALS`]), whose port is out of range: its error (`http.invalid_url`)
//! names the URL as written.

#![allow(dead_code)]

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

// The M3/M5A builders, loaded once for the binary through `data_scope`.
use super::data_scope as m3;
use super::shop::{shop_model, shop_server};
use m3::{Server, edit_req, save_workspace, store, team_options};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions, mpsc};
use sendrook_model::{
    Diagnostic, EnvironmentSelection, Id, Item, RunData, RunEvent, RunItem, RunOptions, RunReport,
    RunTarget, SecretScope, SendContext, TrustDecision, UntrustedScripts, Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::{MemoryStore, SecretError, SecretStore};
use tempfile::TempDir;

pub use super::shop::{Arrivals, all_items as items, row};
pub use m3::SECRET;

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

/// Reads of the server's arrival log.
pub trait ArrivalsExt {
    /// `(path with query, arrival)` of every request so far, in arrival order.
    fn all(&self) -> Vec<(String, Instant)>;

    /// Resolves once the server has received `/slow` (also when it already has).
    fn slow(&self) -> impl Future<Output = ()> + '_;
}

impl ArrivalsExt for Arrivals {
    fn all(&self) -> Vec<(String, Instant)> {
        let arrivals = self.lock().unwrap();
        arrivals.iter().map(|(at, t)| (t.clone(), *at)).collect()
    }

    async fn slow(&self) {
        while !self.lock().unwrap().iter().any(|(_, t)| t == "/slow") {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

/// The open `shop-api`: its folder, data dir (settings + history), secret store, server
/// and engine (`Staging` selected; `Secure`'s `token` = `s3cret`).
pub struct Shop {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub arrivals: Arrivals,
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
    let (server, arrivals) = shop_server();
    let (mut ws, ids) = shop_model(&server.base);
    edit_req(&mut ws, ids.down, |r| {
        r.url = format!(
            "http://user:{}@127.0.0.1:99999/?api_key={}",
            DOWN_CREDENTIALS[0], DOWN_CREDENTIALS[1]
        );
    });
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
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
        ws,
    }
}

impl Shop {
    /// A second engine on the same folder and data dir (so trusted alike, `Staging`
    /// selected) whose secret store is locked.
    pub async fn locked_engine(&self) -> Engine {
        let engine = Engine::with_shared(
            EngineShared::new(SharedOptions {
                secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                    Arc::new(LockedStore) as Arc<dyn SecretStore>,
                )),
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
