//! Shared fixture of the automation suite ("Fixture chung"): the load suite's recording
//! server (`/ok`, `/status/<n>`, `/slow`), the `ops-api` workspace (collections `Team API`
//! → `Health`, folder `Orders` → `List orders`; `Auth` → `Me`, `Secret ping`; `Prompts` →
//! `Prompted`; environments `Staging`, `Production`, `Remote`, `Vault`) written in a temp
//! folder and trusted, its untrusted copy holding `Scripted`, an engine with a data dir
//! (settings + run history) over an injected `MemoryStore`, and the saved monitors
//! `nightly` / `health` and load test `spike`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Id, Item, LoadSpec, Monitor, RunTarget, SavedLoadTest, Schedule, SecretScope, TrustDecision,
    Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::SecretStore;
use tempfile::TempDir;

pub use crate::m6a::support::*;

/// Value of the secret `token` of `Vault`.
pub const VAULT_SECRET: &str = "prod-secret-7f3a";

/// UTC+7, the time zone of every schedule example.
pub fn tz() -> chrono::FixedOffset {
    chrono::FixedOffset::east_opt(7 * 3600).unwrap()
}

/// 2026-12-13 at `hh:mm` in UTC+7 (Unix ms).
pub fn t(hh: u64, mm: u64) -> u64 {
    1_797_094_800_000 + (hh * 60 + mm) * 60_000
}

pub const MINUTE_MS: u64 = 60_000;
pub const DAY_MS: u64 = 24 * 60 * MINUTE_MS;

#[derive(Clone, Copy, Debug)]
pub struct OpsIds {
    pub staging: Id,
    pub production: Id,
    pub remote: Id,
    pub vault: Id,
    pub team: Id,
    pub health: Id,
    pub orders: Id,
    pub list_orders: Id,
    pub auth: Id,
    pub me: Id,
    pub secret_ping: Id,
    pub prompts: Id,
    pub prompted: Id,
}

/// The `ops-api` model for a server at `base`.
pub fn ops_model(base: &str) -> (Workspace, OpsIds) {
    let mut health = request("Health", "GET", &at("/ok"));
    health.assertions = vec![status_eq_200()];
    let list_orders = request("List orders", "GET", &at("/ok"));
    let orders = folder("Orders", vec![Item::Request(list_orders.clone())]);
    let team = collection(
        "Team API",
        vec![Item::Request(health.clone()), Item::Folder(orders.clone())],
    );

    let mut me = request("Me", "GET", &at("/status/500"));
    me.assertions = vec![status_eq_200()];
    let secret_ping = request("Secret ping", "GET", &at("/ok?t={{token}}"));
    let auth = collection(
        "Auth",
        vec![
            Item::Request(me.clone()),
            Item::Request(secret_ping.clone()),
        ],
    );
    let prompted = request("Prompted", "GET", &at("/ok?o={{order_id}}"));
    let prompts = collection("Prompts", vec![Item::Request(prompted.clone())]);

    let staging = environment(
        "Staging",
        vec![var("baseUrl", base), var_prompt("order_id", "")],
    );
    let production = environment("Production", vec![var("baseUrl", base)]);
    let remote = environment("Remote", vec![var("baseUrl", REMOTE_BASE)]);
    let vault = environment("Vault", vec![var("baseUrl", base), secret_var("token")]);
    let ids = OpsIds {
        staging: staging.id,
        production: production.id,
        remote: remote.id,
        vault: vault.id,
        team: team.id,
        health: health.id,
        orders: orders.id,
        list_orders: list_orders.id,
        auth: auth.id,
        me: me.id,
        secret_ping: secret_ping.id,
        prompts: prompts.id,
        prompted: prompted.id,
    };
    let mut ws = workspace(vec![team, auth, prompts]);
    ws.name = "ops-api".into();
    ws.environments = vec![staging, production, remote, vault];
    (ws, ids)
}

/// Shared options over `data` (settings + run history) and the injected store.
pub fn ops_options(store: &Arc<sendrook_storage::MemoryStore>, data: &Path) -> SharedOptions {
    team_options(store, data, Limits::default())
}

/// The open, trusted `ops-api` (`Staging` selected, `Vault.token` set) under `tmp/ops-api`.
pub struct Ops {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<sendrook_storage::MemoryStore>,
    pub shared: Arc<EngineShared>,
    pub server: Server,
    pub engine: Engine,
    pub ws_id: Id,
    pub ids: OpsIds,
    /// The saved `ops-api` model.
    pub ws: Workspace,
}

