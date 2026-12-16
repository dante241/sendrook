//! The data folder: which one is in effect, choosing another one (only recorded, never
//! applied by the running engines) and the move on the next start, all or nothing.
//!
//! Every "restart" is a new `EngineShared` over the same settings file; everything
//! talks to 127.0.0.1 only.

#[path = "acceptance_m4b/common.rs"]
mod common;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use sendrook_engine::{
    DataDirFs, Engine, EngineError, EngineShared, MoveStep, SharedOptions, WorkspaceRegistry,
};
use sendrook_model::{CookieRow, Diagnostic, Id, RequestEdit, SecretScope};
use sendrook_storage::History;
use sendrook_storage::MemoryStore;
use tempfile::TempDir;

/// Fails the steps `fail` picks; every other step passes.
struct Steps {
    fail: fn(&MoveStep) -> bool,
}

impl Steps {
    fn failing(fail: fn(&MoveStep) -> bool) -> Arc<Steps> {
        Arc::new(Steps { fail })
    }
}

impl DataDirFs for Steps {
    fn before(&self, step: MoveStep, _path: &Path) -> io::Result<()> {
        if (self.fail)(&step) {
            Err(io::Error::other("injected move failure"))
        } else {
            Ok(())
        }
    }
}

/// `cv-api` on disk, the default data folder `home` (settings file inside) and a folder
/// `other` holding the move targets.
struct Home {
    _srv: Server,
    store: Arc<MemoryStore>,
    home: TempDir,
    other: TempDir,
    ws_dir: TempDir,
    ids: CvApi,
}

