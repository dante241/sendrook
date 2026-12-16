//! T11: sending with secret variables (D5, AR-80) and masking them (AR-33, AR-72, AR-83).
//!
//! Secret rows are filled lazily from the injected `MemoryStore` (its `get` counter
//! proves laziness and the per-session cache); the wire carries the real value, the
//! console, saved examples and error args never do; previews keep `{{name}}`.
//! Everything talks to 127.0.0.1 only (AR-101).
//!
//! Clauses: AC-01.e, AC-02.g, AC-02.h, AC-03.a, AC-03.b, AC-03.d, AC-04.a, AC-04.b,
//! AC-04.d, AC-04.e, AC-04.f, AC-04.g, AC-07.i.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::fs;
use std::sync::Arc;

use common::*;
use sendrook_engine::{EngineError, SharedOptions};
use sendrook_model::{
    Body, EnvironmentSelection, Extra, Id, Item, Request, ResponseRef, ResponseView, SecretScope,
    SendContext, SnippetLang, Variable, Workspace,
};
use sendrook_platform::secrets::{AgeFileStore, FallbackStore};
use sendrook_storage::{MemoryStore, SecretStore, UnavailableStore};

const SECRET: &str = "s3cr3tvalue";

// ---------------------------------------------------------------- fixtures

/// One collection holding `reqs`, env "Dev" with `rows`.
fn build(reqs: Vec<Request>, rows: Vec<Variable>) -> Workspace {
    ws_env(
        vec![collection(
            "C",
            reqs.into_iter().map(Item::Request).collect(),
        )],
        environment("Dev", rows),
    )
}

fn dev_key(ws: &Workspace, key: &str) -> String {
    store_key(ws.id, &ws.environments[0].id.to_string(), key)
}

/// Dev with secret `token` (value `value` in the store when given), opened and selected.
async fn world(reqs: Vec<Request>, value: Option<&str>) -> (Fx, Arc<MemoryStore>) {
    let ws = build(reqs, vec![secret_var("token")]);
    let st = store();
    if let Some(v) = value {
        put(&st, &dev_key(&ws, "token"), v);
    }
    (open(&ws, opts(&st)).await, st)
}

fn bearer_req(base: &str) -> Request {
    with_headers(
        request("R", "GET", &format!("{base}/x")),
        &[("Authorization", "Bearer {{token}}")],
    )
}

/// `token` in a header, a query param and the body.
fn leaky(base: &str) -> Request {
    let mut r = with_headers(
        request("R", "POST", &format!("{base}/echo")),
        &[("X-Custom", "{{token}}")],
    );
    r.params = vec![kv("q", "{{token}}")];
    raw_body(r, "{\"t\":\"{{token}}\"}")
}

/// Echoes `X-Custom` into a response header and the body (with the request body).
fn echo_server() -> Server {
    serve(|h| {
        let x = h.header("x-custom").unwrap_or_default();
        Reply::new(200, format!("echo {x} {}", h.body_text())).header("X-Echo", &x)
    })
}

fn unavailable_opts() -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            Arc::new(UnavailableStore) as Arc<dyn SecretStore>
        )),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// Code, message, args and debug form of an error, for contains checks.
fn err_dump(e: &EngineError) -> String {
    format!("{} | {} | {:?} | {:?}", e.code(), e, e.args(), e)
}

/// Sends `id` for a tab and returns its view.
async fn tab(fx: &Fx, id: Id) -> ResponseView {
    fx.engine
        .send_for_tab("t", id, SendContext::default(), never())
        .await
        .unwrap()
        .expect("not cancelled")
}

// ---------------------------------------------------------------- AC-01

