//! Saved load tests and monitors kept in user settings, through the public engine API.
//!
//! Clause map:
//! - AC-05.a: a saved load test belongs to the saving workspace only
//! - AC-05.c: a saved monitor is listed for its workspace; mute writes `mute_until_ms`
//! - AC-05.d: blank name, broken schedule, bad spec are refused; `settings.json` unchanged
//! - AC-05.e: delete / mute of an unknown id → `saved.not_found {id}`
//! - AC-05.g: same id saved again replaces in place; delete empties; the file follows
//! - entries are kept per workspace id and root: a copy of `W` at another root lists
//!   none of them, and its save / delete / mute of their ids leave them untouched
//! - once their root is gone from disk, `W` opened at its new root lists, mutes, saves
//!   (moving them to the new root) and deletes them

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Id, LoadSpec, Monitor, RunTarget, SavedLoadTest, Schedule, UserSettings, WorkspaceTemplate,
};
use sendrook_monitor::MonitorEngine;
use tempfile::TempDir;

/// An engine with workspace `name` open, over the shared settings.
struct Ws {
    engine: Engine,
    id: Id,
    root: String,
}

/// Two workspaces `W` and `X` whose engines share the settings file `file`.
struct Fx {
    tmp: TempDir,
    file: PathBuf,
    w: Ws,
    x: Ws,
}