impl Home {
    fn new() -> Home {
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

    fn target(&self) -> PathBuf {
        self.other.path().join("data2")
    }

    /// `n` entries of `cv-api` in `<home>/history.sqlite`, written before any start.
    fn seed(&self, n: usize) {
        let h = History::open(&self.home.path().join("history.sqlite")).unwrap();
        seed(&h, self.ids.workspace, n, now_ms());
    }

    fn start(&self) -> WorkspaceRegistry {
        registry(&self.store, self.home.path(), &[self.ws_dir.path()])
    }

    fn start_with(&self, fs: Arc<Steps>) -> WorkspaceRegistry {
        registry_with(
            &self.store,
            self.home.path(),
            &[self.ws_dir.path()],
            Some(fs as Arc<dyn DataDirFs>),
        )
    }

    async fn open(&self, reg: &WorkspaceRegistry) -> Arc<Engine> {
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

    async fn send(&self, engine: &Engine) {
        engine
            .send_for_tab(
                &Id::new().to_string(),
                self.ids.me,
                Default::default(),
                Default::default(),
            )
            .await
            .unwrap();
        engine.history_idle().await;
    }

    fn jar(&self, data: &Path) -> PathBuf {
        data.join("cookies")
            .join(format!("{}.json", self.ids.workspace))
    }

    /// `n` seeded entries, a cookie `sid=before`, then the move to `target()` requested
    /// and the engines dropped. Returns the jar bytes of the old folder.
    async fn requested(&self, n: usize) -> Vec<u8> {
        self.seed(n);
        let reg = self.start();
        let engine = self.open(&reg).await;
        set_cookie(&engine, "before").await;
        reg.set_data_dir(Some(self.target()), revision(&engine))
            .await
            .unwrap();
        std::fs::read(self.jar(self.home.path())).unwrap()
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

fn revision(engine: &Engine) -> u64 {
    engine.user_settings_snapshot().revision
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap() == b.canonicalize().unwrap()
}

fn effective(engine: &Engine) -> PathBuf {
    engine
        .shared()
        .data_dir()
        .expect("an effective data folder")
}

/// Entries in the database file of `data`, through a second connection.
fn count(data: &Path) -> u64 {
    History::open(&data.join("history.sqlite"))
        .unwrap()
        .count()
        .unwrap()
}

fn absent(v: Option<&serde_json::Value>) -> bool {
    v.is_none_or(|v| v.is_null())
}

fn failure<T: std::fmt::Debug>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    }
}

fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

/// Nothing of a copy left in `target`: no database, no jar folder.
fn assert_no_copy(target: &Path) {
    for name in [
        "history.sqlite",
        "history.sqlite-wal",
        "history.sqlite-shm",
        "cookies",
    ] {
        assert!(!target.join(name).exists(), "{name} left in the target");
    }
}

// ---------------------------------------------------------------- the request

#[tokio::test]
async fn a_request_only_records_the_pending_target() {
    let h = Home::new();
    h.seed(3);
    let reg = h.start();
    let engine = h.open(&reg).await;
    set_cookie(&engine, "before").await;
    let pending = reg
        .set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    let target = pending.target.expect("a target");
    assert!(Path::new(&target).is_absolute(), "{target}");
    assert!(same_path(Path::new(&target), &h.target()));

    let settings = settings_json(h.home.path());
    let recorded = settings["pending_data_dir"]["target"]
        .as_str()
        .expect("pending_data_dir.target");
    assert!(same_path(Path::new(recorded), &h.target()));
    assert!(absent(settings.get("data_dir")));
    assert!(files(&h.target()).is_empty());
    assert!(same_path(&effective(&engine), h.home.path()));
}

#[tokio::test]
async fn the_running_engine_keeps_writing_the_old_folder() {
    let h = Home::new();
    h.seed(3);
    let reg = h.start();
    let engine = h.open(&reg).await;
    reg.set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    h.send(&engine).await;
    set_cookie(&engine, "changed").await;
    assert_eq!(count(h.home.path()), 4);
    let jar = std::fs::read_to_string(h.jar(h.home.path())).unwrap();
    assert!(jar.contains("changed"), "{jar}");
    assert!(files(&h.target()).is_empty());
    assert_no_copy(&h.target());
}

#[tokio::test]
async fn a_missing_target_folder_is_accepted() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    let target = h.other.path().join("fresh/deep");
    let pending = reg
        .set_data_dir(Some(target.clone()), revision(&engine))
        .await
        .unwrap();
    let accepted = pending.target.expect("a target");
    assert_eq!(resolved(Path::new(&accepted)), resolved(&target));
    let settings = settings_json(h.home.path());
    let recorded = settings["pending_data_dir"]["target"]
        .as_str()
        .expect("pending_data_dir.target");
    assert_eq!(resolved(Path::new(recorded)), resolved(&target));
    assert!(absent(settings.get("data_dir")));
}

/// `path` with its nearest existing ancestor resolved, so a folder that may or may not
/// have been created compares equal either way.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut base = path;
    while !base.exists() {
        rest.push(base.file_name().expect("an existing ancestor"));
        base = base.parent().expect("an existing ancestor");
    }
    let mut out = base.canonicalize().unwrap();
    out.extend(rest.iter().rev());
    out
}

#[tokio::test]
async fn invalid_targets_name_their_reason_and_change_nothing() {
    let h = Home::new();
    h.seed(1);
    let reg = h.start();
    let engine = h.open(&reg).await;
    set_cookie(&engine, "before").await;
    let with_db = h.other.path().join("with-db");
    std::fs::create_dir_all(&with_db).unwrap();
    std::fs::write(with_db.join("history.sqlite"), "not empty").unwrap();
    let with_jars = h.other.path().join("with-jars");
    std::fs::create_dir_all(with_jars.join("cookies")).unwrap();
    let cases = [
        (PathBuf::from("rel/x"), "relative"),
        // The current folder also holds `history.sqlite`: `same` is checked first.
        (h.home.path().to_path_buf(), "same"),
        (with_db, "not_empty"),
        (with_jars, "not_empty"),
    ];
    let home_before = files(h.home.path());
    let other_before = files(h.other.path());
    let rev = revision(&engine);
    for (target, reason) in cases {
        let err = failure(reg.set_data_dir(Some(target.clone()), rev).await);
        assert_eq!(err.code(), "settings.invalid_data_dir", "{target:?}");
        let args = err.args();
        assert_eq!(
            args.get("reason").map(String::as_str),
            Some(reason),
            "{target:?}"
        );
        assert!(args.contains_key("path"), "{target:?}");
    }
    assert_eq!(files(h.home.path()), home_before);
    assert_eq!(files(h.other.path()), other_before);
    assert_eq!(revision(&engine), rev);
}

