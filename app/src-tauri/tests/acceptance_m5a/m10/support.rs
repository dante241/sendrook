//! Fixture of the source control app suite: workspaces created through IPC
//! (`workspace_create`) in temp folders and made Git repositories with the git command
//! line under an isolated config (no global or system config, identity `Ada`), the Git
//! window opened from `main`, live event sinks confirmed by a probe, and bounded waits.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::Manager;

pub use crate::support::{AppFx, Window, app, err, invoke, ok};

/// Upper bound of every wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// How long a window is watched for an event it must not get.
pub const QUIET: Duration = Duration::from_millis(2500);

/// Git environment of the fixture's own git commands.
pub fn git_env() -> Vec<(String, String)> {
    let global = if cfg!(windows) {
        let empty = std::env::temp_dir().join("sendrook-m10-app-empty-gitconfig");
        fs::write(&empty, "").unwrap();
        empty.to_string_lossy().into_owned()
    } else {
        "/dev/null".to_owned()
    };
    [
        ("GIT_CONFIG_GLOBAL", global.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.test"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.test"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// `git <args>` in `dir` with [`git_env`]; its stdout, panics when git fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .envs(git_env())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Creates workspace `name` through `w` in a new folder under `parent`; its root.
pub fn create_workspace(w: &Window, parent: &Path, name: &str) -> PathBuf {
    let before: Vec<PathBuf> = dirs(parent);
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent, "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    let mut made: Vec<PathBuf> = dirs(parent)
        .into_iter()
        .filter(|p| !before.contains(p))
        .collect();
    assert_eq!(made.len(), 1, "one new workspace folder in {made:?}");
    made.remove(0)
}

fn dirs(parent: &Path) -> Vec<PathBuf> {
    fs::read_dir(parent)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect()
}

/// Makes `root` a repository on `main` with everything committed as `init`.
pub fn commit_all(root: &Path) {
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "init"]);
}

/// The app with workspace `Shop` (a committed Git repository) open in `main`.
pub struct GitFx {
    pub h: AppFx,
    pub root: PathBuf,
    pub dir: tempfile::TempDir,
}

pub fn fx() -> GitFx {
    let dir = tempfile::tempdir().unwrap();
    let parent = dunce::canonicalize(dir.path()).unwrap();
    let h = app();
    let root = create_workspace(&h.main, &parent, "Shop");
    commit_all(&root);
    GitFx { h, root, dir }
}

impl GitFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// The window `label` once it exists.
    pub fn window(&self, label: &str) -> Window {
        let handle = self.h.app.handle().clone();
        eventually(&format!("window {label}"), || {
            handle.get_webview_window(label)
        })
    }

    /// `window_open_git` from `main`: its label and window.
    pub fn open_git(&self) -> (String, Window) {
        let label = ok(self.main(), "window_open_git", json!({}));
        let label = label
            .as_str()
            .unwrap_or_else(|| panic!("label: {label}"))
            .to_owned();
        let w = self.window(&label);
        (label, w)
    }

    /// Labels of every open `git-*` window.
    pub fn git_labels(&self) -> Vec<String> {
        self.h
            .app
            .webview_windows()
            .into_keys()
            .filter(|l| l.starts_with("git-"))
            .collect()
    }
}

/// Whether `label` is `git-<ULID>`.
pub fn is_git_label(label: &str) -> bool {
    label.strip_prefix("git-").is_some_and(|id| {
        id.len() == 26
            && id
                .chars()
                .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
    })
}

/// Whether the Git window `w` is still bound to an engine (MockRuntime keeps a closed
/// window registered; its commands no longer find a binding).
pub fn git_bound(w: &Window) -> bool {
    invoke(w, "git_status", json!({})).is_ok()
}

/// Polls `f` until it yields a value (≤ [`WAIT`]).
pub fn eventually<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ [`WAIT`]) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        eventually(&format!("{what} in {:?}", self.all()), || {
            self.all().into_iter().find(|v| pred(v))
        })
    }
}

/// Events `event` delivered to `w`, from a listener confirmed live by a probe (probes
/// are not recorded).
pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    crate::support::listen_live(w, event, move |v| store.lock().unwrap().push(v));
    Sink(sink)
}

/// Whether the `GitStatus` payload `v` lists file `path`.
pub fn lists(v: &Value, path: &str) -> bool {
    v["files"]
        .as_array()
        .is_some_and(|f| f.iter().any(|f| f["path"] == path))
}
