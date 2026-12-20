//! AC-01 (secret rows on disk, format v4), AC-02 (SecretStore keys, lazy load, cache),
//! AC-03 (store unavailable / age file / fallback unlock), AC-04 (masking everywhere
//! except the in-memory Sent tab), AC-06 (auth on disk + `set_item_config`).

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use sendrook_engine::SharedOptions;
use sendrook_model::{
    Auth, Body, EnvironmentSelection, Extra, Id, Item, Request, RequestEdit, ResponseRef,
    SecretScope, SendContext, SnippetLang, Workspace, WorkspaceEvent,
};
use sendrook_platform::secrets::{AgeFileStore, FallbackStore};
use sendrook_storage::{SecretError, SecretStore, UnavailableStore, secret_key};
use tokio::sync::broadcast::Receiver;

use crate::m3b::common::*;

const S: &str = "s3cr3t";

async fn event_where(
    rx: &mut Receiver<WorkspaceEvent>,
    pred: impl Fn(&WorkspaceEvent) -> bool,
) -> WorkspaceEvent {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let e = tokio::time::timeout(left, rx.recv())
            .await
            .expect("no matching workspace event")
            .expect("event channel closed");
        if pred(&e) {
            return e;
        }
    }
}

/// Dev env with secret `token` (+ optional extra rows), one collection with `reqs`.
struct World {
    fx: Fx,
    store: Arc<sendrook_storage::MemoryStore>,
    ws: Workspace,
    dev: Id,
    col: Id,
}

impl World {
    fn key(&self, scope_id: &str, k: &str) -> String {
        store_key(self.ws.id, scope_id, k)
    }

    fn dev_key(&self, k: &str) -> String {
        self.key(&self.dev.to_string(), k)
    }

    fn env(&self) -> Scope {
        SecretScope::Environment { id: self.dev }
    }
}

type Scope = SecretScope;

fn build(reqs: Vec<Request>, env_rows: Vec<sendrook_model::Variable>) -> Workspace {
    let env = environment("Dev", env_rows);
    ws_env(
        vec![collection(
            "C",
            reqs.into_iter().map(Item::Request).collect(),
        )],
        env,
    )
}

async fn world_with(ws: Workspace, store: Arc<sendrook_storage::MemoryStore>) -> World {
    let fx = open(&ws, opts(&store)).await;
    World {
        dev: ws.environments[0].id,
        col: ws.collections[0].id,
        fx,
        store,
        ws,
    }
}

/// Env Dev `token` secret; `value` preset in the store under the contract key.
async fn world(reqs: Vec<Request>, value: Option<&str>) -> World {
    let ws = build(reqs, vec![secret_var("token")]);
    let st = store();
    if let Some(v) = value {
        put(
            &st,
            &store_key(ws.id, &ws.environments[0].id.to_string(), "token"),
            v,
        );
    }
    world_with(ws, st).await
}

fn env_file(w: &World) -> std::path::PathBuf {
    w.fx.path("environments/dev.env.yaml")
}

// ---------------------------------------------------------------- AC-01

#[tokio::test]
async fn ac01_a_saved_env_has_secret_flag_empty_value_and_no_value_anywhere() {
    let w = world(vec![], Some(S)).await;
    let snap = w.fx.engine.environments().await.unwrap();
    let dev = snap.environments[0].clone();
    w.fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();
    let text = text(&env_file(&w));
    assert!(text.contains("secret: true"), "{text}");
    assert!(text.contains("value: \"\""), "{text}");
    assert!(
        grep_tree(w.fx.root(), S).is_empty(),
        "{:?}",
        grep_tree(w.fx.root(), S)
    );
}

#[test]
fn ac01_b_secret_false_is_skipped_and_serializes_like_m3() {
    let plain = sendrook_model::to_yaml(&var("a", "1")).unwrap();
    assert!(!plain.contains("secret"), "{plain}");
    let mut prompt_secret = var_prompt("b", "");
    prompt_secret.secret = true;
    let y = sendrook_model::to_yaml(&prompt_secret).unwrap();
    let (p, s) = (y.find("prompt:").unwrap(), y.find("secret: true").unwrap());
    assert!(p < s, "secret after prompt: {y}");
    let back: sendrook_model::Variable = sendrook_model::from_yaml("key: a\nvalue: '1'\n").unwrap();
    assert!(!back.secret, "default false");
}

fn manifest_version(dir: &std::path::Path) -> u64 {
    yaml(&dir.join("sendrook.yaml"))["format_version"]
        .as_u64()
        .unwrap()
}

