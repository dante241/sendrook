//! T10: secret store + engine secret commands (D5, AR-80).
//!
//! Every test injects its store through `SharedOptions.secret_store`
//! (`MemoryStore`, `UnavailableStore`, `FallbackStore` over an injected OS store);
//! the real OS keychain is never touched (AC-02.i is manual). Sending with secrets
//! and redaction are T11 (`secrets_send`).

#[path = "acceptance_m3/common.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::{
    collection, environment, err_code, err_of, files, find_file, folder, kv, text, var, workspace,
    yaml,
};
use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, BasicAuth, BearerAuth, Environment, Extra, Id, Item, RequestEdit, SecretScope, Variable,
    WorkspaceEvent,
};
use sendrook_platform::secrets::{AgeFileStore, FallbackStore};
use sendrook_storage::{MemoryStore, SecretError, SecretStore, UnavailableStore, secret_key};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, timeout};

const SECRET: &str = "s3cr3t";
/// A value sent through a save for a secret row; must never be stored or written.
const OTHER: &str = "0ther-v4lue";

fn secret_row(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

fn engine_on(store: Arc<dyn SecretStore>) -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

/// Workspace with a secret row at every scope: globals `gkey` (+ `base`),
/// collection "Users" `ckey` (+ `plain`), folder "Auth" `fkey`, envs "Dev"
/// (`token` secret + `host`) and "Prod" (`token` secret).
struct World {
    dir: TempDir,
    engine: Engine,
    ws: Id,
    col: Id,
    fol: Id,
    dev: Id,
    prod: Id,
}

async fn world_on(store: Arc<dyn SecretStore>) -> World {
    let dir = tempfile::tempdir().unwrap();
    world_at(dir, |_| store).await
}

/// The world saved in `dir`, with the engine store built from the root path.
async fn world_at(dir: TempDir, store: impl FnOnce(&Path) -> Arc<dyn SecretStore>) -> World {
    world_opts(dir, |root| SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store(root))),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .await
}

/// The world saved in `dir`, on an engine with the options built from the root path.
async fn world_opts(dir: TempDir, options: impl FnOnce(&Path) -> SharedOptions) -> World {
    let mut f = folder("Auth", vec![]);
    f.variables = vec![secret_row("fkey")];
    let fol = f.id;
    let mut c = collection("Users", vec![Item::Folder(f)]);
    c.variables = vec![secret_row("ckey"), var("plain", "p")];
    let col = c.id;
    let mut ws = workspace(vec![c]);
    ws.variables = vec![secret_row("gkey"), var("base", "b")];
    let dev = environment("Dev", vec![secret_row("token"), var("host", "h")]);
    let prod = environment("Prod", vec![secret_row("token")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    common::save_workspace(dir.path(), &ws);
    let engine = Engine::with_shared(EngineShared::new(options(dir.path())).unwrap());
    engine.open_workspace(dir.path()).await.unwrap();
    World {
        engine,
        ws: ws.id,
        col,
        fol,
        dev: dev_id,
        prod: prod_id,
        dir,
    }
}

impl World {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn key(&self, scope_id: &str, var_key: &str) -> String {
        format!("sendrook/{}/{scope_id}/{var_key}", self.ws)
    }

    async fn revision(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    async fn env(&self, id: Id) -> Environment {
        self.engine
            .environments()
            .await
            .unwrap()
            .environments
            .into_iter()
            .find(|e| e.id == id)
            .unwrap()
    }

    async fn set(&self, scope: SecretScope, key: &str, value: &str) {
        self.engine
            .secret_set(scope, key.into(), value.into())
            .await
            .unwrap();
    }
}

fn dev(w: &World) -> SecretScope {
    SecretScope::Environment { id: w.dev }
}

/// First event matching `pred` within `secs`.
async fn event_where(
    rx: &mut Receiver<WorkspaceEvent>,
    secs: u64,
    pred: impl Fn(&WorkspaceEvent) -> bool,
) -> WorkspaceEvent {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let e = timeout(left, rx.recv())
            .await
            .expect("no matching workspace event")
            .expect("event channel closed");
        if pred(&e) {
            return e;
        }
    }
}

/// Every file under `dir` (`.sendrook/` included) whose bytes contain `needle`.
fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, needle: &[u8], out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, needle, out);
            } else if fs::read(&path)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
            {
                out.push(path);
            }
        }
    }
    let mut out = vec![];
    walk(dir, needle.as_bytes(), &mut out);
    out
}

