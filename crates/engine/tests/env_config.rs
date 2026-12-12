//! T10: engine config ops — environments, globals and container config through
//! `Engine::commit` with a per-session `vars_revision` (CAS, events, watcher reload),
//! `select_environment` / `set_window_local` sharing `local.yaml`.
//!
//! AC-03.e routing of `workspace://changed` to the windows of one workspace (MockRuntime)
//! is asserted in `app/src-tauri/tests/ipc.rs`; here only the engine side: each write
//! publishes an event carrying the workspace root, `active_env` and `vars_revision`.

#[path = "acceptance_m3/common.rs"]
mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::{
    Server, collection, environment, err_code, files, folder, key_pos, kv, request, serve_ok, text,
    var, with_headers, workspace, yaml,
};
use sendrook_model::{
    Environment, EnvironmentSelection, Extra, Id, Item, LocalState, SnippetLang, Variable,
    WindowLocalState, WindowTab, WorkspaceEvent,
};
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, sleep, timeout};

/// Collection "Users" (var `tenant`) → folder "Auth" → request "R" (`X-Host: {{host}}`
/// to a localhost server); globals `base`; envs "Dev" (host=dev-one) and "Prod" (host=prod-one).
struct World {
    fx: common::Fx,
    server: Server,
    col: Id,
    fol: Id,
    req: Id,
    dev: Id,
    prod: Id,
}

async fn world() -> World {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-Host", "{{host}}")]);
    let req = r.id;
    let f = folder("Auth", vec![Item::Request(r)]);
    let fol = f.id;
    let mut c = collection("Users", vec![Item::Folder(f)]);
    c.variables = vec![var("tenant", "tenant-one")];
    let col = c.id;
    let mut ws = workspace(vec![c]);
    ws.variables = vec![var("base", "base-one")];
    let dev = environment("Dev", vec![var("host", "dev-one")]);
    let prod = environment("Prod", vec![var("host", "prod-one")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    World {
        fx: common::Fx::open(&ws).await,
        server,
        col,
        fol,
        req,
        dev: dev_id,
        prod: prod_id,
    }
}

/// Sends `R` with the default context (active env) and returns the `X-Host` it carried.
async fn sent_host(w: &World) -> Option<String> {
    w.fx.ok(w.req).await;
    w.server.last().header("x-host")
}

fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
}

/// A row with every optional field set, to pin the D1 key order.
fn full_row() -> Variable {
    Variable {
        key: "secret".into(),
        value: "s3".into(),
        enabled: false,
        prompt: true,
        secret: false,
        description: Some("note".into()),
        extra: Extra::new(),
    }
}

const FULL_ROW: &str =
    "- key: secret\n  value: s3\n  enabled: false\n  prompt: true\n  description: note\n";

fn local_file(root: &Path) -> std::path::PathBuf {
    root.join(".sendrook").join("local.yaml")
}

fn read_local(root: &Path) -> LocalState {
    sendrook_workspace::read_local(root).unwrap()
}

fn one_tab(request: Id) -> WindowLocalState {
    WindowLocalState {
        tabs: vec![WindowTab {
            tab_id: "t1".into(),
            request_id: request,
            pinned: false,
            extra: Default::default(),
        }],
        active_tab: Some("t1".into()),
        ..WindowLocalState::default()
    }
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

/// Replaces the only occurrence of `from` in the file at `path`.
fn edit_file(path: &Path, from: &str, to: &str) {
    let t = text(path);
    assert_eq!(t.matches(from).count(), 1, "{from:?} in {}", path.display());
    fs::write(path, t.replace(from, to)).unwrap();
}

fn env_named<'a>(list: &'a [Environment], name: &str) -> &'a Environment {
    list.iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} in {list:?}"))
}

// ------------------------------------------------------------- vars_revision