async fn open(shared: &Arc<EngineShared>, parent: &Path, name: &str) -> Ws {
    let engine = Engine::with_shared(shared.clone());
    let dir = parent.join(name);
    let snap = engine
        .create_workspace(&dir, name, WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let id = sendrook_workspace::open(&dir).unwrap().workspace.id;
    let root = snap.tree.root;
    Ws { engine, id, root }
}

async fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.json");
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(file.clone()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let w = open(&shared, tmp.path(), "W").await;
    let x = open(&shared, tmp.path(), "X").await;
    Fx { tmp, file, w, x }
}

impl Fx {
    fn on_disk(&self) -> UserSettings {
        serde_json::from_slice(&fs::read(&self.file).unwrap()).unwrap()
    }

    /// `W` copied to another root (same workspace id) and opened over the same settings.
    async fn copy_of_w(&self) -> Ws {
        let dir = self.tmp.path().join("W copy");
        fs::create_dir(&dir).unwrap();
        let yaml = Path::new(&self.w.root).join("sendrook.yaml");
        fs::copy(yaml, dir.join("sendrook.yaml")).unwrap();
        let engine = Engine::with_shared(self.w.engine.shared().clone());
        let snap = engine.open_workspace(&dir).await.unwrap();
        let id = sendrook_workspace::open(&dir).unwrap().workspace.id;
        let root = snap.tree.root;
        Ws { engine, id, root }
    }

    /// `W` renamed on disk and opened at its new root over the same settings.
    async fn moved_w(&self) -> Ws {
        let dir = self.tmp.path().join("W moved");
        fs::rename(&self.w.root, &dir).unwrap();
        let engine = Engine::with_shared(self.w.engine.shared().clone());
        let snap = engine.open_workspace(&dir).await.unwrap();
        let id = sendrook_workspace::open(&dir).unwrap().workspace.id;
        let root = snap.tree.root;
        Ws { engine, id, root }
    }
}

/// `name`, filed under another workspace, which saving replaces with the engine's.
fn load_test(name: &str, vus: &str) -> SavedLoadTest {
    SavedLoadTest {
        id: Id::new(),
        workspace_id: Id::new(),
        root: "/elsewhere".into(),
        name: name.into(),
        target: RunTarget::Workspace,
        target_path: String::new(),
        spec: LoadSpec {
            vus: vus.into(),
            rps: String::new(),
            duration: "30s".into(),
            ramp_up: "0".into(),
            environment: None,
        },
    }
}

fn monitor(name: &str, schedule: Schedule) -> Monitor {
    Monitor {
        id: Id::new(),
        workspace_id: Id::new(),
        root: "/elsewhere".into(),
        name: name.into(),
        target: RunTarget::Workspace,
        target_path: String::new(),
        environment: None,
        schedule,
        notify: true,
        enabled: true,
        mute_until_ms: None,
    }
}

fn every(minutes: u32) -> Schedule {
    Schedule::Interval { minutes }
}

fn in_ws<T: Clone>(t: &T, ws: &Ws, set: fn(&mut T, Id, String)) -> T {
    let mut t = t.clone();
    set(&mut t, ws.id, ws.root.clone());
    t
}

fn lt_in(t: &SavedLoadTest, ws: &Ws) -> SavedLoadTest {
    in_ws(t, ws, |t, id, root| (t.workspace_id, t.root) = (id, root))
}

fn mon_in(m: &Monitor, ws: &Ws) -> Monitor {
    in_ws(m, ws, |m, id, root| (m.workspace_id, m.root) = (id, root))
}

fn assert_code(r: Result<impl std::fmt::Debug, EngineError>, code: &str) -> EngineError {
    let e = r.expect_err(code);
    assert_eq!(e.code(), code, "{e:?}");
    e
}

#[tokio::test]
async fn ac05_a_saved_load_test_belongs_to_its_workspace() {
    let f = fx().await;
    let spike = load_test("spike", "5");
    let saved = f.w.engine.save_load_test(spike.clone()).await.unwrap();
    assert_eq!(saved, lt_in(&spike, &f.w));
    assert_eq!(f.w.engine.load_tests(), vec![lt_in(&spike, &f.w)]);
    assert_eq!(f.x.engine.load_tests(), vec![]);
}

#[tokio::test]
async fn ac05_g_same_id_replaces_in_place_and_delete_empties() {
    let f = fx().await;
    let spike = load_test("spike", "5");
    f.w.engine.save_load_test(spike.clone()).await.unwrap();
    assert_eq!(f.on_disk().load_tests, vec![lt_in(&spike, &f.w)]);

    let renamed = SavedLoadTest {
        name: "spike 2".into(),
        ..spike.clone()
    };
    f.w.engine.save_load_test(renamed.clone()).await.unwrap();
    assert_eq!(f.w.engine.load_tests(), vec![lt_in(&renamed, &f.w)]);
    assert_eq!(f.on_disk().load_tests, vec![lt_in(&renamed, &f.w)]);

    f.w.engine.delete_load_test(spike.id).await.unwrap();
    assert_eq!(f.w.engine.load_tests(), vec![]);
    assert_eq!(f.on_disk().load_tests, vec![]);
}

#[tokio::test]
async fn ac05_c_saved_monitor_is_listed_and_mute_is_written() {
    let f = fx().await;
    let health = monitor("health", every(5));
    let saved = f.w.engine.save_monitor(health.clone()).await.unwrap();
    assert_eq!(saved, mon_in(&health, &f.w));
    assert_eq!(f.w.engine.monitors(), vec![mon_in(&health, &f.w)]);
    assert_eq!(f.x.engine.monitors(), vec![]);
    assert_eq!(f.x.engine.all_monitors(), vec![mon_in(&health, &f.w)]);

    let until = 1_800_000_000_000;
    f.w.engine.mute_monitor(health.id, until).await.unwrap();
    assert_eq!(f.w.engine.monitors()[0].mute_until_ms, Some(until));
    assert_eq!(f.on_disk().monitors[0].mute_until_ms, Some(until));
}

#[tokio::test]
async fn ac05_d_refused_saves_leave_settings_file_unchanged() {
    let f = fx().await;
    f.w.engine
        .save_load_test(load_test("spike", "5"))
        .await
        .unwrap();
    let bytes = fs::read(&f.file).unwrap();
    let e = &f.w.engine;
    for name in ["", "  "] {
        assert_code(
            e.save_load_test(load_test(name, "5")).await,
            "saved.name_required",
        );
        assert_code(
            e.save_monitor(monitor(name, every(5))).await,
            "saved.name_required",
        );
    }
    assert_code(
        e.save_monitor(monitor("health", every(0))).await,
        "monitor.schedule_invalid",
    );
    let bad = assert_code(
        e.save_load_test(load_test("spike", "0")).await,
        "load.invalid",
    );
    assert_eq!(bad.args().get("field").map(String::as_str), Some("vus"));
    assert_eq!(fs::read(&f.file).unwrap(), bytes, "settings.json untouched");
    assert_eq!(e.load_tests().len(), 1);
    assert_eq!(e.monitors(), vec![]);
}

#[tokio::test]
async fn ac05_e_unknown_id_is_not_found() {
    let f = fx().await;
    let e = &f.w.engine;
    let id = Id::new();
    let not_found = |r: Result<(), EngineError>| {
        let err = assert_code(r, "saved.not_found");
        assert_eq!(err.args().get("id"), Some(&id.to_string()));
    };
    not_found(e.delete_monitor(id).await);
    not_found(e.delete_load_test(id).await);
    not_found(e.mute_monitor(id, 1).await);
}

#[tokio::test]
async fn a_copy_at_another_root_neither_sees_nor_changes_the_saved_entries() {
    let f = fx().await;
    let (spike, health) = (load_test("spike", "5"), monitor("health", every(5)));
    f.w.engine.save_load_test(spike.clone()).await.unwrap();
    f.w.engine.save_monitor(health.clone()).await.unwrap();
    let before = f.on_disk();
    let copy = f.copy_of_w().await;
    assert_eq!(copy.id, f.w.id);
    assert_ne!(copy.root, f.w.root);
    assert_eq!(copy.engine.load_tests(), vec![]);
    assert_eq!(copy.engine.monitors(), vec![]);

    let e = &copy.engine;
    assert_code(e.delete_load_test(spike.id).await, "saved.not_found");
    assert_code(e.delete_monitor(health.id).await, "saved.not_found");
    assert_code(e.mute_monitor(health.id, 1).await, "saved.not_found");
    assert_eq!(f.on_disk(), before);

    let hijack_lt = SavedLoadTest {
        name: "hijack".into(),
        ..spike.clone()
    };
    let hijack_m = Monitor {
        name: "hijack".into(),
        ..health.clone()
    };
    let lt = e.save_load_test(hijack_lt.clone()).await.unwrap();
    let m = e.save_monitor(hijack_m.clone()).await.unwrap();
    assert_ne!((lt.id, m.id), (spike.id, health.id));
    assert_eq!(
        lt,
        SavedLoadTest {
            id: lt.id,
            ..lt_in(&hijack_lt, &copy)
        }
    );
    assert_eq!(
        m,
        Monitor {
            id: m.id,
            ..mon_in(&hijack_m, &copy)
        }
    );
    assert_eq!(f.w.engine.load_tests(), vec![lt_in(&spike, &f.w)]);
    assert_eq!(f.w.engine.monitors(), vec![mon_in(&health, &f.w)]);
    assert_eq!(e.load_tests(), vec![lt]);
    assert_eq!(e.monitors(), vec![m]);
}

#[tokio::test]
async fn entries_whose_root_is_gone_are_adopted_by_the_workspace_at_its_new_root() {
    let f = fx().await;
    let (spike, health) = (load_test("spike", "5"), monitor("health", every(5)));
    f.w.engine.save_load_test(spike.clone()).await.unwrap();
    f.w.engine.save_monitor(health.clone()).await.unwrap();
    let moved = f.moved_w().await;
    assert_eq!(moved.id, f.w.id);
    let e = &moved.engine;
    assert_eq!(e.load_tests(), vec![lt_in(&spike, &f.w)]);
    assert_eq!(e.monitors(), vec![mon_in(&health, &f.w)]);
    assert_eq!(f.x.engine.monitors(), vec![], "another workspace id");

    e.mute_monitor(health.id, 7).await.unwrap();
    assert_eq!(f.on_disk().monitors[0].mute_until_ms, Some(7));

    let renamed = Monitor {
        name: "health 2".into(),
        ..health.clone()
    };
    let m = e.save_monitor(renamed.clone()).await.unwrap();
    assert_eq!(m, mon_in(&renamed, &moved));
    assert_eq!(f.on_disk().monitors, vec![mon_in(&renamed, &moved)]);
    assert_eq!(e.monitors(), vec![m]);

    e.delete_load_test(spike.id).await.unwrap();
    e.delete_monitor(health.id).await.unwrap();
    assert_eq!(f.on_disk().load_tests, vec![]);
    assert_eq!(f.on_disk().monitors, vec![]);
}