/// `value` of row `key` in the `variables` list of the YAML file at `path`.
fn yaml_value(path: &Path, key: &str) -> String {
    let doc = yaml(path);
    let row = doc["variables"]
        .as_array()
        .unwrap_or_else(|| panic!("{}: no variables", path.display()))
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("{}: no row {key}", path.display()));
    row["value"].as_str().unwrap_or("").to_owned()
}

fn with_value(mut v: Variable, value: &str) -> Variable {
    v.value = value.into();
    v
}

// ---------------------------------------------------------------- AC-02

/// AC-02.a: `secret_set` on Dev's secret row → store key
/// `sendrook/<ws>/<dev>/token`, no workspace file changes, one event at revision + 1.
#[tokio::test]
async fn ac02_a_secret_set_stores_under_env_key_files_untouched_revision_bumped() {
    let store = Arc::new(MemoryStore::default());
    let w = world_on(store.clone()).await;
    let before = files(w.root());
    let rev = w.revision().await;
    let mut rx = w.engine.subscribe();

    w.set(dev(&w), "token", SECRET).await;

    assert_eq!(
        store.get(&w.key(&w.dev.to_string(), "token")).unwrap(),
        Some(SECRET.to_owned())
    );
    assert_eq!(files(w.root()), before, "secret_set must not write YAML");
    assert!(files_containing(w.root(), SECRET).is_empty());
    let ev = event_where(&mut rx, 5, |e| e.vars_revision == rev + 1).await;
    assert_eq!(ev.vars_revision, rev + 1);
    assert_eq!(w.revision().await, rev + 1);
}

/// AC-02.b: keys per scope — globals → `globals`, collection/folder → their id.
#[tokio::test]
async fn ac02_b_store_key_follows_scope() {
    let store = Arc::new(MemoryStore::default());
    let w = world_on(store.clone()).await;

    w.set(SecretScope::Globals, "gkey", "g-val").await;
    w.set(SecretScope::Collection { id: w.col }, "ckey", "c-val")
        .await;
    w.set(SecretScope::Folder { id: w.fol }, "fkey", "f-val")
        .await;

    for (key, value) in [
        (w.key("globals", "gkey"), "g-val"),
        (w.key(&w.col.to_string(), "ckey"), "c-val"),
        (w.key(&w.fol.to_string(), "fkey"), "f-val"),
    ] {
        assert_eq!(store.get(&key).unwrap(), Some(value.to_owned()), "{key}");
    }
    assert_eq!(
        secret_key(&w.ws, &SecretScope::Globals, "gkey"),
        w.key("globals", "gkey")
    );
    assert_eq!(
        secret_key(&w.ws, &SecretScope::Folder { id: w.fol }, "fkey"),
        w.key(&w.fol.to_string(), "fkey")
    );
}

/// AC-02.c: no row / non-secret row → `secret.not_secret {key}`, store untouched.
#[tokio::test]
async fn ac02_c_secret_set_on_missing_or_plain_row_is_not_secret() {
    let store = Arc::new(MemoryStore::default());
    let w = world_on(store.clone()).await;
    let rev = w.revision().await;

    for key in ["host", "missing"] {
        let e = err_of(
            w.engine
                .secret_set(dev(&w), key.into(), SECRET.into())
                .await,
        );
        assert_eq!(e.code(), "secret.not_secret");
        assert_eq!(e.args().get("key").map(String::as_str), Some(key), "{e:?}");
        assert_eq!(store.get(&w.key(&w.dev.to_string(), key)).unwrap(), None);
    }
    // Globals' plain row too.
    assert_eq!(
        err_code(
            w.engine
                .secret_set(SecretScope::Globals, "base".into(), SECRET.into())
                .await
        ),
        "secret.not_secret"
    );
    assert_eq!(store.get(&w.key("globals", "base")).unwrap(), None);
    assert_eq!(w.revision().await, rev);
}