#[tokio::test]
async fn vars_revision_starts_at_zero_on_every_open_and_bumps_once_per_write() {
    let w = world().await;
    let e = &w.fx.engine;
    assert_eq!(e.environments().await.unwrap().revision, 0);

    let snap = e.create_environment("Stage".into(), 0).await.unwrap();
    assert_eq!(snap.revision, 1);
    let mut stage = env_named(&snap.environments, "Stage").clone();
    stage.variables = vec![var("host", "stage-one")];
    let snap = e.save_environment(stage.clone(), 1).await.unwrap();
    assert_eq!(snap.revision, 2);
    let snap = e.set_globals(vec![var("g", "1")], 2).await.unwrap();
    assert_eq!(snap.revision, 3);
    let cfg = e
        .set_item_config(
            w.col,
            vec![var("c", "1")],
            vec![kv("X-C", "1")],
            Default::default(),
            3,
        )
        .await
        .unwrap();
    assert_eq!(cfg.revision, 4);
    let cfg = e
        .set_item_config(
            w.fol,
            vec![var("f", "1")],
            vec![kv("X-F", "1")],
            Default::default(),
            4,
        )
        .await
        .unwrap();
    assert_eq!(cfg.revision, 5);
    let snap = e.delete_environment(stage.id, 5).await.unwrap().snapshot;
    assert_eq!(snap.revision, 6);
    assert_eq!(e.environments().await.unwrap().revision, 6);
    assert_eq!(e.item_config(w.col).await.unwrap().revision, 6);

    // Selecting is last-write-wins and does not bump.
    let snap = e.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(snap.revision, 6);
    let snap = e.select_environment(None).await.unwrap();
    assert_eq!(snap.revision, 6);

    // Reopening (same engine or a new one) starts again at 0.
    e.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(e.environments().await.unwrap().revision, 0);
    let other = common::engine();
    other.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(other.environments().await.unwrap().revision, 0);
}

// ------------------------------------------------------------- files written (D1)

/// AC-03.a: create → `environments/<slug>.env.yaml` with a new ULID id.
#[tokio::test]
async fn create_environment_writes_slug_file_with_a_new_ulid() {
    let w = world().await;
    let snap =
        w.fx.engine
            .create_environment("Stage".into(), 0)
            .await
            .unwrap();
    let stage = env_named(&snap.environments, "Stage").clone();
    assert!(is_ulid(&stage.id.to_string()), "{}", stage.id);
    assert_ne!(stage.id, w.dev);
    assert_ne!(stage.id, w.prod);
    assert!(stage.variables.is_empty());

    let file = w.fx.path("environments/stage.env.yaml");
    let t = text(&file);
    assert_eq!(yaml(&file)["id"], stage.id.to_string());
    assert_eq!(yaml(&file)["name"], "Stage");
    assert!(key_pos(&t, "id:") < key_pos(&t, "name:"), "{t}");
    assert!(key_pos(&t, "name:") < key_pos(&t, "variables:"), "{t}");
}

