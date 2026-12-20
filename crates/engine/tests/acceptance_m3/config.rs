//! AC-03: environment / globals / container config ops through the engine
//! (atomic commit, `vars_revision` CAS, events, active env, watcher reload).

use std::fs;
use std::time::Duration;

use sendrook_model::{Id, Item, LocalState, WorkspaceEvent};
use tokio::sync::broadcast::Receiver;

use crate::m3::common::{
    Fx, collection, environment, err_code, files, find_file, folder, kv, request, serve_ok, text,
    var, with_headers, workspace, yaml,
};

/// Collection "Users" → folder "Auth" → request "R" (`X-Host: {{host}}`), env "Dev" host=dev.
struct World {
    fx: Fx,
    server: crate::m3::common::Server,
    req: Id,
    col: Id,
    fol: Id,
    dev: Id,
}

async fn world() -> World {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-Host", "{{host}}")]);
    let req = r.id;
    let f = folder("Auth", vec![Item::Request(r)]);
    let fol = f.id;
    let c = collection("Users", vec![Item::Folder(f)]);
    let col = c.id;
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var("host", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    World {
        fx,
        server,
        req,
        col,
        fol,
        dev: dev_id,
    }
}

/// First event matching `pred` within `secs`.
async fn event_where(
    rx: &mut Receiver<WorkspaceEvent>,
    secs: u64,
    pred: impl Fn(&WorkspaceEvent) -> bool,
) -> WorkspaceEvent {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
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

fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
}

#[tokio::test]
async fn ac03_a_create_environment_new_ulid_file_and_revision() {
    let w = world().await;
    let r = w.fx.revision().await;
    let snap =
        w.fx.engine
            .create_environment("Prod".into(), r)
            .await
            .unwrap();
    let prod = snap
        .environments
        .iter()
        .find(|e| e.name == "Prod")
        .expect("Prod in snapshot");
    assert!(is_ulid(&prod.id.to_string()), "{}", prod.id);
    assert_ne!(prod.id, w.dev);
    assert!(w.fx.path("environments/prod.env.yaml").is_file());
    assert_eq!(snap.revision, r + 1);

    let r = snap.revision;
    assert_eq!(
        err_code(w.fx.engine.create_environment("pROD".into(), r).await),
        "env.duplicate_name"
    );
    for blank in ["", "   "] {
        assert_eq!(
            err_code(w.fx.engine.create_environment(blank.into(), r).await),
            "env.invalid_name",
            "{blank:?}"
        );
    }
    assert_eq!(w.fx.revision().await, r, "failed creates do not bump");
}

#[tokio::test]
async fn ac03_b_save_delete_globals_and_container_config_write_files() {
    let w = world().await;
    let mut rev = w.fx.revision().await;

    let mut dev = w.fx.engine.environments().await.unwrap().environments[0].clone();
    dev.name = "Develop".into();
    dev.variables = vec![var("host", "devhost"), var("k", "v")];
    let snap =
        w.fx.engine
            .save_environment(dev.clone(), rev)
            .await
            .unwrap();
    assert_eq!(snap.revision, rev + 1);
    rev = snap.revision;
    let file = w.fx.path("environments/develop.env.yaml");
    assert_eq!(yaml(&file)["name"], "Develop");
    assert_eq!(yaml(&file)["variables"][1]["key"], "k");

    let snap =
        w.fx.engine
            .set_globals(vec![var("base", "http://h")], rev)
            .await
            .unwrap();
    assert_eq!(snap.revision, rev + 1);
    assert_eq!(snap.globals[0].key, "base");
    rev = snap.revision;
    assert_eq!(
        yaml(&w.fx.path("sendrook.yaml"))["variables"][0]["value"],
        "http://h"
    );

    let cfg =
        w.fx.engine
            .set_item_config(
                w.col,
                vec![var("tenant", "acme")],
                vec![kv("X-Tenant", "{{tenant}}")],
                Default::default(),
                rev,
            )
            .await
            .unwrap();
    assert_eq!(cfg.revision, rev + 1);
    rev = cfg.revision;
    let c = yaml(&find_file(w.fx.root(), "_collection.yaml"));
    assert_eq!(c["variables"][0]["key"], "tenant");
    assert_eq!(c["headers"][0]["key"], "X-Tenant");

    let cfg =
        w.fx.engine
            .set_item_config(
                w.fol,
                vec![var("scope", "s")],
                vec![kv("X-Trace", "t")],
                Default::default(),
                rev,
            )
            .await
            .unwrap();
    assert_eq!(cfg.revision, rev + 1);
    rev = cfg.revision;
    let f = yaml(&find_file(w.fx.root(), "_folder.yaml"));
    assert_eq!(f["variables"][0]["key"], "scope");
    assert_eq!(f["headers"][0]["value"], "t");
    let got = w.fx.engine.item_config(w.fol).await.unwrap();
    assert_eq!(got.id, w.fol);
    assert_eq!(got.variables[0].key, "scope");
    assert_eq!(got.headers[0].key, "X-Trace");

    let snap =
        w.fx.engine
            .delete_environment(dev.id, rev)
            .await
            .unwrap()
            .snapshot;
    assert_eq!(snap.revision, rev + 1);
    assert!(!file.exists());
    assert!(snap.environments.iter().all(|e| e.id != dev.id));
}

#[tokio::test]
async fn ac03_c_stale_revision_rejected_without_touching_files() {
    let w = world().await;
    let rev = w.fx.revision().await;
    let stale = rev + 7;
    let before = files(w.fx.root());
    let dev = w.fx.engine.environments().await.unwrap().environments[0].clone();
    let mut renamed = dev.clone();
    renamed.name = "Other".into();
    let codes = [
        err_code(w.fx.engine.create_environment("New".into(), stale).await),
        err_code(w.fx.engine.save_environment(renamed, stale).await),
        err_code(w.fx.engine.delete_environment(dev.id, stale).await),
        err_code(w.fx.engine.set_globals(vec![var("x", "1")], stale).await),
        err_code(
            w.fx.engine
                .set_item_config(
                    w.col,
                    vec![var("x", "1")],
                    vec![],
                    Default::default(),
                    stale,
                )
                .await,
        ),
    ];
    for code in codes {
        assert_eq!(code, "vars.stale_revision");
    }
    assert_eq!(files(w.fx.root()), before);
    assert_eq!(w.fx.revision().await, rev);
}

#[tokio::test]
async fn ac03_d_select_environment_persists_and_applies_to_next_send() {
    let w = world().await;
    let snap = w.fx.engine.select_environment(Some(w.dev)).await.unwrap();
    assert_eq!(snap.active, Some(w.dev));
    let local = w.fx.path(".sendrook/local.yaml");
    assert_eq!(yaml(&local)["active_env"], w.dev.to_string());
    w.fx.ok(w.req).await;
    assert_eq!(w.server.last().header("x-host").as_deref(), Some("dev"));

    let snap = w.fx.engine.select_environment(None).await.unwrap();
    assert_eq!(snap.active, None);
    assert!(yaml(&local)["active_env"].is_null(), "{}", text(&local));
    w.fx.ok(w.req).await;
    assert_eq!(
        w.server.last().header("x-host").as_deref(),
        Some("{{host}}")
    );
}

#[tokio::test]
async fn ac03_e_writes_and_selection_publish_workspace_events() {
    let w = world().await;
    let mut rx = w.fx.engine.subscribe();
    w.fx.engine.select_environment(Some(w.dev)).await.unwrap();
    let e = event_where(&mut rx, 5, |e| e.active_env == Some(w.dev)).await;
    let rev_before = e.vars_revision;
    assert_eq!(rev_before, w.fx.revision().await, "selecting does not bump");

    let snap =
        w.fx.engine
            .set_globals(vec![var("a", "1")], w.fx.revision().await)
            .await
            .unwrap();
    let e = event_where(&mut rx, 5, |e| e.vars_revision == snap.revision).await;
    assert_eq!(e.active_env, Some(w.dev));

    let cfg =
        w.fx.engine
            .set_item_config(
                w.col,
                vec![var("b", "2")],
                vec![],
                Default::default(),
                snap.revision,
            )
            .await
            .unwrap();
    event_where(&mut rx, 5, |e| e.vars_revision == cfg.revision).await;
}

#[tokio::test]
async fn ac03_f_deleting_active_env_clears_it_and_dangling_active_is_none() {
    let w = world().await;
    w.fx.select(w.dev).await;
    let mut rx = w.fx.engine.subscribe();
    let snap =
        w.fx.engine
            .delete_environment(w.dev, w.fx.revision().await)
            .await
            .unwrap()
            .snapshot;
    assert_eq!(snap.active, None);
    let e = event_where(&mut rx, 5, |e| e.vars_revision == snap.revision).await;
    assert_eq!(e.active_env, None);
    assert!(yaml(&w.fx.path(".sendrook/local.yaml"))["active_env"].is_null());

    // Reopen with `active_env` pointing at an env that does not exist.
    let state = LocalState {
        file_change: None,
        reload_on_change: true,
        active_env: Some(Id::new()),
        ..LocalState::default()
    };
    sendrook_workspace::write_local(w.fx.root(), &state).unwrap();
    let engine = crate::m3::common::engine();
    engine.open_workspace(w.fx.root()).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, None);
}