#[test]
fn ac01_c_format_version_rises_to_4_only_with_secret_and_never_drops() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = workspace_v(3, vec![collection("C", vec![])]);
    ws.variables = vec![var("plain", "1")];
    save_workspace(dir.path(), &ws);
    assert_eq!(manifest_version(dir.path()), 3);

    for scope in ["globals", "collection", "folder", "env"] {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = workspace_v(
            3,
            vec![collection("C", vec![Item::Folder(folder("F", vec![]))])],
        );
        match scope {
            "globals" => ws.variables.push(secret_var("k")),
            "collection" => ws.collections[0].variables.push(secret_var("k")),
            "folder" => match &mut ws.collections[0].items[0] {
                Item::Folder(f) => f.variables.push(secret_var("k")),
                Item::Request(_) => unreachable!(),
            },
            _ => ws
                .environments
                .push(environment("Dev", vec![secret_var("k")])),
        }
        save_workspace(dir.path(), &ws);
        assert_eq!(manifest_version(dir.path()), 4, "{scope}");
    }

    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &workspace_v(4, vec![collection("C", vec![])]));
    assert_eq!(manifest_version(dir.path()), 4, "never lowered");
}

#[test]
fn ac01_d_format_5_opens_read_only_without_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &workspace(vec![collection("C", vec![])]));
    let manifest = dir.path().join("sendrook.yaml");
    let t = text(&manifest);
    let bumped = t.replace(
        &format!("format_version: {}", manifest_version(dir.path())),
        &format!(
            "format_version: {}",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        ),
    );
    fs::write(&manifest, &bumped).unwrap();
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    assert!(opened.read_only);
    assert_eq!(text(&manifest), bumped);
}

#[tokio::test]
async fn ac01_e_hand_edited_secret_value_warns_is_not_sent_and_is_cleared() {
    let srv = serve_ok();
    let r = with_headers(
        request("R", "GET", &format!("{}/x", srv.base)),
        &[("Authorization", "Bearer {{token}}")],
    );
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let file = dir.path().join("environments/dev.env.yaml");
    let t = text(&file);
    assert!(t.contains("value: \"\""), "{t}");
    fs::write(&file, t.replacen("value: \"\"", "value: abc", 1)).unwrap();

    let opened = sendrook_workspace::open(dir.path()).unwrap();
    let warn = opened
        .warnings
        .iter()
        .find(|d| d.code == "vars.secret_in_file")
        .expect("vars.secret_in_file");
    assert_eq!(warn.args.get("name").map(String::as_str), Some("token"));
    assert!(warn.args.contains_key("path"));

    let st = store();
    let engine = engine_opts(opts(&st));
    engine.open_workspace(dir.path()).await.unwrap();
    engine
        .select_environment(Some(ws.environments[0].id))
        .await
        .unwrap();
    let fx = Fx { dir, engine };
    let _ = fx.send(r.id).await.unwrap();
    assert_ne!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer abc")
    );
    assert!(!srv.last().raw.windows(3).any(|w| w == b"abc"));

    let snap = fx.engine.environments().await.unwrap();
    fx.engine
        .save_environment(snap.environments[0].clone(), snap.revision)
        .await
        .unwrap();
    let t = text(&file);
    assert!(t.contains("value: \"\"") && !t.contains("abc"), "{t}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    #[test]
    fn ac01_f_random_secret_workspaces_round_trip_without_values(
        rows in proptest::collection::vec(("[a-z]{1,6}", "[A-Z]{10}", any::<bool>()), 1..6),
    ) {
        let mut seen = std::collections::BTreeSet::new();
        let vars: Vec<sendrook_model::Variable> = rows
            .iter()
            .filter(|(k, _, _)| seen.insert(k.clone()))
            .map(|(k, v, s)| sendrook_model::Variable {
                secret: *s,
                ..var(k, &format!("QQ{v}"))
            })
            .collect();
        let mut ws = workspace(vec![collection("C", vec![])]);
        ws.variables = vars.clone();
        ws.environments.push(environment("Dev", vars.clone()));
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &ws);
        let first = files(dir.path());
        for v in vars.iter().filter(|v| v.secret) {
            for (path, bytes) in &first {
                prop_assert!(
                    !bytes.windows(v.value.len()).any(|w| w == v.value.as_bytes()),
                    "{} in {path}", v.value
                );
            }
        }
        let opened = sendrook_workspace::open(dir.path()).unwrap();
        let (loaded, mut index) = (opened.workspace, opened.file_index);
        let blank = |list: &[sendrook_model::Variable]| -> Vec<sendrook_model::Variable> {
            list.iter()
                .map(|v| sendrook_model::Variable {
                    value: if v.secret { String::new() } else { v.value.clone() },
                    ..v.clone()
                })
                .collect()
        };
        prop_assert_eq!(&loaded.variables, &blank(&vars));
        prop_assert_eq!(&loaded.environments[0].variables, &blank(&vars));
        sendrook_workspace::save(&loaded, dir.path(), &mut index).unwrap();
        prop_assert_eq!(files(dir.path()), first);
    }
}