#[tokio::test]
async fn a_target_inside_the_jar_folder_of_the_current_one_is_the_same_folder() {
    let h = Home::new();
    h.seed(1);
    let reg = h.start();
    let engine = h.open(&reg).await;
    set_cookie(&engine, "before").await;
    let jars = h.home.path().join("cookies");
    let home_before = files(h.home.path());
    let rev = revision(&engine);
    for target in [jars.clone(), jars.join("x")] {
        let err = failure(reg.set_data_dir(Some(target.clone()), rev).await);
        assert_eq!(err.code(), "settings.invalid_data_dir", "{target:?}");
        assert_eq!(
            err.args().get("reason").map(String::as_str),
            Some("same"),
            "{target:?}"
        );
    }
    assert!(!jars.join("x").exists());
    assert_eq!(files(h.home.path()), home_before);
    assert_eq!(revision(&engine), rev);
}

#[cfg(unix)]
#[tokio::test]
async fn the_writable_probe_does_not_follow_a_symlink() {
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    let victim = h.other.path().join("victim.txt");
    std::fs::write(&victim, "keep me").unwrap();
    std::os::unix::fs::symlink(&victim, h.target().join(".sendrook-write-test")).unwrap();
    reg.set_data_dir(Some(h.target()), revision(&engine))
        .await
        .unwrap();
    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
}

#[cfg(unix)]
#[tokio::test]
async fn a_target_in_a_read_only_folder_is_not_writable() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let reg = h.start();
    let engine = h.open(&reg).await;
    let locked = h.other.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let restore = |locked: &Path| {
        std::fs::set_permissions(locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    // Running as root ignores the mode: nothing to check then.
    if std::fs::write(locked.join("probe"), "x").is_ok() {
        restore(&locked);
        return;
    }
    let home_before = files(h.home.path());
    let rev = revision(&engine);
    let r = reg.set_data_dir(Some(locked.join("sub")), rev).await;
    let exists = locked.join("sub").exists();
    restore(&locked);
    let err = failure(r);
    assert_eq!(err.code(), "settings.invalid_data_dir");
    assert_eq!(
        err.args().get("reason").map(String::as_str),
        Some("not_writable")
    );
    assert!(!exists);
    assert_eq!(files(h.home.path()), home_before);
    assert_eq!(revision(&engine), rev);
}

#[tokio::test]
async fn changes_made_while_the_move_waits_are_moved_too() {
    let h = Home::new();
    h.seed(7);
    let jar = {
        let reg = h.start();
        let engine = h.open(&reg).await;
        set_cookie(&engine, "before").await;
        reg.set_data_dir(Some(h.target()), revision(&engine))
            .await
            .unwrap();
        h.send(&engine).await;
        set_cookie(&engine, "changed").await;
        std::fs::read(h.jar(h.home.path())).unwrap()
    };
    let reg = h.start();
    let engine = h.open(&reg).await;
    let target = h.target();
    assert!(same_path(&effective(&engine), &target));
    assert_eq!(count(&target), 8);
    assert_eq!(list_all(&engine, None).await.len(), 8);
    assert_eq!(std::fs::read(h.jar(&target)).unwrap(), jar);
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("changed"));
    assert!(!h.home.path().join("history.sqlite").exists());
    assert!(!h.home.path().join("cookies").exists());
}