pub async fn ops_fx() -> Ops {
    let server = load_server();
    let (ws, ids) = ops_model(&server.base);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ops-api");
    fs::create_dir_all(&root).unwrap();
    // The engine keys workspaces by their canonical root.
    let root = dunce::canonicalize(root).unwrap();
    save_workspace(&root, &ws);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let shared = EngineShared::new(ops_options(&store, data.path())).unwrap();
    let engine = Engine::with_shared(shared.clone());
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.staging)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.vault },
            "token".into(),
            VAULT_SECRET.into(),
        )
        .await
        .unwrap();
    Ops {
        tmp,
        root,
        data,
        store,
        shared,
        server,
        engine,
        ws_id: ws.id,
        ids,
        ws,
    }
}

impl Ops {
    pub fn root_str(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data.path().join("settings.json")
    }

    /// Bytes of `settings.json` (empty when not written yet).
    pub fn settings_bytes(&self) -> Vec<u8> {
        fs::read(self.settings_file()).unwrap_or_default()
    }

    /// Monitor `nightly` (saved disabled).
    pub fn nightly(&self) -> Monitor {
        Monitor {
            id: Id::new(),
            workspace_id: self.ws_id,
            root: self.root_str(),
            name: "Nightly smoke".into(),
            target: RunTarget::Item(self.ids.team),
            target_path: "team-api".into(),
            environment: Some("Staging".into()),
            schedule: Schedule::Cron {
                expr: "0 2 * * *".into(),
            },
            notify: true,
            enabled: false,
            mute_until_ms: None,
        }
    }

    /// Monitor `health` (the only enabled monitor).
    pub fn health(&self) -> Monitor {
        Monitor {
            id: Id::new(),
            workspace_id: self.ws_id,
            root: self.root_str(),
            name: "Health check".into(),
            target: RunTarget::Item(self.ids.me),
            target_path: "auth/me.req.yaml".into(),
            environment: Some("Production".into()),
            schedule: Schedule::Interval { minutes: 15 },
            notify: true,
            enabled: true,
            mute_until_ms: None,
        }
    }

    /// Saved load test `spike`.
    pub fn spike(&self) -> SavedLoadTest {
        SavedLoadTest {
            id: Id::new(),
            workspace_id: self.ws_id,
            root: self.root_str(),
            name: "Checkout spike".into(),
            target: RunTarget::Item(self.ids.orders),
            target_path: "team-api/orders".into(),
            spec: spec("50", "200", "2m", "30s", Some("Staging")),
        }
    }

    /// Another engine over the same shared state with `dir` open.
    pub async fn engine_on(&self, dir: &Path) -> Engine {
        let engine = Engine::with_shared(self.shared.clone());
        engine.open_workspace(dir).await.unwrap();
        engine
    }

    /// The untrusted copy of `ops-api` (same ids, `Team API` also holding `Scripted`) open on
    /// its own engine.
    pub async fn untrusted_copy(&self) -> (TempDir, PathBuf, Engine) {
        let mut ws = self.ws.clone();
        let team = ws
            .collections
            .iter_mut()
            .find(|c| c.id == self.ids.team)
            .unwrap();
        team.items.push(Item::Request(scripted(
            request("Scripted", "GET", &at("/ok")),
            pre(SCRIPTED_PRE),
        )));
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("ops-api");
        fs::create_dir_all(&copy).unwrap();
        save_workspace(&copy, &ws);
        let engine = self.engine_on(&copy).await;
        (other, copy, engine)
    }

    /// A second workspace `other-api` open on its own engine.
    pub async fn other_workspace(&self) -> (TempDir, Engine) {
        let (mut ws, _) = ops_model(&self.server.base);
        ws.name = "other-api".into();
        let other = tempfile::tempdir().unwrap();
        let dir = other.path().join("other-api");
        fs::create_dir_all(&dir).unwrap();
        save_workspace(&dir, &ws);
        let engine = self.engine_on(&dir).await;
        (other, engine)
    }
}

/// `ops-api` open and trusted on an engine without a data dir.
pub async fn engine_without_data(ops: &Ops) -> (TempDir, Engine) {
    let settings = tempfile::tempdir().unwrap();
    let shared = EngineShared::new(SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            ops.store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(settings.path().join("settings.json")),
        data_dir: None,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
    engine.open_workspace(&ops.root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    (settings, engine)
}

pub fn spec(vus: &str, rps: &str, duration: &str, ramp_up: &str, env: Option<&str>) -> LoadSpec {
    LoadSpec {
        vus: vus.into(),
        rps: rps.into(),
        duration: duration.into(),
        ramp_up: ramp_up.into(),
        environment: env.map(str::to_owned),
    }
}