// ---------------------------------------------------------------- AC-02

#[tokio::test]
async fn ac02_a_secret_set_writes_store_only_and_bumps_vars_revision() {
    let w = world(vec![], None).await;
    let before = files(w.fx.root());
    let rev = w.fx.revision().await;
    let mut rx = w.fx.engine.subscribe();
    w.fx.engine
        .secret_set(w.env(), "token".into(), S.into())
        .await
        .unwrap();
    assert_eq!(got(&w.store, &w.dev_key("token")).as_deref(), Some(S));
    assert_eq!(secret_key(&w.ws.id, &w.env(), "token"), w.dev_key("token"));
    assert_eq!(files(w.fx.root()), before, "YAML unchanged");
    let e = event_where(&mut rx, |e| e.vars_revision == rev + 1).await;
    assert_eq!(e.vars_revision, rev + 1);
}

#[tokio::test]
async fn ac02_b_store_key_per_scope() {
    let mut ws = workspace(vec![collection(
        "C",
        vec![Item::Folder(folder("F", vec![]))],
    )]);
    ws.variables.push(secret_var("g"));
    ws.collections[0].variables.push(secret_var("c"));
    let fid = match &mut ws.collections[0].items[0] {
        Item::Folder(f) => {
            f.variables.push(secret_var("f"));
            f.id
        }
        Item::Request(_) => unreachable!(),
    };
    let cid = ws.collections[0].id;
    let st = store();
    let fx = open(&ws, opts(&st)).await;
    for (scope, key, scope_id) in [
        (SecretScope::Globals, "g", "globals".to_string()),
        (SecretScope::Collection { id: cid }, "c", cid.to_string()),
        (SecretScope::Folder { id: fid }, "f", fid.to_string()),
    ] {
        fx.engine
            .secret_set(scope.clone(), key.into(), format!("v-{key}"))
            .await
            .unwrap();
        let k = store_key(ws.id, &scope_id, key);
        assert_eq!(secret_key(&ws.id, &scope, key), k);
        assert_eq!(got(&st, &k), Some(format!("v-{key}")));
    }
    assert_eq!(
        secret_key(&ws.id, &SecretScope::ClientCert { host: "h".into() }, "x"),
        "sendrook/app/client_cert/h"
    );
    assert_eq!(
        secret_key(&ws.id, &SecretScope::Proxy { host: "h".into() }, "x"),
        "sendrook/app/proxy/h"
    );
}

#[tokio::test]
async fn ac02_c_secret_set_on_missing_or_plain_row_is_not_secret() {
    let ws = build(vec![], vec![var("plain", "p")]);
    let st = store();
    let w = world_with(ws, st).await;
    for key in ["nope", "plain"] {
        let err = err_of(w.fx.engine.secret_set(w.env(), key.into(), S.into()).await);
        assert_eq!(err.code(), "secret.not_secret", "{key}");
        assert_eq!(err.args().get("key").map(String::as_str), Some(key));
        assert_eq!(got(&w.store, &w.dev_key(key)), None);
    }
}

#[tokio::test]
async fn ac02_d_config_saves_never_change_stored_secret() {
    let mut ws = build(vec![], vec![secret_var("token")]);
    ws.variables.push(secret_var("gt"));
    ws.collections[0].variables.push(secret_var("ct"));
    let st = store();
    let w = world_with(ws, st).await;
    let col = w.col;
    for (scope, key) in [
        (w.env(), "token"),
        (SecretScope::Globals, "gt"),
        (SecretScope::Collection { id: col }, "ct"),
    ] {
        w.fx.engine
            .secret_set(scope, key.into(), S.into())
            .await
            .unwrap();
    }
    for value in ["", "other"] {
        let snap = w.fx.engine.environments().await.unwrap();
        let mut dev = snap.environments[0].clone();
        dev.variables = vec![sendrook_model::Variable {
            value: value.into(),
            ..secret_var("token")
        }];
        w.fx.engine
            .save_environment(dev, snap.revision)
            .await
            .unwrap();
        let rev = w.fx.revision().await;
        w.fx.engine
            .set_globals(
                vec![sendrook_model::Variable {
                    value: value.into(),
                    ..secret_var("gt")
                }],
                rev,
            )
            .await
            .unwrap();
        let rev = w.fx.revision().await;
        w.fx.engine
            .set_item_config(
                col,
                vec![sendrook_model::Variable {
                    value: value.into(),
                    ..secret_var("ct")
                }],
                vec![],
                Auth::Inherit,
                rev,
            )
            .await
            .unwrap();
        assert_eq!(
            got(&w.store, &w.dev_key("token")).as_deref(),
            Some(S),
            "{value}"
        );
        assert_eq!(got(&w.store, &w.key("globals", "gt")).as_deref(), Some(S));
        assert_eq!(
            got(&w.store, &w.key(&col.to_string(), "ct")).as_deref(),
            Some(S)
        );
        assert!(grep_tree(w.fx.root(), "other").is_empty());
        assert!(text(&env_file(&w)).contains("value: \"\""));
    }
}