#[tokio::test]
async fn unsaved_drafts_of_every_live_engine_block_the_request() {
    let h = Home::new();
    let (billing_ws, invoices) = billing(&dead_base());
    let billing_dir = tempfile::tempdir().unwrap();
    save_workspace(billing_dir.path(), &billing_ws);
    let reg = h.start();
    let engine = h.open(&reg).await;
    let (other, _) = reg.open(billing_dir.path()).await.unwrap();
    engine
        .edit_request(h.ids.me, RequestEdit::Name("Me edited".into()))
        .await
        .unwrap();
    other
        .edit_request(invoices, RequestEdit::Name("Invoices edited".into()))
        .await
        .unwrap();
    let before = files(h.home.path());
    let err = failure(reg.set_data_dir(Some(h.target()), revision(&engine)).await);
    assert_eq!(err.code(), "settings.data_dir_unsaved");
    assert_eq!(err.args().get("count").map(String::as_str), Some("2"));
    assert_eq!(files(h.home.path()), before);
    assert!(files(&h.target()).is_empty());
}

#[tokio::test]
async fn a_stale_revision_is_refused() {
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
    let before = files(h.home.path());
    let err = failure(reg.set_data_dir(Some(h.target()), stale).await);
    assert_eq!(err.code(), "settings.stale_revision");
    assert_eq!(files(h.home.path()), before);
}

// ---------------------------------------------------------------- the move

#[tokio::test]
async fn the_next_start_moves_history_and_jars_and_reports_once() {
    let h = Home::new();
    let jar = h.requested(5).await;

    let reg = h.start();
    let engine = h.open(&reg).await;
    let target = h.target();
    assert_eq!(count(&target), 5);
    assert_eq!(std::fs::read(h.jar(&target)).unwrap(), jar);
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("before"));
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
    let settings = settings_json(h.home.path());
    let data_dir = settings["data_dir"].as_str().expect("data_dir");
    assert!(Path::new(data_dir).is_absolute(), "{data_dir}");
    assert!(same_path(Path::new(data_dir), &target));
    assert!(absent(settings.get("pending_data_dir")));
    assert!(same_path(&effective(&engine), &target));
    assert!(engine.shared().data_dir_warnings().is_empty());

    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.warnings.is_empty(), "{:?}", notice.warnings);
    let moved = notice.moved.expect("moved");
    assert!(same_path(Path::new(&moved.from), h.home.path()));
    assert!(same_path(Path::new(&moved.to), &target));
    assert!(moved.warnings.is_empty(), "{:?}", moved.warnings);
    assert!(engine.shared().take_data_dir_notice().is_none());

    h.send(&engine).await;
    assert_eq!(count(&target), 6);
    assert!(!h.home.path().join("history.sqlite").exists());
}

#[tokio::test]
async fn the_old_folder_is_removed_once_the_copy_and_the_switch_are_done() {
    let h = Home::new();
    let jar = h.requested(2).await;
    let reg = h.start();
    let engine = h.open(&reg).await;
    let target = h.target();
    assert_eq!(count(&target), 2);
    assert_eq!(std::fs::read(h.jar(&target)).unwrap(), jar);
    let settings = settings_json(h.home.path());
    let data_dir = settings["data_dir"].as_str().expect("data_dir");
    assert!(same_path(Path::new(data_dir), &target));
    assert!(absent(settings.get("pending_data_dir")));
    assert!(!h.home.path().join("history.sqlite").exists());
    assert!(!h.home.path().join("cookies").exists());
    assert!(same_path(&effective(&engine), &target));
}

#[tokio::test]
async fn back_to_the_default_folder() {
    let h = Home::new();
    h.requested(3).await;
    {
        let reg = h.start();
        let engine = h.open(&reg).await;
        let pending = reg.set_data_dir(None, revision(&engine)).await.unwrap();
        assert_eq!(pending.target, None);
    }
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert_eq!(count(h.home.path()), 3);
    assert!(h.jar(h.home.path()).exists());
    let settings = settings_json(h.home.path());
    assert!(absent(settings.get("data_dir")));
    assert!(absent(settings.get("pending_data_dir")));
    assert_no_copy(&h.target());
    assert!(same_path(&effective(&engine), h.home.path()));
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("before"));
}

