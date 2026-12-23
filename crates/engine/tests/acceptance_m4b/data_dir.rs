//! AC-12: choosing a data folder records `pending_data_dir` only; the move (history +
//! cookie jars) happens on the next start, all or nothing, with a one-shot notice;
//! invalid targets, unsaved drafts and stale revisions are refused; an unusable
//! `data_dir` falls back to the default folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, WorkspaceRegistry};
use sendrook_model::{CookieRow, Id, RequestEdit, SecretScope};
use sendrook_storage::{DataDirFs, MemoryStore, MoveStep};
use tempfile::TempDir;

use crate::m4b::common::*;

/// Fails the move step `step` picks; every other step passes.
struct FailAt(fn(&MoveStep) -> bool);

impl DataDirFs for FailAt {
    fn before(&self, step: MoveStep, _path: &Path) -> io::Result<()> {
        if (self.0)(&step) {
            Err(io::Error::other("injected move failure"))
        } else {
            Ok(())
        }
    }
}

/// `cv-api` on disk, the default data folder `home` (settings file inside) and an empty
/// folder `target` on another root.
struct Home {
    _srv: Server,
    store: Arc<MemoryStore>,
    home: TempDir,
    other: TempDir,
    ws_dir: TempDir,
    ids: CvApi,
}

impl Home {
    pub fn new() -> Home {
        let srv = Server::fixture();
        let (ws, ids) = cv_api(&srv.base, vec![]);
        let ws_dir = tempfile::tempdir().unwrap();
        save_workspace(ws_dir.path(), &ws);
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join("data2")).unwrap();
        Home {
            _srv: srv,
            store: secrets(),
            home: tempfile::tempdir().unwrap(),
            other,
            ws_dir,
            ids,
        }
    }

    pub fn target(&self) -> PathBuf {
        self.other.path().join("data2")
    }

    /// A fresh process: new engine state over the same settings file.
    pub fn start(&self) -> WorkspaceRegistry {
        registry(&self.store, self.home.path(), &[self.ws_dir.path()])
    }

    fn start_with(&self, fail: fn(&MoveStep) -> bool) -> WorkspaceRegistry {
        registry_with(
            &self.store,
            self.home.path(),
            &[self.ws_dir.path()],
            Some(Arc::new(FailAt(fail)) as Arc<dyn DataDirFs>),
        )
    }

    /// Opens `cv-api` in `reg`, selects `Development` and stores both secrets.
    pub async fn open(&self, reg: &WorkspaceRegistry) -> Arc<Engine> {
        let (engine, _) = reg.open(self.ws_dir.path()).await.unwrap();
        engine.select_environment(Some(self.ids.dev)).await.unwrap();
        for (key, value) in [("token", TOKEN), ("password", PASSWORD)] {
            let env = SecretScope::Environment { id: self.ids.dev };
            engine
                .secret_set(env, key.into(), value.into())
                .await
                .unwrap();
        }
        engine
    }

    pub async fn send(&self, engine: &Engine, n: usize) {
        for _ in 0..n {
            engine
                .send_for_tab(
                    &Id::new().to_string(),
                    self.ids.me,
                    Default::default(),
                    Default::default(),
                )
                .await
                .unwrap();
        }
        engine.history_idle().await;
    }

    pub fn jar(&self, data: &Path) -> PathBuf {
        data.join("cookies")
            .join(format!("{}.json", self.ids.workspace))
    }
}

async fn set_cookie(engine: &Engine, value: &str) {
    let rev = engine.cookies_list().await.unwrap().revision;
    engine
        .cookie_set(
            CookieRow {
                domain: "example.test".into(),
                path: "/".into(),
                name: "sid".into(),
                value: value.into(),
                expires: Some("2099-01-01T00:00:00Z".into()),
                secure: false,
                http_only: true,
                same_site: None,
                host_only: true,
                persistent: true,
            },
            rev,
        )
        .await
        .unwrap();
}

async fn cookie_value(engine: &Engine) -> Option<String> {
    engine
        .cookies_list()
        .await
        .unwrap()
        .cookies
        .into_iter()
        .find(|c| c.name == "sid")
        .map(|c| c.value)
}

fn same_path(a: impl AsRef<Path>, b: impl AsRef<Path>) -> bool {
    dunce::canonicalize(a.as_ref()).unwrap() == dunce::canonicalize(b.as_ref()).unwrap()
}

fn setting_path(home: &Path, key: &str) -> Option<PathBuf> {
    settings_json(home)[key].as_str().map(PathBuf::from)
}

fn revision(engine: &Engine) -> u64 {
    engine.user_settings_snapshot().revision
}