#[tokio::test]
async fn ac02_e_removing_row_flag_or_env_deletes_store_entry() {
    let ws = build(
        vec![],
        vec![secret_var("token"), secret_var("t2"), secret_var("t3")],
    );
    let w = world_with(ws, store()).await;
    for k in ["token", "t2", "t3"] {
        w.fx.engine
            .secret_set(w.env(), k.into(), S.into())
            .await
            .unwrap();
    }
    // Row removed.
    let snap = w.fx.engine.environments().await.unwrap();
    let mut dev = snap.environments[0].clone();
    dev.variables.retain(|v| v.key != "token");
    w.fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();
    assert_eq!(got(&w.store, &w.dev_key("token")), None);
    // Flag cleared: value comes from the input row.
    let snap = w.fx.engine.environments().await.unwrap();
    let mut dev = snap.environments[0].clone();
    for v in &mut dev.variables {
        if v.key == "t2" {
            v.secret = false;
            v.value = "plainv".into();
        }
    }
    w.fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();
    assert_eq!(got(&w.store, &w.dev_key("t2")), None);
    assert!(text(&env_file(&w)).contains("plainv"));
    // Env deleted.
    let rev = w.fx.revision().await;
    w.fx.engine.delete_environment(w.dev, rev).await.unwrap();
    assert_eq!(got(&w.store, &w.dev_key("t3")), None);
}

#[tokio::test]
async fn ac02_f_secret_reveal_returns_value_or_none() {
    let ws = build(vec![], vec![secret_var("token"), secret_var("unset")]);
    let w = world_with(ws, store()).await;
    w.fx.engine
        .secret_set(w.env(), "token".into(), S.into())
        .await
        .unwrap();
    assert_eq!(
        w.fx.engine
            .secret_reveal(w.env(), "token".into())
            .await
            .unwrap()
            .as_deref(),
        Some(S)
    );
    assert_eq!(
        w.fx.engine
            .secret_reveal(w.env(), "unset".into())
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn ac02_g_only_referenced_secret_loaded_once_per_session() {
    let srv = serve_ok();
    let r = with_headers(
        request("R", "GET", &format!("{}/x", srv.base)),
        &[("Authorization", "Bearer {{token}}")],
    );
    let ws = build(
        vec![r.clone()],
        vec![secret_var("token"), secret_var("a"), secret_var("b")],
    );
    let st = store();
    let dev = ws.environments[0].id.to_string();
    for (k, v) in [("token", S), ("a", "va"), ("b", "vb")] {
        put(&st, &store_key(ws.id, &dev, k), v);
    }
    let w = world_with(ws, st).await;
    let _ = w.fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
    assert_eq!(w.store.get_calls(), 1, "only token read");
    let _ = w.fx.ok(r.id).await;
    assert_eq!(w.store.get_calls(), 1, "session cache");
    w.fx.engine
        .secret_set(w.env(), "token".into(), "n3w".into())
        .await
        .unwrap();
    let _ = w.fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer n3w")
    );
    assert_eq!(w.store.get_calls(), 1, "secret_set refreshed the cache");
}

#[tokio::test]
async fn ac02_h_chained_dependency_gets_real_secret() {
    let srv = serve(|h| {
        if h.path() == "/login" {
            Reply::json(200, r#"{"token":"tk1"}"#)
        } else {
            Reply::ok()
        }
    });
    let login = with_headers(
        request("Login", "POST", &format!("{}/login", srv.base)),
        &[("Authorization", "Bearer {{token}}")],
    );
    let me = with_headers(
        request("Me", "GET", &format!("{}/me", srv.base)),
        // Default resend policy is never (M3 AC-12.f: no cached response + resend
        // absent/never → template.chain_no_response, dependency not sent). This scenario
        // needs Login to be sent, so it uses the 'missing' policy.
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let w = world(vec![login, me.clone()], Some(S)).await;
    let _ = w.fx.ok(me.id).await;
    let hits = srv.hits();
    let l = hits
        .iter()
        .find(|h| h.path() == "/login")
        .expect("login sent");
    assert_eq!(l.header("authorization").as_deref(), Some("Bearer s3cr3t"));
    let m = hits.iter().find(|h| h.path() == "/me").unwrap();
    assert_eq!(m.header("x-t").as_deref(), Some("tk1"));
}

// ---------------------------------------------------------------- AC-03

fn bearer_req(base: &str) -> Request {
    with_headers(
        request("R", "GET", &format!("{base}/x")),
        &[("Authorization", "Bearer {{token}}")],
    )
}

fn unavailable_opts() -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            Arc::new(UnavailableStore) as Arc<dyn SecretStore>
        )),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

#[tokio::test]
async fn ac03_a_unavailable_store_keeps_template_and_warns() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let fx = open(&ws, unavailable_opts()).await;
    let (_, sent, warnings) = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer {{token}}")
    );
    assert_eq!(sent_values(&sent, "authorization"), ["Bearer {{token}}"]);
    let w = with_code(&warnings, "vars.secret_unavailable");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args.get("name").map(String::as_str), Some("token"));
    let err = err_of(
        fx.engine
            .secret_set(
                SecretScope::Environment {
                    id: ws.environments[0].id,
                },
                "token".into(),
                S.into(),
            )
            .await,
    );
    assert_eq!(err.code(), "secret.store_unavailable");
    assert!(grep_tree(fx.root(), S).is_empty());
}