#[tokio::test]
async fn a_failure_before_the_switch_keeps_the_old_folder() {
    // Only the steps before the switch: the spec guarantees the rollback for those.
    type Fail = (&'static str, fn(&MoveStep) -> bool);
    let fails: [Fail; 3] = [
        ("CopyDb", |s| matches!(s, MoveStep::CopyDb)),
        ("CopyCookies", |s| matches!(s, MoveStep::CopyCookies)),
        ("Verify", |s| matches!(s, MoveStep::Verify)),
    ];
    for (name, fail) in fails {
        let h = Home::new();
        let jar = h.requested(4).await;
        let reg = h.start_with(Steps::failing(fail));
        let engine = h.open(&reg).await;

        assert_no_copy(&h.target());
        assert!(files(&h.target()).is_empty(), "{name}");
        assert_eq!(count(h.home.path()), 4, "{name}");
        assert_eq!(std::fs::read(h.jar(h.home.path())).unwrap(), jar, "{name}");
        assert_eq!(cookie_value(&engine).await.as_deref(), Some("before"));
        assert!(same_path(&effective(&engine), h.home.path()), "{name}");
        let settings = settings_json(h.home.path());
        assert!(absent(settings.get("data_dir")), "{name}");
        assert!(absent(settings.get("pending_data_dir")), "{name}");

        let notice = engine.shared().take_data_dir_notice().expect("notice");
        assert!(notice.moved.is_none(), "{name}");
        assert_eq!(
            codes(&notice.warnings),
            ["settings.data_dir_copy_failed"],
            "{name}"
        );
        assert!(notice.warnings[0].args.contains_key("reason"), "{name}");
    }
}

#[tokio::test]
async fn a_failed_move_leaves_foreign_files_of_the_target_alone() {
    let h = Home::new();
    std::fs::write(h.target().join("notes.txt"), "mine").unwrap();
    h.requested(2).await;
    let reg = h.start_with(Steps::failing(|s| matches!(s, MoveStep::Verify)));
    let engine = h.open(&reg).await;
    assert!(same_path(&effective(&engine), h.home.path()));
    let left = files(&h.target());
    assert_eq!(left.len(), 1, "{:?}", left.keys());
    assert_eq!(left.get("notes.txt").map(Vec::as_slice), Some(&b"mine"[..]));
    assert_no_copy(&h.target());
}

#[tokio::test]
async fn a_target_filled_before_the_start_is_not_overwritten() {
    let h = Home::new();
    h.requested(2).await;
    std::fs::write(h.target().join("history.sqlite"), "someone else's").unwrap();
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert_eq!(
        std::fs::read(h.target().join("history.sqlite")).unwrap(),
        b"someone else's"
    );
    assert!(same_path(&effective(&engine), h.home.path()));
    assert_eq!(count(h.home.path()), 2);
    let settings = settings_json(h.home.path());
    assert!(absent(settings.get("pending_data_dir")));
    assert!(absent(settings.get("data_dir")));
}

#[tokio::test]
async fn a_pending_move_into_the_old_jar_folder_is_abandoned() {
    let h = Home::new();
    let jar = h.requested(3).await;
    let jars = h.home.path().join("cookies");
    let path = h.home.path().join("settings.json");
    let mut settings: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    settings["pending_data_dir"]["target"] = jars.display().to_string().into();
    std::fs::write(&path, settings.to_string()).unwrap();

    let reg = h.start();
    let engine = h.open(&reg).await;
    assert!(same_path(&effective(&engine), h.home.path()));
    assert_eq!(count(h.home.path()), 3);
    assert_eq!(std::fs::read(h.jar(h.home.path())).unwrap(), jar);
    assert_eq!(cookie_value(&engine).await.as_deref(), Some("before"));
    assert!(!jars.join("history.sqlite").exists());
    let settings = settings_json(h.home.path());
    assert!(absent(settings.get("pending_data_dir")));
    assert!(absent(settings.get("data_dir")));
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.moved.is_none());
    assert_eq!(codes(&notice.warnings), ["settings.data_dir_copy_failed"]);
}