/// AC-03.b: save / delete env, `set_globals`, `set_item_config` write the D1 files.
#[tokio::test]
async fn writes_land_in_the_d1_files_with_rows_in_key_order() {
    let w = world().await;
    let e = &w.fx.engine;

    let mut dev = env_named(&e.environments().await.unwrap().environments, "Dev").clone();
    dev.variables = vec![var("host", "dev-two"), full_row()];
    e.save_environment(dev.clone(), 0).await.unwrap();
    assert_eq!(
        text(&w.fx.path("environments/dev.env.yaml")),
        format!(
            "id: {}\nname: Dev\nvariables:\n- key: host\n  value: dev-two\n{FULL_ROW}",
            w.dev
        )
    );

    let snap = e
        .set_globals(vec![var("base", "base-two"), full_row()], 1)
        .await
        .unwrap();
    assert_eq!(snap.globals, vec![var("base", "base-two"), full_row()]);
    let manifest = text(&w.fx.path("sendrook.yaml"));
    assert!(
        manifest.contains(&format!(
            "\nvariables:\n- key: base\n  value: base-two\n{FULL_ROW}"
        )),
        "{manifest}"
    );

    e.set_item_config(
        w.col,
        vec![var("tenant", "acme"), full_row()],
        vec![kv("X-Tenant", "acme-h")],
        Default::default(),
        2,
    )
    .await
    .unwrap();
    let c = text(&common::find_file(w.fx.root(), "_collection.yaml"));
    assert!(
        c.contains(&format!(
            "\nvariables:\n- key: tenant\n  value: acme\n{FULL_ROW}"
        )),
        "{c}"
    );
    assert!(
        c.contains("\nheaders:\n- key: X-Tenant\n  value: acme-h\n"),
        "{c}"
    );
    assert!(key_pos(&c, "variables:") < key_pos(&c, "headers:"), "{c}");

    e.set_item_config(
        w.fol,
        vec![var("scope", "s")],
        vec![kv("X-Trace", "t")],
        Default::default(),
        3,
    )
    .await
    .unwrap();
    let f = text(&common::find_file(w.fx.root(), "_folder.yaml"));
    assert!(
        f.contains("\nvariables:\n- key: scope\n  value: s\n"),
        "{f}"
    );
    assert!(
        f.contains("\nheaders:\n- key: X-Trace\n  value: t\n"),
        "{f}"
    );
    assert!(key_pos(&f, "variables:") < key_pos(&f, "headers:"), "{f}");

    let snap = e.delete_environment(w.dev, 4).await.unwrap().snapshot;
    assert!(!w.fx.path("environments/dev.env.yaml").exists());
    assert!(w.fx.path("environments/prod.env.yaml").is_file());
    assert!(snap.environments.iter().all(|x| x.id != w.dev));
}