/// AC-02.d: saves carrying `value: ""` or another value for a secret row never
/// change the stored value; YAML keeps `value: ""`.
#[tokio::test]
async fn ac02_d_saves_never_change_the_stored_value() {
    let store = Arc::new(MemoryStore::default());
    let w = world_on(store.clone()).await;
    let e = &w.engine;
    w.set(dev(&w), "token", SECRET).await;
    w.set(SecretScope::Globals, "gkey", SECRET).await;
    w.set(SecretScope::Collection { id: w.col }, "ckey", SECRET)
        .await;
    let dev_key = w.key(&w.dev.to_string(), "token");

    for value in ["", OTHER] {
        let mut env = w.env(w.dev).await;
        env.variables = vec![with_value(secret_row("token"), value), var("host", "h")];
        e.save_environment(env, w.revision().await).await.unwrap();
        assert_eq!(store.get(&dev_key).unwrap(), Some(SECRET.to_owned()));
        assert_eq!(
            yaml_value(&w.root().join("environments/dev.env.yaml"), "token"),
            ""
        );
    }

    e.set_globals(
        vec![with_value(secret_row("gkey"), OTHER), var("base", "b")],
        w.revision().await,
    )
    .await
    .unwrap();
    assert_eq!(
        store.get(&w.key("globals", "gkey")).unwrap(),
        Some(SECRET.to_owned())
    );
    assert_eq!(yaml_value(&w.root().join("sendrook.yaml"), "gkey"), "");

    e.set_item_config(
        w.col,
        vec![with_value(secret_row("ckey"), OTHER), var("plain", "p")],
        vec![],
        Auth::Inherit,
        w.revision().await,
    )
    .await
    .unwrap();
    assert_eq!(
        store.get(&w.key(&w.col.to_string(), "ckey")).unwrap(),
        Some(SECRET.to_owned())
    );
    assert_eq!(
        yaml_value(&find_file(w.root(), "_collection.yaml"), "ckey"),
        ""
    );

    assert!(files_containing(w.root(), SECRET).is_empty());
    assert!(files_containing(w.root(), OTHER).is_empty());
}

/// AC-02.e: removing a secret row, clearing its flag (row kept, input value written)
/// or deleting the environment deletes the store entry; other entries stay.
#[tokio::test]
async fn ac02_e_removed_unflagged_or_deleted_rows_drop_their_entry() {
    let store = Arc::new(MemoryStore::default());
    let w = world_on(store.clone()).await;
    let e = &w.engine;
    w.set(dev(&w), "token", SECRET).await;
    w.set(SecretScope::Environment { id: w.prod }, "token", SECRET)
        .await;
    w.set(SecretScope::Globals, "gkey", SECRET).await;
    w.set(SecretScope::Collection { id: w.col }, "ckey", SECRET)
        .await;
    w.set(SecretScope::Folder { id: w.fol }, "fkey", SECRET)
        .await;

    // Unflag: the row stays with the value from the input.
    let mut env = w.env(w.dev).await;
    env.variables = vec![var("token", "plain-now"), var("host", "h")];
    e.save_environment(env, w.revision().await).await.unwrap();
    assert_eq!(
        store.get(&w.key(&w.dev.to_string(), "token")).unwrap(),
        None
    );
    assert_eq!(
        yaml_value(&w.root().join("environments/dev.env.yaml"), "token"),
        "plain-now"
    );

    // Row removed (globals, collection).
    e.set_globals(vec![var("base", "b")], w.revision().await)
        .await
        .unwrap();
    assert_eq!(store.get(&w.key("globals", "gkey")).unwrap(), None);
    e.set_item_config(
        w.col,
        vec![var("plain", "p")],
        vec![],
        Auth::Inherit,
        w.revision().await,
    )
    .await
    .unwrap();
    assert_eq!(store.get(&w.key(&w.col.to_string(), "ckey")).unwrap(), None);

    // Environment deleted.
    e.delete_environment(w.prod, w.revision().await)
        .await
        .unwrap();
    assert_eq!(
        store.get(&w.key(&w.prod.to_string(), "token")).unwrap(),
        None
    );

    // Untouched scope keeps its entry.
    assert_eq!(
        store.get(&w.key(&w.fol.to_string(), "fkey")).unwrap(),
        Some(SECRET.to_owned())
    );
}