/// AC-01.e: a hand-edited `secret: true` row with `value: <x>` in the file → `open`
/// warns `vars.secret_in_file {name: token, path}`, the engine never sends `<x>`,
/// the next save writes `value: ""`.
#[tokio::test]
async fn ac01_e_value_in_file_is_never_sent() {
    const IN_FILE: &str = "h4nd3d1t3d";
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let file = dir.path().join("environments/dev.env.yaml");
    let t = text(&file);
    assert!(t.contains("value: \"\""), "{t}");
    fs::write(
        &file,
        t.replacen("value: \"\"", &format!("value: {IN_FILE}"), 1),
    )
    .unwrap();

    let engine = engine_opts(opts(&store()));
    let snap = engine.open_workspace(dir.path()).await.unwrap();
    let warn = with_code(&snap.warnings, "vars.secret_in_file");
    assert_eq!(warn.len(), 1, "{:?}", snap.warnings);
    assert_eq!(warn[0].args.get("name").map(String::as_str), Some("token"));
    assert!(warn[0].args.contains_key("path"), "{:?}", warn[0]);
    engine
        .select_environment(Some(ws.environments[0].id))
        .await
        .unwrap();
    let fx = Fx { dir, engine };
    let _ = fx.send(r.id).await;
    for hit in srv.hits() {
        assert!(
            !hit.raw
                .windows(IN_FILE.len())
                .any(|w| w == IN_FILE.as_bytes()),
            "file value reached the wire"
        );
    }

    let envs = fx.engine.environments().await.unwrap();
    fx.engine
        .save_environment(envs.environments[0].clone(), envs.revision)
        .await
        .unwrap();
    let t = text(&file);
    assert!(t.contains("value: \"\""), "{t}");
    assert!(!t.contains(IN_FILE), "{t}");
}

// ---------------------------------------------------------------- AC-02

/// AC-02.g: the wire carries the stored value; only the referenced secret is read,
/// once per session; `secret_set` refreshes what the next send uses.
#[tokio::test]
async fn ac02_g_referenced_secret_loaded_lazily_once_per_session() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(
        vec![r.clone()],
        vec![secret_var("token"), secret_var("a"), secret_var("b")],
    );
    let st = store();
    for (k, v) in [("token", "s3cr3t"), ("a", "va"), ("b", "vb")] {
        put(&st, &dev_key(&ws, k), v);
    }
    let fx = open(&ws, opts(&st)).await;

    let _ = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
    assert_eq!(st.get_calls(), 1, "only the referenced secret is read");

    let _ = fx.ok(r.id).await;
    assert_eq!(
        st.get_calls(),
        1,
        "second send in the session hits the cache"
    );

    fx.engine
        .secret_set(
            SecretScope::Environment {
                id: ws.environments[0].id,
            },
            "token".into(),
            "n3w".into(),
        )
        .await
        .unwrap();
    let _ = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer n3w")
    );
}

/// AC-02.h: a chained dependency using the secret gets the real value too.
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
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let (fx, _st) = world(vec![login, me.clone()], Some("s3cr3t")).await;
    let _ = fx.ok(me.id).await;
    let hits = srv.hits();
    let l = hits
        .iter()
        .find(|h| h.path() == "/login")
        .unwrap_or_else(|| panic!("login not sent: {:?}", srv.paths()));
    assert_eq!(l.header("authorization").as_deref(), Some("Bearer s3cr3t"));
    let m = hits.iter().find(|h| h.path() == "/me").expect("me sent");
    assert_eq!(m.header("x-t").as_deref(), Some("tk1"));
}

// ---------------------------------------------------------------- AC-03

/// AC-03.a: store unavailable → wire keeps `{{token}}`, warning
/// `vars.secret_unavailable {name: token}`; `secret_set` →
/// `secret.store_unavailable`; no file under the root or data_dir has the value.
#[tokio::test]
async fn ac03_a_unavailable_store_keeps_template_and_warns() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let data = tempfile::tempdir().unwrap();
    let fx = open(
        &ws,
        SharedOptions {
            data_dir: Some(data.path().to_path_buf()),
            ..unavailable_opts()
        },
    )
    .await;
    let (_, sent, warnings) = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer {{token}}")
    );
    assert_eq!(sent_values(&sent, "authorization"), ["Bearer {{token}}"]);
    let w = with_code(&warnings, "vars.secret_unavailable");
    assert!(!w.is_empty(), "{warnings:?}");
    assert!(
        w.iter()
            .all(|d| d.args.get("name").map(String::as_str) == Some("token")),
        "{warnings:?}"
    );

    let err = err_of(
        fx.engine
            .secret_set(
                SecretScope::Environment {
                    id: ws.environments[0].id,
                },
                "token".into(),
                SECRET.into(),
            )
            .await,
    );
    assert_eq!(err.code(), "secret.store_unavailable");
    assert!(grep_tree(fx.root(), SECRET).is_empty());
    assert!(grep_tree(data.path(), SECRET).is_empty());
}