#[tokio::test]
async fn every_write_with_a_stale_revision_fails_without_touching_files_or_revision() {
    let w = world().await;
    let e = &w.fx.engine;
    e.set_globals(vec![var("base", "base-two")], 0)
        .await
        .unwrap();
    let before = files(w.fx.root());
    let dev = env_named(&e.environments().await.unwrap().environments, "Dev").clone();
    let mut renamed = dev.clone();
    renamed.name = "Renamed".into();
    for stale in [0, 2, 99] {
        let codes = [
            err_code(e.create_environment("New".into(), stale).await),
            err_code(e.save_environment(renamed.clone(), stale).await),
            err_code(e.delete_environment(dev.id, stale).await),
            err_code(e.set_globals(vec![var("x", "1")], stale).await),
            err_code(
                e.set_item_config(
                    w.col,
                    vec![var("x", "1")],
                    vec![],
                    Default::default(),
                    stale,
                )
                .await,
            ),
            err_code(
                e.set_item_config(w.fol, vec![], vec![kv("X", "1")], Default::default(), stale)
                    .await,
            ),
        ];
        for code in codes {
            assert_eq!(code, "vars.stale_revision", "expected {stale}");
        }
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(e.environments().await.unwrap().revision, 1);
}

// ------------------------------------------------------------- names

#[tokio::test]
async fn env_names_are_unique_case_insensitively_and_not_blank() {
    let w = world().await;
    let e = &w.fx.engine;
    let before = files(w.fx.root());
    for dup in ["dev", "DEV", "Prod", "pROD"] {
        assert_eq!(
            err_code(e.create_environment(dup.into(), 0).await),
            "env.duplicate_name",
            "{dup}"
        );
    }
    for blank in ["", " ", "\t  "] {
        assert_eq!(
            err_code(e.create_environment(blank.into(), 0).await),
            "env.invalid_name",
            "{blank:?}"
        );
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(e.environments().await.unwrap().revision, 0);
}

#[tokio::test]
async fn renaming_an_env_moves_its_file_and_keeps_its_id() {
    let w = world().await;
    let e = &w.fx.engine;
    let mut dev = env_named(&e.environments().await.unwrap().environments, "Dev").clone();
    dev.name = "Staging".into();
    let snap = e.save_environment(dev, 0).await.unwrap();
    let staging = env_named(&snap.environments, "Staging");
    assert_eq!(staging.id, w.dev);
    assert!(snap.environments.iter().all(|x| x.name != "Dev"));
    assert!(!w.fx.path("environments/dev.env.yaml").exists());
    let file = w.fx.path("environments/staging.env.yaml");
    assert_eq!(yaml(&file)["id"], w.dev.to_string());
    assert_eq!(yaml(&file)["name"], "Staging");
}

// ------------------------------------------------------------- snapshot shape

#[tokio::test]
async fn snapshot_sorts_envs_by_lowercase_name_then_id_and_reflects_globals() {
    let mut ws = workspace(vec![]);
    ws.variables = vec![var("base", "base-one")];
    ws.environments = vec![
        environment("gamma", vec![]),
        environment("Same", vec![]),
        environment("Beta", vec![]),
        environment("same", vec![]),
        environment("alpha", vec![]),
        environment("Zulu", vec![]),
    ];
    let mut expected: Vec<(String, Id)> = ws
        .environments
        .iter()
        .map(|e| (e.name.to_lowercase(), e.id))
        .collect();
    expected.sort();
    let fx = common::Fx::open(&ws).await;

    let snap = fx.engine.environments().await.unwrap();
    let got: Vec<(String, Id)> = snap
        .environments
        .iter()
        .map(|e| (e.name.to_lowercase(), e.id))
        .collect();
    assert_eq!(got, expected);
    assert_eq!(snap.globals.len(), 1);
    assert_eq!(snap.globals[0].value, "base-one");
    assert_eq!(snap.active, None);

    // A new env lands in sorted position too.
    let snap = fx
        .engine
        .create_environment("Delta".into(), 0)
        .await
        .unwrap();
    let names: Vec<String> = snap
        .environments
        .iter()
        .map(|e| e.name.to_lowercase())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    assert!(names.contains(&"delta".to_string()));
}

#[tokio::test]
async fn dangling_active_env_reads_as_none() {
    let w = world().await;
    let local = LocalState {
        file_change: None,
        reload_on_change: true,
        active_env: Some(Id::new()),
        ..LocalState::default()
    };
    sendrook_workspace::write_local(w.fx.root(), &local).unwrap();
    let engine = common::engine();
    engine.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, None);
}

#[tokio::test]
async fn item_config_reads_container_variables_and_headers() {
    let w = world().await;
    let e = &w.fx.engine;
    let cfg = e.item_config(w.col).await.unwrap();
    assert_eq!(cfg.id, w.col);
    assert_eq!(cfg.variables.len(), 1);
    assert_eq!(cfg.variables[0].value, "tenant-one");
    assert!(cfg.headers.is_empty());
    assert_eq!(cfg.revision, 0);

    let set = e
        .set_item_config(
            w.fol,
            vec![var("scope", "s")],
            vec![kv("X-Trace", "t")],
            Default::default(),
            0,
        )
        .await
        .unwrap();
    assert_eq!(set.id, w.fol);
    let got = e.item_config(w.fol).await.unwrap();
    assert_eq!(got.variables[0].key, "scope");
    assert_eq!(got.headers[0].key, "X-Trace");
    assert_eq!(got.revision, 1);
    assert_eq!(got, set);
}

// ------------------------------------------------------------- select / local.yaml

#[tokio::test]
async fn select_environment_writes_active_env_and_keeps_windows() {
    let w = world().await;
    let e = &w.fx.engine;
    e.set_window_local("main", one_tab(w.req)).await.unwrap();
    e.set_window_local("w2", one_tab(w.req)).await.unwrap();

    let snap = e.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(snap.active, Some(w.dev));
    assert_eq!(e.environments().await.unwrap().active, Some(w.dev));
    let local = read_local(w.fx.root());
    assert_eq!(local.active_env, Some(w.dev));
    assert_eq!(local.windows.len(), 2);
    assert_eq!(e.window_local("main").await.unwrap(), one_tab(w.req));
    assert_eq!(e.window_local("w2").await.unwrap(), one_tab(w.req));
    // AC-03.d: the next send uses Dev without reopening.
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-one"));

    let snap = e.select_environment(Some(w.prod)).await.unwrap();
    assert_eq!(snap.active, Some(w.prod));
    assert_eq!(read_local(w.fx.root()).active_env, Some(w.prod));
    assert_eq!(sent_host(&w).await.as_deref(), Some("prod-one"));

    let snap = e.select_environment(None).await.unwrap();
    assert_eq!(snap.active, None);
    let local = read_local(w.fx.root());
    assert_eq!(local.active_env, None);
    assert_eq!(local.windows.len(), 2);
    let host = sent_host(&w).await;
    assert_ne!(host.as_deref(), Some("dev-one"));
    assert_ne!(host.as_deref(), Some("prod-one"));
}

#[tokio::test]
async fn select_unknown_env_is_not_found() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(
        err_code(e.select_environment(Some(Id::new())).await),
        "env.not_found"
    );
}