#[tokio::test]
async fn a_cleanup_failure_still_moves() {
    let h = Home::new();
    let jar = h.requested(3).await;
    let reg = h.start_with(Steps::failing(|s| matches!(s, MoveStep::RemoveOld)));
    let engine = h.open(&reg).await;
    let target = h.target();
    assert!(same_path(&effective(&engine), &target));
    assert_eq!(count(&target), 3);
    assert_eq!(std::fs::read(h.jar(&target)).unwrap(), jar);
    let settings = settings_json(h.home.path());
    assert!(same_path(
        Path::new(settings["data_dir"].as_str().expect("data_dir")),
        &target
    ));
    assert!(absent(settings.get("pending_data_dir")));

    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.warnings.is_empty(), "{:?}", notice.warnings);
    let moved = notice.moved.expect("moved");
    assert_eq!(codes(&moved.warnings), ["settings.data_dir_cleanup_failed"]);
    assert!(moved.warnings[0].args.contains_key("path"));

    h.send(&engine).await;
    assert_eq!(count(&target), 4);
}

// ---------------------------------------------------------------- the effective folder

fn write_settings(h: &Home, data_dir: &Path) {
    std::fs::write(
        h.home.path().join("settings.json"),
        serde_json::json!({
            "recent_workspaces": [h.ws_dir.path().display().to_string()],
            "data_dir": data_dir.display().to_string(),
        })
        .to_string(),
    )
    .unwrap();
}

#[tokio::test]
async fn a_usable_data_dir_setting_holds_history_and_jars() {
    let h = Home::new();
    let target = h.target();
    write_settings(&h, &target);
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert!(same_path(&effective(&engine), &target));
    assert!(engine.shared().data_dir_warnings().is_empty());
    h.send(&engine).await;
    set_cookie(&engine, "here").await;
    assert_eq!(count(&target), 1);
    assert!(h.jar(&target).exists());
    assert!(!h.home.path().join("history.sqlite").exists());
    assert!(!h.home.path().join("cookies").exists());
}

#[tokio::test]
async fn a_missing_data_dir_setting_falls_back_with_a_warning() {
    let h = Home::new();
    let configured = h.other.path().join("gone/away");
    write_settings(&h, &configured);
    let reg = h.start();
    let engine = h.open(&reg).await;
    assert!(same_path(&effective(&engine), h.home.path()));
    let shown = configured.display().to_string();
    let warnings = engine.shared().data_dir_warnings();
    let w = with_code(&warnings, "settings.data_dir_unavailable");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args.get("path"), Some(&shown));
    let notice = engine.shared().take_data_dir_notice().expect("notice");
    assert!(notice.moved.is_none());
    let w = with_code(&notice.warnings, "settings.data_dir_unavailable");
    assert_eq!(w.len(), 1, "{:?}", notice.warnings);
    h.send(&engine).await;
    assert!(h.home.path().join("history.sqlite").exists());
    assert!(!configured.join("history.sqlite").exists());
}

#[test]
fn without_a_data_folder_there_is_no_effective_folder() {
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            secrets() as Arc<dyn sendrook_storage::SecretStore>
        )),
        data_dir: None,
        settings_path: None,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let shared: Arc<EngineShared> = EngineShared::new(options).unwrap();
    assert_eq!(shared.data_dir(), None);
    assert!(shared.data_dir_warnings().is_empty());
    assert!(shared.take_data_dir_notice().is_none());
}