#[tokio::test]
async fn ac03_b_strict_unavailable_fails_before_network() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let fx = open(&ws, unavailable_opts()).await;
    let err = err_of(
        fx.send_ctx(
            r.id,
            SendContext {
                strict: true,
                ..SendContext::default()
            },
        )
        .await,
    );
    assert_eq!(srv.count(), 0);
    let d = dump_err(&err);
    assert!(d.contains("vars.secret_unavailable"), "{d}");
    assert!(d.contains("token"), "{d}");
}

pub fn dump_err(e: &sendrook_engine::EngineError) -> String {
    format!("{} | {} | {:?} | {:?}", e.code(), e, e.args(), e)
}

#[test]
fn ac03_c_age_file_store_round_trip_and_bad_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".sendrook/secrets.age");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let st = AgeFileStore::open(&path, "pw").unwrap();
    st.set("k", S).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.windows(S.len()).any(|w| w == S.as_bytes()));
    drop(st);
    let again = AgeFileStore::open(&path, "pw").unwrap();
    assert_eq!(again.get("k").unwrap().as_deref(), Some(S));
    let bad = AgeFileStore::open(&path, "bad").and_then(|s| s.get("k").map(|_| s));
    assert!(
        matches!(bad, Err(SecretError::BadPassphrase)),
        "{:?}",
        bad.err()
    );
}

#[tokio::test]
async fn ac03_d_fallback_store_locked_then_unlocked() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let age = dir.path().join(".sendrook/secrets.age");
    fs::create_dir_all(age.parent().unwrap()).unwrap();
    let key = store_key(ws.id, &ws.environments[0].id.to_string(), "token");
    AgeFileStore::open(&age, "pw")
        .unwrap()
        .set(&key, S)
        .unwrap();

    let fallback = FallbackStore::new(Arc::new(UnavailableStore), age.clone());
    let engine = engine_opts(SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            Arc::new(fallback) as Arc<dyn SecretStore>
        )),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    });
    engine.open_workspace(dir.path()).await.unwrap();
    engine
        .select_environment(Some(ws.environments[0].id))
        .await
        .unwrap();
    let fx = Fx { dir, engine };

    assert_eq!(err_code(fx.send(r.id).await), "secret.locked");
    assert_eq!(srv.count(), 0);
    assert_eq!(
        err_code(fx.engine.secret_unlock("bad".into()).await),
        "secret.bad_passphrase"
    );
    fx.engine.secret_unlock("pw".into()).await.unwrap();
    let _ = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
    let gi = text(&fx.path(".gitignore"));
    assert!(
        gi.lines()
            .any(|l| l.trim() == ".sendrook/" || l.trim() == ".sendrook"),
        "{gi}"
    );
}

// ---------------------------------------------------------------- AC-04

const V: &str = "s3cr3tvalue";