/// AC-01.i (engine): a window's `set_window_local` keeps the workspace `active_env`.
#[tokio::test]
async fn set_window_local_keeps_active_env() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    e.set_window_local("main", one_tab(w.req)).await.unwrap();
    e.set_window_local("w2", one_tab(w.req)).await.unwrap();
    e.remove_window_local("w2").await.unwrap();

    assert_eq!(
        yaml(&local_file(w.fx.root()))["active_env"],
        w.dev.to_string()
    );
    assert_eq!(read_local(w.fx.root()).active_env, Some(w.dev));
    assert_eq!(e.environments().await.unwrap().active, Some(w.dev));
}

#[tokio::test]
async fn deleting_the_active_env_clears_active_env_in_local_yaml() {
    let w = world().await;
    let e = &w.fx.engine;
    e.set_window_local("main", one_tab(w.req)).await.unwrap();
    e.select_environment(Some(w.dev)).await.unwrap();
    let snap = e.delete_environment(w.dev, 0).await.unwrap().snapshot;
    assert_eq!(snap.active, None);
    let local = read_local(w.fx.root());
    assert_eq!(local.active_env, None);
}

// ------------------------------------------------------------- events

#[tokio::test]
async fn every_write_and_selection_publishes_active_env_and_vars_revision() {
    let w = world().await;
    let e = &w.fx.engine;
    let mut rx = e.subscribe();

    e.select_environment(Some(w.dev)).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.active_env == Some(w.dev)).await;
    assert_eq!(ev.vars_revision, 0);

    let snap = e.create_environment("Stage".into(), 0).await.unwrap();
    let stage = env_named(&snap.environments, "Stage").clone();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 1).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.save_environment(stage.clone(), 1).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 2).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.set_globals(vec![], 2).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 3).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.set_item_config(w.col, vec![], vec![], Default::default(), 3)
        .await
        .unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 4).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.set_item_config(w.fol, vec![], vec![], Default::default(), 4)
        .await
        .unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 5).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.delete_environment(stage.id, 5).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 6).await;
    assert_eq!(ev.active_env, Some(w.dev));

    e.select_environment(None).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.active_env.is_none()).await;
    assert_eq!(ev.vars_revision, 6);

    e.select_environment(Some(w.prod)).await.unwrap();
    e.delete_environment(w.prod, 6).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 7).await;
    assert_eq!(ev.active_env, None);
}