/// AC-02.f: `secret_reveal` → the stored value; never set → `None`.
#[tokio::test]
async fn ac02_f_reveal_returns_stored_value_or_none() {
    let w = world_on(Arc::new(MemoryStore::default())).await;
    assert_eq!(
        w.engine
            .secret_reveal(dev(&w), "token".into())
            .await
            .unwrap(),
        None
    );
    w.set(dev(&w), "token", SECRET).await;
    assert_eq!(
        w.engine
            .secret_reveal(dev(&w), "token".into())
            .await
            .unwrap(),
        Some(SECRET.to_owned())
    );
    w.set(SecretScope::Folder { id: w.fol }, "fkey", "f-val")
        .await;
    assert_eq!(
        w.engine
            .secret_reveal(SecretScope::Folder { id: w.fol }, "fkey".into())
            .await
            .unwrap(),
        Some("f-val".to_owned())
    );
}

// ---------------------------------------------------------------- AC-03

/// AC-03.a: store unavailable → `secret_set` fails `secret.store_unavailable`;
/// the value is in no file under the root nor the app data dir.
#[tokio::test]
async fn ac03_a_secret_set_without_store_is_store_unavailable() {
    let data = tempfile::tempdir().unwrap();
    let data_dir = data.path().to_path_buf();
    let dir = tempfile::tempdir().unwrap();
    let w = world_opts(dir, |_| SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(Arc::new(UnavailableStore))),
        settings_path: Some(data_dir.join("settings.yaml")),
        data_dir: Some(data_dir.clone()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .await;
    let rev = w.revision().await;
    let e = err_of(
        w.engine
            .secret_set(dev(&w), "token".into(), SECRET.into())
            .await,
    );
    assert_eq!(e.code(), "secret.store_unavailable");
    assert!(!format!("{e} {e:?}").contains(SECRET));
    assert!(!format!("{:?}", e.args()).contains(SECRET));
    assert!(files_containing(w.root(), SECRET).is_empty());
    assert!(files_containing(&data_dir, SECRET).is_empty());
    assert_eq!(w.revision().await, rev);
}

/// AC-03.c: age file store: encrypted on disk, reopens with the passphrase,
/// wrong passphrase → `secret.bad_passphrase`.
#[test]
fn ac03_c_age_file_store_round_trips_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".sendrook/secrets.age");

    let s = AgeFileStore::open(&path, "pw").unwrap();
    s.set("k", SECRET).unwrap();
    s.set("gone", "x-value").unwrap();
    s.delete("gone").unwrap();
    assert!(path.exists());
    assert!(files_containing(dir.path(), SECRET).is_empty());
    drop(s);

    let s = AgeFileStore::open(&path, "pw").unwrap();
    assert_eq!(s.get("k").unwrap(), Some(SECRET.to_owned()));
    assert_eq!(s.get("gone").unwrap(), None);
    assert_eq!(s.get("never").unwrap(), None);

    let bad = AgeFileStore::open(&path, "bad").err().unwrap();
    assert_eq!(bad, SecretError::BadPassphrase);
    assert_eq!(bad.code(), "secret.bad_passphrase");
}

