//! The `ops-api` fixture of the monitor and run-history tests, written in a temp folder and
//! trusted, on the load suite's server (`/ok`, `/status/<n>`): collection `Team API` →
//! `Health` (`/ok`, asserts status 200), folder `Orders` → `List orders` (`/ok`);
//! collection `Auth` → `Me` (`/status/500`, asserts status 200), `Secret ping`
//! (`/ok?t={{token}}`); collection `Prompts` → `Prompted` (`/ok?o={{order_id}}`).
//! Environments `Staging` (`order_id` is a prompt), `Production`, and `Vault` whose secret
//! `token` is [`VAULT_SECRET`] in the injected memory store. Monitors `nightly` (`Team API`
//! on `Staging`) and `health` (`Me` on `Production`). The engine has a data dir.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::data_scope::{
    Server, at, collection, environment, folder, pre, request, save_workspace, scripted,
    secret_var, store, team_options, var, var_prompt, workspace,
};
use super::load_fx::{load_server, status_eq_200};
use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Id, Item, Monitor, RunQuery, RunTarget, Schedule, SecretScope, TrustDecision, Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::MemoryStore;
use tempfile::TempDir;

/// Value of the `Vault` secret `token`.
pub const VAULT_SECRET: &str = "prod-secret-7f3a";
/// One minute in milliseconds.
pub const MINUTE_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug)]
pub struct OpsIds {
    pub staging: Id,
    pub production: Id,
    pub vault: Id,
    pub team_api: Id,
    pub health: Id,
    pub orders: Id,
    pub auth: Id,
    pub me: Id,
    pub secret_ping: Id,
    pub prompts: Id,
}

pub struct Ops {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub engine: Engine,
    pub ws: Workspace,
    pub ids: OpsIds,
    pub nightly: Monitor,
    pub health: Monitor,
}

/// The `ops-api` model for a server at `base`.
pub fn ops_model(base: &str) -> (Workspace, OpsIds) {
    let mut health = request("Health", "GET", &at("/ok"));
    health.assertions = vec![status_eq_200()];
    let orders = folder(
        "Orders",
        vec![Item::Request(request("List orders", "GET", &at("/ok")))],
    );
    let mut me = request("Me", "GET", &at("/status/500"));
    me.assertions = vec![status_eq_200()];
    let ping = request("Secret ping", "GET", &at("/ok?t={{token}}"));
    let prompted = request("Prompted", "GET", &at("/ok?o={{order_id}}"));
    let team_api = collection(
        "Team API",
        vec![Item::Request(health.clone()), Item::Folder(orders.clone())],
    );
    let auth = collection(
        "Auth",
        vec![Item::Request(me.clone()), Item::Request(ping.clone())],
    );
    let prompts = collection("Prompts", vec![Item::Request(prompted)]);
    let staging = environment(
        "Staging",
        vec![var("baseUrl", base), var_prompt("order_id", "")],
    );
    let production = environment("Production", vec![var("baseUrl", base)]);
    let vault = environment("Vault", vec![var("baseUrl", base), secret_var("token")]);
    let ids = OpsIds {
        staging: staging.id,
        production: production.id,
        vault: vault.id,
        team_api: team_api.id,
        health: health.id,
        orders: orders.id,
        auth: auth.id,
        me: me.id,
        secret_ping: ping.id,
        prompts: prompts.id,
    };
    let mut ws = workspace(vec![team_api, auth, prompts]);
    ws.name = "ops-api".into();
    ws.environments = vec![staging, production, vault];
    (ws, ids)
}

/// The open, trusted `ops-api` under `tmp/ops-api`.
pub async fn ops() -> Ops {
    let server = load_server();
    let (ws, ids) = ops_model(&server.base);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ops-api");
    std::fs::create_dir_all(&root).unwrap();
    save_workspace(&root, &ws);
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
    engine
        .secret_set(
            SecretScope::Environment { id: ids.vault },
            "token".into(),
            VAULT_SECRET.into(),
        )
        .await
        .unwrap();
    let mut o = Ops {
        tmp,
        root,
        data,
        store,
        server,
        engine,
        ws,
        ids,
        nightly: monitor_stub(),
        health: monitor_stub(),
    };
    o.nightly = Monitor {
        schedule: Schedule::Cron {
            expr: "0 2 * * *".into(),
        },
        enabled: false,
        ..o.monitor(
            "Nightly smoke",
            RunTarget::Item(ids.team_api),
            "team-api",
            "Staging",
        )
    };
    o.health = o.monitor(
        "Health check",
        RunTarget::Item(ids.me),
        "auth/me.req.yaml",
        "Production",
    );
    o
}

fn monitor_stub() -> Monitor {
    Monitor {
        id: Id::new(),
        workspace_id: Id::new(),
        root: String::new(),
        name: String::new(),
        target: RunTarget::Workspace,
        target_path: String::new(),
        environment: None,
        schedule: Schedule::Interval { minutes: 15 },
        notify: true,
        enabled: true,
        mute_until_ms: None,
    }
}

impl Ops {
    /// An enabled monitor of this workspace running `target` on `environment` every 15 min.
    pub fn monitor(
        &self,
        name: &str,
        target: RunTarget,
        target_path: &str,
        environment: &str,
    ) -> Monitor {
        Monitor {
            workspace_id: self.ws.id,
            root: self.root.display().to_string(),
            name: name.into(),
            target,
            target_path: target_path.into(),
            environment: Some(environment.into()),
            ..monitor_stub()
        }
    }

    /// Opens, on the same engine, a copy of the workspace in another folder (not trusted)
    /// whose `Team API` also holds `Scripted` (`/ok` with a pre-request script).
    pub async fn open_untrusted_copy(&self) -> TempDir {
        let mut ws = self.ws.clone();
        let scripted = scripted(
            request("Scripted", "GET", &at("/ok")),
            pre("pm.variables.set('x', '1')"),
        );
        (ws.collections.iter_mut())
            .find(|c| c.id == self.ids.team_api)
            .unwrap()
            .items
            .push(Item::Request(scripted));
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("ops-api");
        std::fs::create_dir_all(&copy).unwrap();
        save_workspace(&copy, &ws);
        self.engine.open_workspace(&copy).await.unwrap();
        other
    }

    /// A second engine on the same workspace and settings, without a data dir.
    pub async fn engine_without_data(&self) -> Engine {
        let engine = Engine::with_shared(
            EngineShared::new(SharedOptions {
                data_dir: None,
                ..team_options(&self.store, self.data.path(), Limits::default())
            })
            .unwrap(),
        );
        engine.open_workspace(&self.root).await.unwrap();
        engine
    }
}

/// A query of every kind, default limit, of `monitor_id` (or every monitor).
pub fn query(monitor_id: Option<Id>) -> RunQuery {
    RunQuery {
        monitor_id,
        kind: None,
        limit: 0,
    }
}

/// The wall clock in Unix milliseconds.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