/// Each write's event carries the workspace root (so the app can route it to that
/// workspace's windows), the write's new `vars_revision` and the current `active_env`.
#[tokio::test(flavor = "multi_thread")]
async fn each_write_publishes_an_event_with_the_workspace_root() {
    let w = world().await;
    let e = &w.fx.engine;
    let root = fs::canonicalize(w.fx.root()).unwrap();
    e.select_environment(Some(w.dev)).await.unwrap();
    let mut rx = e.subscribe();

    let check = |ev: WorkspaceEvent| {
        assert_eq!(fs::canonicalize(&ev.tree.root).unwrap(), root);
        assert_eq!(ev.active_env, Some(w.dev));
    };
    let snap = e.create_environment("Stage".into(), 0).await.unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 1).await);
    let stage = env_named(&snap.environments, "Stage").clone();
    e.save_environment(stage.clone(), 1).await.unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 2).await);
    e.set_globals(vec![var("g", "x")], 2).await.unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 3).await);
    e.set_item_config(w.col, vec![var("c", "x")], vec![], Default::default(), 3)
        .await
        .unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 4).await);
    e.set_item_config(w.fol, vec![], vec![kv("X-F", "x")], Default::default(), 4)
        .await
        .unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 5).await);
    e.delete_environment(stage.id, 5).await.unwrap();
    check(event_where(&mut rx, 5, |x| x.vars_revision == 6).await);
}

// ------------------------------------------------------------- watcher reload

#[tokio::test(flavor = "multi_thread")]
async fn external_env_manifest_and_meta_edits_reload_bump_revision_and_publish() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    let mut rx = e.subscribe();
    sleep(Duration::from_millis(300)).await;

    // Environment file.
    edit_file(
        &w.fx.path("environments/dev.env.yaml"),
        "dev-one",
        "dev-two",
    );
    let ev = event_where(&mut rx, 10, |x| x.vars_revision > 0).await;
    assert_eq!(ev.active_env, Some(w.dev));
    let snap = e.environments().await.unwrap();
    assert!(snap.revision > 0);
    assert_eq!(snap.revision, ev.vars_revision);
    assert_eq!(
        env_named(&snap.environments, "Dev").variables[0].value,
        "dev-two"
    );
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-two"));
    let rev = snap.revision;

    // Manifest (globals).
    edit_file(&w.fx.path("sendrook.yaml"), "base-one", "base-two");
    let ev = event_where(&mut rx, 10, |x| x.vars_revision > rev).await;
    assert_eq!(ev.active_env, Some(w.dev));
    let snap = e.environments().await.unwrap();
    assert_eq!(snap.globals[0].value, "base-two");
    let rev = snap.revision;

    // Container meta.
    edit_file(
        &common::find_file(w.fx.root(), "_collection.yaml"),
        "tenant-one",
        "tenant-two",
    );
    let ev = event_where(&mut rx, 10, |x| x.vars_revision > rev).await;
    assert_eq!(ev.active_env, Some(w.dev));
    let cfg = e.item_config(w.col).await.unwrap();
    assert_eq!(cfg.variables[0].value, "tenant-two");
    assert!(cfg.revision > rev);
    let rev = cfg.revision;

    // A new env file dropped in from outside.
    let extra = Id::new();
    fs::write(
        w.fx.path("environments/qa.env.yaml"),
        format!("id: {extra}\nname: QA\nvariables:\n- key: host\n  value: qa\n"),
    )
    .unwrap();
    event_where(&mut rx, 10, |x| x.vars_revision > rev).await;
    let snap = e.environments().await.unwrap();
    assert_eq!(env_named(&snap.environments, "QA").id, extra);
    assert!(snap.revision > rev);

    // The reloaded revision is the one writes must quote.
    let rev = snap.revision;
    assert_eq!(
        err_code(e.set_globals(vec![], rev - 1).await),
        "vars.stale_revision"
    );
    assert_eq!(e.set_globals(vec![], rev).await.unwrap().revision, rev + 1);
}

// ------------------------------------------------------------- read-only (AC-01.g / AC-03.h)