#[tokio::test]
async fn ac03_g_external_env_edit_reloads_bumps_revision_and_is_used() {
    let w = world().await;
    w.fx.select(w.dev).await;
    let rev = w.fx.revision().await;
    let mut rx = w.fx.engine.subscribe();
    let file = w.fx.path("environments/dev.env.yaml");
    let edited = text(&file).replace("value: dev", "value: external");
    assert_ne!(edited, text(&file), "fixture holds `value: dev`");
    fs::write(&file, edited).unwrap();

    let e = event_where(&mut rx, 10, |e| e.vars_revision > rev).await;
    assert!(e.vars_revision > rev);
    assert!(w.fx.revision().await > rev);
    w.fx.ok(w.req).await;
    assert_eq!(
        w.server.last().header("x-host").as_deref(),
        Some("external")
    );
}

#[tokio::test]
async fn ac03_h_unknown_env_and_read_only_workspace_errors() {
    let w = world().await;
    assert_eq!(
        err_code(w.fx.engine.select_environment(Some(Id::new())).await),
        "env.not_found"
    );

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
    let engine = crate::m3::common::engine();
    engine.open_workspace(w.fx.root()).await.unwrap();
    let before = files(w.fx.root());
    let snap = engine.environments().await.unwrap();
    let rev = snap.revision;
    let dev = snap.environments[0].clone();
    for code in [
        err_code(engine.create_environment("New".into(), rev).await),
        err_code(engine.save_environment(dev.clone(), rev).await),
        err_code(engine.delete_environment(dev.id, rev).await),
        err_code(engine.set_globals(vec![], rev).await),
        err_code(
            engine
                .set_item_config(w.col, vec![], vec![], Default::default(), rev)
                .await,
        ),
    ] {
        assert_eq!(code, "workspace.read_only");
    }
    assert_eq!(files(w.fx.root()), before);
}