/// The `AC-12.a` + `AC-12.b` state: 7 entries and a cookie, the move requested, then
/// one more send and a changed cookie before the restart. Returns the jar bytes the
/// old folder holds at the end.
async fn requested(h: &Home) -> Vec<u8> {
    let reg = h.start();
    let engine = h.open(&reg).await;
    h.send(&engine, 7).await;
    set_cookie(&engine, "before").await;
    let pending = reg
        .set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    assert!(same_path(
        pending.target.as_deref().expect("target"),
        h.target()
    ));
    h.send(&engine, 1).await;
    set_cookie(&engine, "changed").await;
    std::fs::read(h.jar(h.home.path())).unwrap()
}

#[tokio::test]
async fn ac12_a_request_only_records_pending() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    h.send(&engine, 7).await;
    set_cookie(&engine, "before").await;
    let old = files(h.home.path());
    let pending = reg
        .set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    assert!(same_path(
        pending.target.as_deref().expect("target"),
        h.target()
    ));
    let settings = settings_json(h.home.path());
    let target = settings["pending_data_dir"]["target"]
        .as_str()
        .expect("pending_data_dir.target");
    assert!(same_path(Path::new(target), h.target()));
    assert!(settings.get("data_dir").is_none_or(|v| v.is_null()));
    let now = files(h.home.path());
    for (name, bytes) in &old {
        if name != "settings.json" {
            assert_eq!(now.get(name), Some(bytes), "{name} changed");
        }
    }
    assert!(files(&h.target()).is_empty(), "files in the target already");
}

#[tokio::test]
async fn ac12_b_running_engine_keeps_writing_the_old_folder() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    h.send(&engine, 7).await;
    reg.set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    h.send(&engine, 1).await;
    set_cookie(&engine, "changed").await;
    assert_eq!(list_all(&engine, None).await.len(), 8);
    assert!(h.home.path().join("history.sqlite").exists());
    let jar = std::fs::read_to_string(h.jar(h.home.path())).unwrap();
    assert!(jar.contains("changed"), "{jar}");
    assert!(files(&h.target()).is_empty());
}

#[tokio::test]
async fn ac12_c_restart_moves_history_and_jars() {
    let h = Home::new();
    let jar = requested(&h).await;

    let reg = h.start();
    let engine = h.open(&reg).await;
    let target = h.target();
    assert!(target.join("history.sqlite").exists());
    assert_eq!(list_all(&engine, None).await.len(), 8);
    assert_eq!(std::fs::read(h.jar(&target)).unwrap(), jar);
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("changed"));
    for gone in [
        "history.sqlite",
        "history.sqlite-wal",
        "history.sqlite-shm",
        "cookies",
    ] {
        assert!(
            !h.home.path().join(gone).exists(),
            "{gone} left in the old folder"
        );
    }
    assert!(h.home.path().join("settings.json").exists());
    let data_dir = setting_path(h.home.path(), "data_dir").expect("data_dir");
    assert!(same_path(&data_dir, &target));
    assert!(
        settings_json(h.home.path())
            .get("pending_data_dir")
            .is_none_or(|v| v.is_null())
    );
    assert!(same_path(
        engine.shared().data_dir().expect("data_dir"),
        &target
    ));
}

#[tokio::test]
async fn ac12_d_notice_once_after_the_move() {
    let h = Home::new();
    requested(&h).await;
    let reg = h.start();
    let engine = h.open(&reg).await;
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.warnings.is_empty(), "{:?}", notice.warnings);
    let moved = notice.moved.expect("moved");
    assert!(same_path(&moved.from, h.home.path()));
    assert!(same_path(&moved.to, h.target()));
    assert!(moved.warnings.is_empty(), "{:?}", moved.warnings);
    assert!(engine.shared().take_data_dir_notice().is_none());
}

#[tokio::test]
async fn ac12_e_back_to_the_default_folder() {
    let h = Home::new();
    requested(&h).await;
    {
        let reg = h.start();
        let engine = h.open(&reg).await;
        reg.set_data_dir(None, revision(&engine)).await.unwrap();
    }
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert!(h.home.path().join("history.sqlite").exists());
    assert_eq!(list_all(&engine, None).await.len(), 8);
    assert!(
        settings_json(h.home.path())
            .get("data_dir")
            .is_none_or(|v| v.is_null())
    );
    assert!(!h.target().join("history.sqlite").exists());
    assert!(same_path(
        engine.shared().data_dir().expect("data_dir"),
        h.home.path()
    ));
}