fn leaky(base: &str) -> Request {
    let mut r = with_headers(
        request("R", "POST", &format!("{base}/echo")),
        &[("X-Custom", "{{token}}")],
    );
    r.params = vec![kv("q", "{{token}}")];
    raw_body(r, "{\"t\":\"{{token}}\"}")
}

fn echo_server() -> Server {
    serve(|h| {
        let x = h.header("x-custom").unwrap_or_default();
        Reply::new(200, format!("echo {x} {}", h.body_text())).header("X-Echo", &x)
    })
}

#[tokio::test]
async fn ac04_a_console_masks_url_header_and_body() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let w = world(vec![r.clone()], Some(V)).await;
    let _ = w.fx.ok(r.id).await;
    let hit = srv.last();
    assert_eq!(hit.header("x-custom").as_deref(), Some(V));
    assert!(hit.query().contains(V));
    assert!(hit.body_text().contains(V));
    let entry = console_of(&w.fx.engine, r.id);
    let d = dump(&entry);
    assert!(!d.contains(V), "{d}");
    assert!(entry.url.contains("q=***"), "{}", entry.url);
    assert_eq!(console_header(&entry, "x-custom"), "***");
    assert!(entry.redacted);
}

#[tokio::test]
async fn ac04_b_variable_context_has_no_secret_value() {
    let r = leaky("http://127.0.0.1:9");
    let w = world(vec![r.clone()], Some(V)).await;
    let ctx = w.fx.engine.variable_context(r.id).await.unwrap();
    let info = ctx
        .variables
        .iter()
        .find(|v| v.name == "token")
        .expect("token in context");
    assert!(info.secret);
    assert_eq!(info.value, None);
    assert!(!dump(&ctx).contains(V));
}

#[tokio::test]
async fn ac04_c_env_list_and_item_config_dtos_have_empty_values() {
    let mut ws = build(vec![], vec![secret_var("token")]);
    ws.collections[0].variables.push(secret_var("ctok"));
    let w = world_with(ws, store()).await;
    w.fx.engine
        .secret_set(w.env(), "token".into(), V.into())
        .await
        .unwrap();
    w.fx.engine
        .secret_set(
            SecretScope::Collection { id: w.col },
            "ctok".into(),
            V.into(),
        )
        .await
        .unwrap();
    let snap = w.fx.engine.environments().await.unwrap();
    let row = &snap.environments[0].variables[0];
    assert!(row.secret && row.value.is_empty());
    assert!(!dump(&snap).contains(V));
    let cfg = w.fx.engine.item_config(w.col).await.unwrap();
    assert!(cfg.variables[0].secret && cfg.variables[0].value.is_empty());
    assert!(!dump(&cfg).contains(V));
}

#[tokio::test]
async fn ac04_d_export_curl_and_auto_headers_keep_template_without_store_reads() {
    let r = leaky("http://127.0.0.1:9");
    let w = world(vec![r.clone()], Some(V)).await;
    let curl =
        w.fx.engine
            .export_snippet(r.id, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
    assert!(curl.contains("{{token}}") && !curl.contains(V), "{curl}");
    let auto = w.fx.engine.auto_headers(r.id).await.unwrap();
    assert!(!format!("{auto:?}").contains(V));
    assert_eq!(w.store.get_calls(), 0);
}

#[tokio::test]
async fn ac04_e_sent_tab_shows_real_wire_value() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let w = world(vec![r.clone()], Some(V)).await;
    let view =
        w.fx.engine
            .send_for_tab("t", r.id, SendContext::default(), never())
            .await
            .unwrap()
            .expect("not cancelled");
    let sent = view.sent.expect("sent request");
    assert_eq!(sent_values(&sent, "x-custom"), [V]);
}

#[tokio::test]
async fn ac04_f_saved_example_masks_secret() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let w = world(vec![r.clone()], Some(V)).await;
    let view =
        w.fx.engine
            .send_for_tab("t", r.id, SendContext::default(), never())
            .await
            .unwrap()
            .unwrap();
    w.fx.engine
        .example_save(
            r.id,
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            "ex".into(),
            false,
        )
        .await
        .unwrap();
    assert!(
        grep_tree(w.fx.root(), V).is_empty(),
        "{:?}",
        grep_tree(w.fx.root(), V)
    );
    let examples = grep_tree(w.fx.root(), "***");
    assert!(!examples.is_empty(), "example files carry ***");
}