/// AC-03.b: same with `strict` → error before any network, naming `token` with
/// `vars.secret_unavailable`.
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
    assert_eq!(err.code(), "template.strict");
    let d = err_dump(&err);
    assert!(d.contains("vars.secret_unavailable"), "{d}");
    assert!(d.contains("token"), "{d}");
}

/// AC-03.d: fallback store without passphrase → `secret.locked` before network;
/// after `secret_unlock` the value comes from `.sendrook/secrets.age`, and
/// `.sendrook/` stays git-ignored.
#[tokio::test]
async fn ac03_d_locked_fallback_fails_then_unlock_sends() {
    let srv = serve_ok();
    let r = bearer_req(&srv.base);
    let ws = build(vec![r.clone()], vec![secret_var("token")]);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let age = dir.path().join(".sendrook/secrets.age");
    fs::create_dir_all(age.parent().unwrap()).unwrap();
    AgeFileStore::open(&age, "pw")
        .unwrap()
        .set(&dev_key(&ws, "token"), "s3cr3t")
        .unwrap();

    let fallback = FallbackStore::new(Arc::new(UnavailableStore), age);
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
    fx.engine.secret_unlock("pw".into()).await.unwrap();
    let _ = fx.ok(r.id).await;
    assert_eq!(
        srv.last().header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
    let gi = text(&fx.path(".gitignore"));
    assert!(
        gi.lines()
            .any(|l| matches!(l.trim(), ".sendrook/" | ".sendrook")),
        "{gi}"
    );
}

// ---------------------------------------------------------------- AC-04

/// AC-04.a: header, query and body carry the value on the wire; the console entry
/// shows `***` in all three and is marked redacted.
#[tokio::test]
async fn ac04_a_console_masks_url_header_and_body() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let (fx, _st) = world(vec![r.clone()], Some(SECRET)).await;
    let _ = fx.ok(r.id).await;
    let hit = srv.last();
    assert_eq!(hit.header("x-custom").as_deref(), Some(SECRET));
    assert!(hit.query().contains(SECRET));
    assert!(hit.body_text().contains(SECRET));

    let entry = console_of(&fx.engine, r.id);
    assert!(!dump(&entry).contains(SECRET), "{}", dump(&entry));
    assert!(entry.url.contains("***"), "{}", entry.url);
    assert_eq!(console_header(&entry, "x-custom"), "***");
    assert!(dump(&entry.sent).contains("***"));
    assert!(entry.redacted);
}

/// AC-04.b: `variable_context` → `token` is secret with no value; JSON has no value.
#[tokio::test]
async fn ac04_b_variable_context_has_no_secret_value() {
    let r = leaky("http://127.0.0.1:9");
    let (fx, _st) = world(vec![r.clone()], Some(SECRET)).await;
    let ctx = fx.engine.variable_context(r.id).await.unwrap();
    let info = ctx
        .variables
        .iter()
        .find(|v| v.name == "token")
        .expect("token in context");
    assert!(info.secret);
    assert_eq!(info.value, None);
    assert!(!serde_json::to_string(&ctx).unwrap().contains(SECRET));
}

/// AC-04.d: the cURL snippet and `auto_headers` keep `{{token}}`, carry no warning and
/// never read the store.
#[tokio::test]
async fn ac04_d_previews_keep_template_without_store_reads() {
    let r = leaky("http://127.0.0.1:9");
    let (fx, st) = world(vec![r.clone()], Some(SECRET)).await;
    let curl = fx
        .engine
        .export_snippet(r.id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("{{token}}"), "{curl}");
    assert!(!curl.contains(SECRET), "{curl}");
    let auto = fx.engine.auto_headers(r.id).await.unwrap();
    assert!(!dump(&auto).contains(SECRET));
    for out in [curl.as_str(), &dump(&auto)] {
        assert!(!out.contains("vars.secret_unavailable"), "{out}");
        assert!(!out.contains("template.undefined"), "{out}");
    }
    assert_eq!(st.get_calls(), 0);
}