#[tokio::test]
async fn ac12_f_invalid_targets_are_refused_with_a_reason() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    h.send(&engine, 1).await;
    let plain_file = h.other.path().join("file.txt");
    std::fs::write(&plain_file, "x").unwrap();
    let full = h.other.path().join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("history.sqlite"), "not empty").unwrap();
    let cases = [
        (PathBuf::from("rel/x"), "relative"),
        (plain_file.join("sub"), "not_writable"),
        (h.home.path().to_path_buf(), "same"),
        (full, "not_empty"),
    ];
    let home_before = files(h.home.path());
    let other_before = files(h.other.path());
    for (target, reason) in cases {
        let err = match reg
            .set_data_dir(Some(target.clone()), revision(&engine))
            .await
        {
            Ok(p) => panic!("{target:?} accepted: {p:?}"),
            Err(e) => e,
        };
        assert_eq!(err.code(), "settings.invalid_data_dir", "{target:?}");
        assert_eq!(
            err.args().get("reason").map(String::as_str),
            Some(reason),
            "{target:?}"
        );
    }
    assert_eq!(files(h.home.path()), home_before);
    assert_eq!(files(h.other.path()), other_before);
}

#[tokio::test]
async fn ac12_g_copy_failure_keeps_the_old_folder() {
    let h = Home::new();
    {
        let reg = h.start();
        let engine = h.open(&reg).await;
        h.send(&engine, 7).await;
        set_cookie(&engine, "before").await;
        reg.set_data_dir(Some(h.target()), revision(&engine))
            .await
            .unwrap();
    }
    let reg = h.start_with(|s| matches!(s, MoveStep::CopyCookies));
    let engine = h.open(&reg).await;
    assert!(
        files(&h.target()).is_empty(),
        "partial copy left in the target"
    );
    assert!(h.home.path().join("history.sqlite").exists());
    assert_eq!(list_all(&engine, None).await.len(), 7);
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("before"));
    assert!(same_path(
        engine.shared().data_dir().expect("data_dir"),
        h.home.path()
    ));
    let settings = settings_json(h.home.path());
    assert!(settings.get("data_dir").is_none_or(|v| v.is_null()));
    assert!(settings.get("pending_data_dir").is_none_or(|v| v.is_null()));
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.moved.is_none());
    assert_eq!(codes(&notice.warnings), ["settings.data_dir_copy_failed"]);
}

#[tokio::test]
async fn ac12_h_unsaved_draft_blocks_the_request() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    engine
        .edit_request(h.ids.me, RequestEdit::Name("Me edited".into()))
        .await
        .unwrap();
    let before = files(h.home.path());
    let err = match reg.set_data_dir(Some(h.target()), revision(&engine)).await {
        Ok(_) => panic!("accepted with an unsaved draft"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "settings.data_dir_unsaved");
    assert_eq!(err.args().get("count").map(String::as_str), Some("1"));
    assert_eq!(files(h.home.path()), before);
    assert!(
        settings_json(h.home.path())
            .get("pending_data_dir")
            .is_none_or(|v| v.is_null())
    );
}

#[tokio::test]
async fn ac12_i_stale_revision_is_refused() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    let stale = revision(&engine);
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_days = 7;
    engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    let err = match reg.set_data_dir(Some(h.target()), stale).await {
        Ok(_) => panic!("stale revision accepted"),
        Err(e) => e,
    };
    assert_eq!(err.code(), "settings.stale_revision");
}

#[tokio::test]
async fn ac12_j_cleanup_failure_still_moves() {
    let h = Home::new();
    requested(&h).await;
    let reg = h.start_with(|s| matches!(s, MoveStep::RemoveOld));
    let engine = h.open(&reg).await;
    assert!(h.target().join("history.sqlite").exists());
    assert!(same_path(
        engine.shared().data_dir().expect("data_dir"),
        h.target()
    ));
    assert_eq!(list_all(&engine, None).await.len(), 8);
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    let moved = notice.moved.expect("moved");
    let cleanup: Vec<_> = moved
        .warnings
        .iter()
        .filter(|d| d.code == "settings.data_dir_cleanup_failed")
        .collect();
    assert_eq!(cleanup.len(), 1, "{:?}", moved.warnings);
    assert!(cleanup[0].args.contains_key("path"));
}

#[tokio::test]
async fn ac12_k_missing_data_dir_falls_back_to_the_default() {
    let h = Home::new();
    let missing = h.other.path().join("gone/away");
    std::fs::write(
        h.home.path().join("settings.json"),
        serde_json::json!({
            "recent_workspaces": [h.ws_dir.path().display().to_string()],
            "data_dir": missing.display().to_string(),
        })
        .to_string(),
    )
    .unwrap();
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert!(same_path(
        engine.shared().data_dir().expect("data_dir"),
        h.home.path()
    ));
    let unavailable = |warnings: &[sendrook_model::Diagnostic]| {
        warnings
            .iter()
            .filter(|d| d.code == "settings.data_dir_unavailable")
            .map(|d| d.args.get("path").cloned().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    let w = unavailable(&engine.shared().data_dir_warnings());
    assert_eq!(w.len(), 1);
    assert!(w[0].contains("away"), "{w:?}");
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert_eq!(unavailable(&notice.warnings).len(), 1);
    h.send(&engine, 1).await;
    assert!(h.home.path().join("history.sqlite").exists());
}