#[tokio::test]
async fn format_too_new_workspace_is_read_only_for_every_var_and_env_write() {
    let w = world().await;
    let manifest = w.fx.path("sendrook.yaml");
    let t: String = text(&manifest)
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!(
                    "format_version: {}",
                    sendrook_model::CURRENT_FORMAT_VERSION + 1
                )
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&manifest, format!("{t}\n")).unwrap();

    let engine = common::engine();
    let opened = engine.open_workspace(w.fx.root()).await.unwrap();
    assert!(!opened.warnings.is_empty());
    assert!(opened.tree.read_only);
    let before = files(w.fx.root());
    let snap = engine.environments().await.unwrap();
    let rev = snap.revision;
    let dev = env_named(&snap.environments, "Dev").clone();
    let mut renamed = dev.clone();
    renamed.name = "Other".into();
    let mut edited = dev.clone();
    edited.variables = vec![var("host", "x")];
    let codes = [
        err_code(engine.create_environment("New".into(), rev).await),
        err_code(engine.save_environment(renamed, rev).await),
        err_code(engine.save_environment(edited, rev).await),
        err_code(engine.delete_environment(dev.id, rev).await),
        err_code(engine.set_globals(vec![var("g", "1")], rev).await),
        err_code(
            engine
                .set_item_config(
                    w.col,
                    vec![var("c", "1")],
                    vec![kv("X", "1")],
                    Default::default(),
                    rev,
                )
                .await,
        ),
        err_code(
            engine
                .set_item_config(w.fol, vec![var("f", "1")], vec![], Default::default(), rev)
                .await,
        ),
    ];
    for code in codes {
        assert_eq!(code, "workspace.read_only");
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(engine.environments().await.unwrap().revision, rev);
}

// ------------------------------------------------------------- ship-stage edges (AC-03)

