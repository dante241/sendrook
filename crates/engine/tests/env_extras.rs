//! Environment extras of the Environments screen: duplicate, usage count, local
//! (this machine) values in `local.yaml`, read-only other sources and the env file text.

use crate::team::m3b::m3 as common;

use std::fs;
use std::sync::Arc;

use common::{
    Fx, Server, collection, environment, err_code, folder, request, serve_ok, text, var,
    with_headers, workspace,
};
use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, Item, SecretScope, Variable};
use sendrook_storage::{MemoryStore, SecretStore, secret_key};

fn secret(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

/// Collection "Users": request "A" (`X-Host: {{host}}`, URL `{{host}}` too), request
/// "B" in a folder (`X-Tok: {{token}}`), request "C" (no template); envs "Dev"
/// (host, token secret, plain `user`) and "Prod" (other).
struct World {
    fx: Fx,
    server: Server,
    store: Arc<MemoryStore>,
    ws: Id,
    a: Id,
    dev: Id,
    prod: Id,
}

async fn world() -> World {
    let server = serve_ok();
    let a = with_headers(
        request("A", "GET", &format!("{}/?h={{{{host}}}}", server.base)),
        &[("X-Host", "{{host}}")],
    );
    let b = with_headers(request("B", "GET", &server.base), &[("X-Tok", "{{token}}")]);
    let c = request("C", "GET", &server.base);
    let a_id = a.id;
    let col = collection(
        "Users",
        vec![
            Item::Request(a),
            Item::Folder(folder("F", vec![Item::Request(b)])),
            Item::Request(c),
        ],
    );
    let mut ws = workspace(vec![col]);
    let dev = environment(
        "Dev",
        vec![var("host", "dev-one"), secret("token"), var("user", "u1")],
    );
    let prod = environment("Prod", vec![var("other", "x")]);
    let (dev_id, prod_id, ws_id) = (dev.id, prod.id, ws.id);
    ws.environments = vec![dev, prod];
    let store = Arc::new(MemoryStore::default());
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store.clone())),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    );
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(dev_id).await;
    World {
        fx,
        server,
        store,
        ws: ws_id,
        a: a_id,
        dev: dev_id,
        prod: prod_id,
    }
}

async fn sent_host(w: &World) -> Option<String> {
    w.fx.ok(w.a).await;
    w.server.last().header("x-host")
}

// ------------------------------------------------------------- duplicate

#[tokio::test]
async fn duplicate_copies_rows_as_name_copy_after_the_original_without_secret_values() {
    let w = world().await;
    let e = &w.fx.engine;
    let ws_id = w.ws;
    let dev_token = secret_key(&ws_id, &SecretScope::Environment { id: w.dev }, "token");
    w.store.set(&dev_token, "s3cret").unwrap();
    let before = w.fx.revision().await;

    let copy = e.duplicate_environment(w.dev).await.unwrap();
    assert_eq!(copy.name, "Dev copy");
    assert_ne!(copy.id, w.dev);
    let keys: Vec<&str> = copy.variables.iter().map(|v| v.key.as_str()).collect();
    assert_eq!(keys, ["host", "token", "user"]);
    assert_eq!(copy.variables[0].value, "dev-one");
    assert!(copy.variables[1].secret);
    assert_eq!(copy.variables[1].value, "");
    let copy_token = secret_key(&ws_id, &SecretScope::Environment { id: copy.id }, "token");
    assert_eq!(w.store.get(&copy_token).unwrap(), None);
    assert_eq!(w.store.get(&dev_token).unwrap().as_deref(), Some("s3cret"));

    let file = w.fx.path("environments/dev-copy.env.yaml");
    assert!(text(&file).contains("name: Dev copy"), "{}", text(&file));
    let snap = e.environments().await.unwrap();
    assert_eq!(snap.revision, before + 1);
    let names: Vec<&str> = snap.environments.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Dev", "Dev copy", "Prod"]);

    // The copy's name is taken: the next one is numbered.
    let again = e.duplicate_environment(w.dev).await.unwrap();
    assert_eq!(again.name, "Dev copy 2");
    assert_eq!(
        err_code(e.duplicate_environment(Id::new()).await),
        "env.not_found"
    );
}

// ------------------------------------------------------------------ usage

#[tokio::test]
async fn usage_counts_requests_referencing_a_variable_of_the_env_once_each() {
    let w = world().await;
    let e = &w.fx.engine;
    // A uses `host` twice, B uses `token`; C uses nothing.
    assert_eq!(e.environment_usage(w.dev, None).await.unwrap(), 2);
    assert_eq!(e.environment_usage(w.prod, None).await.unwrap(), 0);
    // Only the named variable: `host` is in A, `token` in B, `user` nowhere.
    assert_eq!(e.environment_usage(w.dev, Some("host")).await.unwrap(), 1);
    assert_eq!(e.environment_usage(w.dev, Some("token")).await.unwrap(), 1);
    assert_eq!(e.environment_usage(w.dev, Some("user")).await.unwrap(), 0);
    assert_eq!(e.environment_usage(w.dev, Some("absent")).await.unwrap(), 0);
    assert_eq!(
        err_code(e.environment_usage(Id::new(), None).await),
        "env.not_found"
    );
}

// ------------------------------------------------------------ local values