/// AC-03.d: `FallbackStore` with an unavailable OS store is locked until
/// `secret_unlock`; then values live in `.sendrook/secrets.age` (git-ignored, never
/// plaintext); a wrong passphrase → `secret.bad_passphrase`.
#[tokio::test]
async fn ac03_d_fallback_locked_until_unlock_then_age_file() {
    let dir = tempfile::tempdir().unwrap();
    let age = dir.path().join(".sendrook/secrets.age");
    let fallback = |root: &Path| -> Arc<dyn SecretStore> {
        Arc::new(FallbackStore::new(
            Arc::new(UnavailableStore),
            root.join(".sendrook/secrets.age"),
        ))
    };
    let w = world_at(dir, fallback).await;

    let locked = FallbackStore::new(Arc::new(UnavailableStore), age.clone());
    assert_eq!(locked.get("k"), Err(SecretError::Locked));

    assert_eq!(
        err_code(
            w.engine
                .secret_set(dev(&w), "token".into(), SECRET.into())
                .await
        ),
        "secret.locked"
    );
    assert_eq!(
        err_code(w.engine.secret_reveal(dev(&w), "token".into()).await),
        "secret.locked"
    );

    w.engine.secret_unlock("pw".into()).await.unwrap();
    w.set(dev(&w), "token", SECRET).await;
    assert_eq!(
        w.engine
            .secret_reveal(dev(&w), "token".into())
            .await
            .unwrap(),
        Some(SECRET.to_owned())
    );
    assert!(age.exists(), "values go to .sendrook/secrets.age");
    assert!(files_containing(w.root(), SECRET).is_empty());
    assert!(
        text(&w.root().join(".gitignore"))
            .lines()
            .any(|l| l.trim() == ".sendrook/"),
        ".sendrook/ must stay git-ignored"
    );

    // A new process: wrong passphrase refused, right one reads the file.
    let again = engine_on(fallback(w.root()));
    again.open_workspace(w.root()).await.unwrap();
    assert_eq!(
        err_code(again.secret_unlock("bad".into()).await),
        "secret.bad_passphrase"
    );
    again.secret_unlock("pw".into()).await.unwrap();
    assert_eq!(
        again.secret_reveal(dev(&w), "token".into()).await.unwrap(),
        Some(SECRET.to_owned())
    );
}

/// AC-03.d: an available OS store is used directly — no unlock, no age file.
#[tokio::test]
async fn ac03_d_fallback_uses_available_os_store() {
    let os = Arc::new(MemoryStore::default());
    let dir = tempfile::tempdir().unwrap();
    let os_dyn: Arc<dyn SecretStore> = os.clone();
    let w = world_at(dir, |root| {
        Arc::new(FallbackStore::new(
            os_dyn,
            root.join(".sendrook/secrets.age"),
        ))
    })
    .await;

    w.set(dev(&w), "token", SECRET).await;
    assert_eq!(
        os.get(&w.key(&w.dev.to_string(), "token")).unwrap(),
        Some(SECRET.to_owned())
    );
    assert!(!w.root().join(".sendrook/secrets.age").exists());
}

// ---------------------------------------------------------------- AC-04.c

/// AC-04.c: `environments()` and `item_config` give secret rows `value: ""`,
/// even right after a save carrying another value; no IPC JSON holds a value.
#[tokio::test]
async fn ac04_c_dtos_blank_secret_values() {
    let w = world_on(Arc::new(MemoryStore::default())).await;
    let e = &w.engine;
    w.set(dev(&w), "token", SECRET).await;
    w.set(SecretScope::Collection { id: w.col }, "ckey", SECRET)
        .await;

    let mut env = w.env(w.dev).await;
    env.variables = vec![with_value(secret_row("token"), OTHER), var("host", "h")];
    let saved = e.save_environment(env, w.revision().await).await.unwrap();
    let globals = e
        .set_globals(
            vec![with_value(secret_row("gkey"), OTHER), var("base", "b")],
            w.revision().await,
        )
        .await
        .unwrap();
    let set_cfg = e
        .set_item_config(
            w.col,
            vec![with_value(secret_row("ckey"), OTHER), var("plain", "p")],
            vec![],
            Auth::Inherit,
            w.revision().await,
        )
        .await
        .unwrap();
    let snap = e.environments().await.unwrap();
    let cfg = e.item_config(w.col).await.unwrap();

    let row = |list: &[Variable], key: &str| -> Variable {
        list.iter().find(|v| v.key == key).unwrap().clone()
    };
    for s in [&saved, &globals, &snap] {
        let dev_env = s.environments.iter().find(|x| x.id == w.dev).unwrap();
        let token = row(&dev_env.variables, "token");
        assert!(token.secret);
        assert_eq!(token.value, "");
        let gkey = row(&s.globals, "gkey");
        assert!(gkey.secret);
        assert_eq!(gkey.value, "");
        assert_eq!(row(&s.globals, "base").value, "b");
    }
    for c in [&set_cfg, &cfg] {
        let ckey = row(&c.variables, "ckey");
        assert!(ckey.secret);
        assert_eq!(ckey.value, "");
        assert_eq!(row(&c.variables, "plain").value, "p");
    }
    let json = serde_json::to_string(&(&saved, &globals, &snap, &set_cfg, &cfg)).unwrap();
    assert!(!json.contains(SECRET), "{json}");
    assert!(!json.contains(OTHER), "{json}");
}