/// AC-03.a/.c (edge): renaming onto a taken name (case-insensitive, padded) or a blank
/// name is refused without writing; keeping the own name with another case is allowed.
#[tokio::test]
async fn ac03_a_save_environment_rejects_taken_or_blank_names_without_writes() {
    let w = world().await;
    let e = &w.fx.engine;
    let before = files(w.fx.root());
    let dev = env_named(&e.environments().await.unwrap().environments, "Dev").clone();
    for (name, code) in [
        ("prod", "env.duplicate_name"),
        (" PROD ", "env.duplicate_name"),
        ("", "env.invalid_name"),
        ("   ", "env.invalid_name"),
    ] {
        let mut renamed = dev.clone();
        renamed.name = name.into();
        assert_eq!(
            err_code(e.save_environment(renamed, 0).await),
            code,
            "{name:?}"
        );
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(e.environments().await.unwrap().revision, 0);

    let mut own = dev.clone();
    own.name = "DEV".into();
    let snap = e.save_environment(own, 0).await.unwrap();
    assert_eq!(snap.revision, 1);
    assert_eq!(env_named(&snap.environments, "DEV").id, w.dev);
}

/// AC-03.b/.h (edge): writes aimed at an unknown env or a non-container id fail
/// without writing or bumping.
#[tokio::test]
async fn ac03_b_writes_to_unknown_targets_fail_without_writes() {
    let w = world().await;
    let e = &w.fx.engine;
    let before = files(w.fx.root());
    let ghost = environment("Ghost", vec![var("host", "g")]);
    assert_eq!(
        err_code(e.save_environment(ghost.clone(), 0).await),
        "env.not_found"
    );
    assert_eq!(
        err_code(e.delete_environment(ghost.id, 0).await),
        "env.not_found"
    );
    for id in [w.req, Id::new()] {
        assert_eq!(
            err_code(
                e.set_item_config(id, vec![var("x", "1")], vec![], Default::default(), 0)
                    .await
            ),
            "engine.not_found"
        );
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(e.environments().await.unwrap().revision, 0);
}

/// AC-03.c: a write quoting the revision read before an outside edit is stale even
/// when the watcher has not delivered yet — the outside content is not clobbered.
#[tokio::test]
async fn ac03_c_write_quoting_a_revision_read_before_an_outside_edit_is_stale() {
    let w = world().await;
    let e = &w.fx.engine;
    let rev = e.environments().await.unwrap().revision;
    edit_file(&w.fx.path("sendrook.yaml"), "base-one", "base-outside");
    let before = files(w.fx.root());
    assert_eq!(
        err_code(e.set_globals(vec![var("base", "mine")], rev).await),
        "vars.stale_revision"
    );
    assert_eq!(files(w.fx.root()), before);
    let snap = e.environments().await.unwrap();
    assert!(snap.revision > rev);
    assert_eq!(snap.globals[0].value, "base-outside");
}

/// AC-03.d: the selection persists in `local.yaml`, a fresh engine applies it on its
/// first send; deselecting drops the `active_env` key.
#[tokio::test]
async fn ac03_d_selection_survives_reopen_and_deselect_drops_the_key() {
    let w = world().await;
    w.fx.engine.select_environment(Some(w.dev)).await.unwrap();
    assert!(
        text(&local_file(w.fx.root())).contains(&format!("active_env: {}", w.dev)),
        "{}",
        text(&local_file(w.fx.root()))
    );

    let fresh = common::engine();
    fresh.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(fresh.environments().await.unwrap().active, Some(w.dev));
    fresh
        .execute(
            w.req,
            Default::default(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(w.server.last().header("x-host").as_deref(), Some("dev-one"));

    fresh.select_environment(None).await.unwrap();
    let t = text(&local_file(w.fx.root()));
    assert!(!t.contains("active_env"), "{t}");
}

/// AC-03.f: deleting the selected env publishes `active_env: None` and the next
/// send resolves without it (`{{host}}` stays literal).
#[tokio::test]
async fn ac03_f_deleting_the_active_env_publishes_none_and_next_send_has_no_env() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-one"));
    let mut rx = e.subscribe();
    e.delete_environment(w.dev, 0).await.unwrap();
    let ev = event_where(&mut rx, 5, |x| x.vars_revision == 1).await;
    assert_eq!(ev.active_env, None);
    assert_eq!(e.environments().await.unwrap().active, None);
    assert_eq!(sent_host(&w).await.as_deref(), Some("{{host}}"));
}

/// AC-03.f/.g (edge): the active env's file removed from outside → reload, event with
/// `active_env: None`, next send has no env.
#[tokio::test(flavor = "multi_thread")]
async fn ac03_g_active_env_file_removed_outside_reads_as_none() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    let mut rx = e.subscribe();
    sleep(Duration::from_millis(300)).await;
    fs::remove_file(w.fx.path("environments/dev.env.yaml")).unwrap();
    let ev = event_where(&mut rx, 10, |x| x.vars_revision > 0).await;
    assert_eq!(ev.active_env, None);
    let snap = e.environments().await.unwrap();
    assert_eq!(snap.active, None);
    assert!(snap.environments.iter().all(|x| x.id != w.dev));
    assert_eq!(sent_host(&w).await.as_deref(), Some("{{host}}"));
}

/// An unparsable `.sendrook/local.yaml` means no active environment: send, previews
/// and `variable_context` keep working instead of failing with `workspace.parse`.
#[tokio::test]
async fn unparsable_local_yaml_reads_as_no_active_env_for_send_preview_and_context() {
    let w = world().await;
    let e = &w.fx.engine;
    e.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(sent_host(&w).await.as_deref(), Some("dev-one"));
    fs::write(local_file(w.fx.dir.path()), "active_env: [unclosed\n").unwrap();
    assert_eq!(sent_host(&w).await.as_deref(), Some("{{host}}"));
    e.export_snippet(w.req, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap();
    e.auto_headers(w.req).await.unwrap();
    e.variable_context(w.req).await.unwrap();
}