#[tokio::test]
async fn ac04_g_errors_never_carry_secret_value() {
    let r = request("R", "GET", "http://{{token}}/x");
    let w = world(vec![r.clone()], Some("bad host")).await;
    let err = err_of(w.fx.send(r.id).await);
    assert_eq!(err.code(), "http.invalid_url");
    let d = dump_err(&err);
    assert!(d.contains("{{token}}"), "{d}");
    assert!(!d.contains("bad host"), "{d}");

    let mut b = request("B", "POST", "http://127.0.0.1:9/x");
    b.body = Body::Binary {
        path: "{{token}}".into(),
        extra: Extra::new(),
    };
    let w = world(vec![b.clone()], Some("../zz-out-secret.bin")).await;
    let err = err_of(w.fx.send(b.id).await);
    assert_eq!(err.code(), "workspace.path_outside");
    assert!(
        !dump_err(&err).contains("zz-out-secret"),
        "{}",
        dump_err(&err)
    );
}

// ---------------------------------------------------------------- AC-06

#[test]
fn ac06_b_c_basic_none_inherit_layout_and_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = request("Login", "GET", "http://h/");
    r.auth = basic("u", "{{pw}}");
    let mut n = request("Open", "GET", "http://h/");
    n.auth = Auth::None;
    let i = request("Inh", "GET", "http://h/");
    save_workspace(
        dir.path(),
        &workspace_v(
            3,
            vec![collection(
                "C",
                vec![Item::Request(r), Item::Request(n.clone()), Item::Request(i)],
            )],
        ),
    );
    let login = text(&find_file(dir.path(), "login.req.yaml"));
    assert!(
        login.contains("auth:\n  type: basic\n  username: u\n  password: \"{{pw}}\"\n"),
        "{login}"
    );
    assert_eq!(manifest_version(dir.path()), 4, "basic → v4 (AC-06.d)");

    let dir = tempfile::tempdir().unwrap();
    let i = request("Inh", "GET", "http://h/");
    save_workspace(
        dir.path(),
        &workspace_v(
            3,
            vec![collection("C", vec![Item::Request(n), Item::Request(i)])],
        ),
    );
    assert!(text(&find_file(dir.path(), "open.req.yaml")).contains("auth:\n  type: none\n"));
    assert!(!text(&find_file(dir.path(), "inh.req.yaml")).contains("auth:"));
    assert_eq!(
        manifest_version(dir.path()),
        3,
        "only Inherit/None → stays 3"
    );
}

#[test]
fn ac06_d_collection_or_folder_auth_raises_format_version() {
    for owner in ["collection", "folder"] {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = workspace_v(
            3,
            vec![collection("C", vec![Item::Folder(folder("F", vec![]))])],
        );
        match owner {
            "collection" => ws.collections[0].auth = bearer("{{t}}"),
            _ => match &mut ws.collections[0].items[0] {
                Item::Folder(f) => f.auth = basic("u", "{{pw}}"),
                Item::Request(_) => unreachable!(),
            },
        }
        save_workspace(dir.path(), &ws);
        assert_eq!(manifest_version(dir.path()), 4, "{owner}");
    }
}

#[test]
fn ac06_a_unknown_auth_keys_kept_and_load_save_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = request("Login", "GET", "http://h/");
    r.auth = bearer("{{t}}");
    save_workspace(
        dir.path(),
        &workspace(vec![collection("C", vec![Item::Request(r)])]),
    );
    let file = find_file(dir.path(), "login.req.yaml");
    // AC-06.a: keys are written in field-list order and load→save is byte-identical for
    // files in that order; unknown keys are kept (extra) but re-emitted after known keys.
    // So the byte-identical case uses canonical order (`future_key` right after `token`),
    // and the out-of-order case (next test) checks only survival.
    let t: String = text(&file)
        .lines()
        .flat_map(|l| {
            let extra = l
                .starts_with("  token:")
                .then_some("  future_key: keep-me\n");
            [format!("{l}\n")]
                .into_iter()
                .chain(extra.map(String::from))
        })
        .collect();
    assert!(t.contains("future_key"), "{t}");
    fs::write(&file, &t).unwrap();
    let before = files(dir.path());
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    let mut index = opened.file_index;
    sendrook_workspace::save(&opened.workspace, dir.path(), &mut index).unwrap();
    assert_eq!(files(dir.path()), before);
    assert!(text(&file).contains("future_key: keep-me"));
}