#[tokio::test]
async fn local_value_wins_over_the_shared_one_and_lives_only_in_local_yaml() {
    let w = world().await;
    let e = &w.fx.engine;
    let env_file = w.fx.path("environments/dev.env.yaml");
    let shared_text = text(&env_file);
    let revision = w.fx.revision().await;
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-one"));

    let snap = e
        .set_local_env_value(w.dev, "host".into(), Some("mine".into()))
        .await
        .unwrap();
    assert_eq!(snap.local[&w.dev]["host"], "mine");
    assert_eq!(
        snap.revision,
        revision + 1,
        "other windows see a new revision and reload"
    );
    assert_eq!(text(&env_file), shared_text);
    let local = sendrook_workspace::read_local(w.fx.root()).unwrap();
    assert_eq!(local.env_values[&w.dev]["host"], "mine");
    assert_eq!(
        local.active_env,
        Some(w.dev),
        "the rest of local.yaml is kept"
    );
    assert_eq!(sent_host(&w).await.as_deref(), Some("mine"));

    // A reopen reads it back.
    let other = common::engine();
    other.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(
        other.environments().await.unwrap().local[&w.dev]["host"],
        "mine"
    );

    // Clearing the last value drops the env entry and the key from the file.
    let snap = e
        .set_local_env_value(w.dev, "host".into(), None)
        .await
        .unwrap();
    assert!(snap.local.is_empty(), "{:?}", snap.local);
    let raw = text(&w.fx.path(".sendrook/local.yaml"));
    assert!(!raw.contains("env_values"), "{raw}");
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-one"));
}

#[tokio::test]
async fn local_value_of_a_secret_or_unknown_variable_is_refused() {
    let w = world().await;
    let e = &w.fx.engine;
    let set = |env, name: &str| e.set_local_env_value(env, name.into(), Some("v".into()));
    assert_eq!(err_code(set(w.dev, "token").await), "env.local_secret");
    assert_eq!(err_code(set(w.dev, "nope").await), "env.variable_not_found");
    assert_eq!(err_code(set(Id::new(), "host").await), "env.not_found");
    let local = sendrook_workspace::read_local(w.fx.root()).unwrap();
    assert!(local.env_values.is_empty());
}

#[tokio::test]
async fn local_value_of_another_env_is_not_used() {
    let w = world().await;
    let e = &w.fx.engine;
    e.set_local_env_value(w.prod, "other".into(), Some("y".into()))
        .await
        .unwrap();
    e.set_local_env_value(w.dev, "user".into(), Some("u2".into()))
        .await
        .unwrap();
    let ctx = e.variable_context(w.a).await.unwrap();
    let value = |n: &str| {
        ctx.variables
            .iter()
            .find(|v| v.name == n)
            .and_then(|v| v.value.clone())
    };
    assert_eq!(value("user").as_deref(), Some("u2"));
    assert_eq!(value("other"), None);
}

#[tokio::test]
async fn renaming_a_variable_moves_its_local_value_to_the_new_name() {
    let w = world().await;
    let e = &w.fx.engine;
    e.set_local_env_value(w.dev, "host".into(), Some("mine".into()))
        .await
        .unwrap();
    let snap = e.environments().await.unwrap();
    let mut dev = snap
        .environments
        .iter()
        .find(|env| env.id == w.dev)
        .unwrap()
        .clone();
    dev.variables[0].key = "server".into();

    let snap = e.save_environment(dev, snap.revision).await.unwrap();

    assert_eq!(
        snap.local[&w.dev].get("server").map(String::as_str),
        Some("mine")
    );
    assert!(!snap.local[&w.dev].contains_key("host"), "{:?}", snap.local);
    let local = sendrook_workspace::read_local(w.fx.root()).unwrap();
    assert_eq!(local.env_values[&w.dev]["server"], "mine");
    assert!(!local.env_values[&w.dev].contains_key("host"));
}

// ---------------------------------------------------------- other sources

#[tokio::test]
async fn sources_list_the_workspace_dotenv_and_the_os_environment() {
    let w = world().await;
    let e = &w.fx.engine;
    assert!(e.environment_sources().await.unwrap().dotenv.is_empty());
    fs::write(w.fx.path(".env"), "API_KEY=abc\nREGION=eu\n").unwrap();
    let sources = e.environment_sources().await.unwrap();
    assert_eq!(sources.dotenv.len(), 2);
    assert_eq!(sources.dotenv["API_KEY"], "abc");
    assert_eq!(sources.dotenv["REGION"], "eu");
    // Listed under the name the OS spells it with (`Path` on Windows).
    let (name, path) = std::env::vars()
        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
        .unwrap();
    assert_eq!(sources.os.get(&name), Some(&path));
}

// -------------------------------------------------------------------- yaml

#[tokio::test]
async fn yaml_is_the_env_file_text_on_disk() {
    let w = world().await;
    let e = &w.fx.engine;
    let file = w.fx.path("environments/dev.env.yaml");
    assert_eq!(e.environment_yaml(w.dev).await.unwrap(), text(&file));
    let mut env = e.environments().await.unwrap().environments[0].clone();
    env.variables.push(var("added", "1"));
    e.save_environment(env, w.fx.revision().await)
        .await
        .unwrap();
    let yaml = e.environment_yaml(w.dev).await.unwrap();
    assert!(yaml.contains("key: added"), "{yaml}");
    assert_eq!(yaml, text(&file));
    assert_eq!(
        err_code(e.environment_yaml(Id::new()).await),
        "env.not_found"
    );
}