/// AC-04.e: the in-memory Sent tab shows the real wire value.
#[tokio::test]
async fn ac04_e_sent_tab_shows_real_value() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let (fx, _st) = world(vec![r.clone()], Some(SECRET)).await;
    let view = tab(&fx, r.id).await;
    let sent = view.sent.expect("sent request");
    assert_eq!(sent_values(&sent, "x-custom"), [SECRET]);
}

/// AC-04.f: the server echoes the secret; the example saved from that response
/// carries `***`, no file under the workspace holds the value.
#[tokio::test]
async fn ac04_f_saved_example_masks_secret() {
    let srv = echo_server();
    let r = leaky(&srv.base);
    let (fx, _st) = world(vec![r.clone()], Some(SECRET)).await;
    let view = tab(&fx, r.id).await;
    fx.engine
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
    let leaked = grep_tree(fx.root(), SECRET);
    assert!(leaked.is_empty(), "{leaked:?}");
    assert!(
        !grep_tree(fx.root(), "***").is_empty(),
        "the example carries ***"
    );
}

/// AC-04.g: errors name `{{token}}`, never its value (invalid URL, body file
/// outside the root).
#[tokio::test]
async fn ac04_g_errors_never_carry_secret_value() {
    let r = request("R", "GET", "http://{{token}}/x");
    let (fx, _st) = world(vec![r.clone()], Some("bad host")).await;
    let err = err_of(fx.send(r.id).await);
    assert_eq!(err.code(), "http.invalid_url");
    let d = err_dump(&err);
    assert!(d.contains("{{token}}"), "{d}");
    assert!(!d.contains("bad host"), "{d}");

    let mut b = request("B", "POST", "http://127.0.0.1:9/x");
    b.body = Body::Binary {
        path: "{{token}}".into(),
        extra: Extra::new(),
    };
    let (fx, _st) = world(vec![b.clone()], Some("../zz-out-secret.bin")).await;
    let err = err_of(fx.send(b.id).await);
    assert_eq!(err.code(), "workspace.path_outside");
    let d = err_dump(&err);
    assert!(!d.contains("zz-out-secret"), "{d}");
}

// ---------------------------------------------------------------- AC-07

/// AC-07.i: Basic `password: {{pw}}` with `pw` secret → loaded lazily (one `get`, the
/// unreferenced secret untouched), real Basic on the wire, console masked, and
/// `inherited_auth`/`variable_context` keep the template without the value.
#[tokio::test]
async fn ac07_i_secret_in_auth_field_loaded_lazily_and_masked() {
    let srv = serve_ok();
    let r = request("R", "GET", &format!("{}/x", srv.base));
    let mut c = collection("Users", vec![Item::Request(r.clone())]);
    c.auth = basic("u", "{{pw}}");
    let mut ws = workspace(vec![c]);
    ws.environments.push(environment(
        "Dev",
        vec![secret_var("pw"), secret_var("unused")],
    ));
    let st = store();
    put(&st, &dev_key(&ws, "pw"), "hunter22");
    put(&st, &dev_key(&ws, "unused"), "other");
    let fx = open(&ws, opts(&st)).await;

    let _ = fx.ok(r.id).await;
    let b = b64(b"u:hunter22");
    assert_eq!(
        srv.last().header("authorization"),
        Some(format!("Basic {b}"))
    );
    assert_eq!(st.get_calls(), 1);

    let d = dump(&console_of(&fx.engine, r.id));
    assert!(d.contains("***"), "{d}");
    assert!(!d.contains("hunter22") && !d.contains(&b), "{d}");

    let inh = fx.engine.inherited_auth(r.id).await.unwrap();
    assert_eq!(inh.auth, basic("u", "{{pw}}"));
    let ctx = fx.engine.variable_context(r.id).await.unwrap();
    let pw = ctx
        .variables
        .iter()
        .find(|v| v.name == "pw")
        .expect("pw in context");
    assert!(pw.secret);
    assert_eq!(pw.value, None);
    assert!(!dump(&ctx).contains("hunter22"));
}