// ---------------------------------------------------------------- AC-06.f

/// AC-06.f: `set_item_config` writes `auth:` into `_folder.yaml` /
/// `_collection.yaml`, `item_config` returns it; stale revision → `vars.stale_revision`.
#[tokio::test]
async fn ac06_f_set_item_config_writes_and_reads_auth() {
    let w = world_on(Arc::new(MemoryStore::default())).await;
    let e = &w.engine;
    let basic = Auth::Basic(BasicAuth {
        username: "u".into(),
        password: "{{pw}}".into(),
        extra: Extra::new(),
    });
    let bearer = Auth::Bearer(BearerAuth {
        token: "{{token}}".into(),
        prefix: None,
        extra: Extra::new(),
    });

    let cfg = e
        .set_item_config(
            w.fol,
            vec![secret_row("fkey")],
            vec![kv("X-F", "f")],
            basic.clone(),
            w.revision().await,
        )
        .await
        .unwrap();
    assert_eq!(cfg.auth, basic);
    let f = text(&find_file(w.root(), "_folder.yaml"));
    assert!(
        f.contains("auth:\n  type: basic\n  username: u\n  password: \"{{pw}}\"\n"),
        "{f}"
    );
    assert_eq!(e.item_config(w.fol).await.unwrap().auth, basic);

    let rev = w.revision().await;
    e.set_item_config(
        w.col,
        vec![secret_row("ckey"), var("plain", "p")],
        vec![],
        bearer.clone(),
        rev,
    )
    .await
    .unwrap();
    let c = text(&find_file(w.root(), "_collection.yaml"));
    assert!(c.contains("auth:\n  type: bearer\n"), "{c}");
    assert_eq!(e.item_config(w.col).await.unwrap().auth, bearer);

    let before = files(w.root());
    assert_eq!(
        err_code(
            e.set_item_config(w.col, vec![], vec![], Auth::None, rev)
                .await
        ),
        "vars.stale_revision"
    );
    assert_eq!(files(w.root()), before);
    assert_eq!(e.item_config(w.col).await.unwrap().auth, bearer);
}

/// AC-06.f (model): `Request::apply(RequestEdit::Auth(a))` sets `request.auth`.
#[test]
fn ac06_f_request_edit_auth_sets_request_auth() {
    let mut r = common::request("R", "GET", "http://localhost/");
    let a = Auth::Bearer(BearerAuth {
        token: "{{token}}".into(),
        prefix: Some("Token".into()),
        extra: Extra::new(),
    });
    r.apply(RequestEdit::Auth(a.clone()));
    assert_eq!(r.auth, a);
    r.apply(RequestEdit::Auth(Auth::None));
    assert_eq!(r.auth, Auth::None);
}

/// A secrets file written by age 0.12 (before the 0.13 bump) still opens.
///
/// `fixtures/secrets-age-0.12.age` was made once with a throwaway crate depending on
/// `age = "=0.12.1"`, encrypting the same way `AgeFileStore` writes (scrypt recipient,
/// default work factor):
///
/// ```ignore
/// let plain = br#"{"sendrook:fixture":"made-by-age-0.12"}"#;
/// let r = age::scrypt::Recipient::new(SecretString::from("fixture-pass".to_owned()));
/// std::fs::write(out, age::encrypt(&r, plain).unwrap()).unwrap();
/// ```
#[test]
fn age_0_12_secrets_file_still_decrypts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/secrets-age-0.12.age");
    let store = AgeFileStore::open(&path, "fixture-pass").unwrap();
    assert_eq!(
        store.get("sendrook:fixture").unwrap().as_deref(),
        Some("made-by-age-0.12")
    );
    assert!(matches!(
        AgeFileStore::open(&path, "wrong"),
        Err(SecretError::BadPassphrase)
    ));
}