/// AC-06.a: unknown keys are kept (extra) but re-emitted after known keys, so a key hand
/// placed between `type` and `token` is checked for survival only, not byte identity.
#[test]
fn ac06_a_unknown_auth_key_in_any_position_survives_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = request("Login", "GET", "http://h/");
    r.auth = bearer("{{t}}");
    save_workspace(
        dir.path(),
        &workspace(vec![collection("C", vec![Item::Request(r)])]),
    );
    let file = find_file(dir.path(), "login.req.yaml");
    let t = text(&file).replace(
        "  type: bearer\n",
        "  type: bearer\n  future_key: keep-me\n",
    );
    assert!(t.contains("future_key"), "{t}");
    fs::write(&file, &t).unwrap();
    let opened = sendrook_workspace::open(dir.path()).unwrap();
    let (mut ws, mut index) = (opened.workspace, opened.file_index);
    match &mut ws.collections[0].items[0] {
        Item::Request(r) => r.url = "http://h/changed".into(),
        Item::Folder(_) => unreachable!(),
    }
    sendrook_workspace::save(&ws, dir.path(), &mut index).unwrap();
    let after = text(&file);
    assert!(
        after.contains("http://h/changed"),
        "file rewritten: {after}"
    );
    assert!(after.contains("future_key: keep-me"), "{after}");
    let reopened = sendrook_workspace::open(dir.path()).unwrap().workspace;
    match &reopened.collections[0].items[0] {
        Item::Request(r) => assert_eq!(r.url, "http://h/changed"),
        Item::Folder(_) => unreachable!(),
    }
}

#[test]
fn ac06_e_unknown_auth_type_is_parse_error_naming_file() {
    let dir = tempfile::tempdir().unwrap();
    let r = request("Login", "GET", "http://h/");
    save_workspace(
        dir.path(),
        &workspace(vec![collection("C", vec![Item::Request(r)])]),
    );
    let file = find_file(dir.path(), "login.req.yaml");
    let t = text(&file);
    fs::write(&file, format!("{t}auth:\n  type: kerberos\n")).unwrap();
    let err = sendrook_workspace::open(dir.path()).expect_err("kerberos is unknown");
    assert_eq!(err.code(), "workspace.parse");
    assert!(err.to_string().contains("login.req.yaml"), "{err}");
}

#[tokio::test]
async fn ac06_f_request_edit_auth_and_set_item_config_auth() {
    let mut r = request("R", "GET", "http://h/");
    let a = bearer("{{t}}");
    r.apply(RequestEdit::Auth(a.clone()));
    assert_eq!(r.auth, a);

    let ws = workspace(vec![collection(
        "Users",
        vec![Item::Folder(folder("F", vec![]))],
    )]);
    let col = ws.collections[0].id;
    let fol = match &ws.collections[0].items[0] {
        Item::Folder(f) => f.id,
        Item::Request(_) => unreachable!(),
    };
    let fx = open(&ws, opts(&store())).await;
    let rev = fx.revision().await;
    let cfg = fx
        .engine
        .set_item_config(col, vec![], vec![], basic("u", "p"), rev)
        .await
        .unwrap();
    assert_eq!(cfg.auth, basic("u", "p"));
    assert!(text(&find_file(fx.root(), "_collection.yaml")).contains("type: basic"));
    let rev = fx.revision().await;
    fx.engine
        .set_item_config(fol, vec![], vec![], bearer("{{t}}"), rev)
        .await
        .unwrap();
    assert!(text(&find_file(fx.root(), "_folder.yaml")).contains("type: bearer"));
    assert_eq!(
        fx.engine.item_config(fol).await.unwrap().auth,
        bearer("{{t}}")
    );
    assert_eq!(
        err_code(
            fx.engine
                .set_item_config(col, vec![], vec![], Auth::None, rev)
                .await
        ),
        "vars.stale_revision"
    );
}

#[test]
fn ac06_g_random_auth_round_trips() {
    use sendrook_model::AuthPlacement;
    let variants = [
        Auth::None,
        basic("u", "{{p}}"),
        bearer("t"),
        api_key("X-K", "v", AuthPlacement::Query),
    ];
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(16));
    runner
        .run(&(0usize..4, 0usize..4, 0usize..4), |(a, b, c)| {
            let mut r = request("R", "GET", "http://h/");
            r.auth = variants[a].clone();
            let mut f = folder("F", vec![Item::Request(r)]);
            f.auth = variants[b].clone();
            let mut col = collection("C", vec![Item::Folder(f)]);
            col.auth = variants[c].clone();
            let ws = workspace(vec![col]);
            let dir = tempfile::tempdir().unwrap();
            save_workspace(dir.path(), &ws);
            let first = files(dir.path());
            let opened = sendrook_workspace::open(dir.path()).unwrap();
            let (loaded, mut index) = (opened.workspace, opened.file_index);
            prop_assert_eq!(&loaded.collections, &ws.collections);
            sendrook_workspace::save(&loaded, dir.path(), &mut index).unwrap();
            prop_assert_eq!(files(dir.path()), first);
            Ok(())
        })
        .unwrap();
}
