//! Fixture of the themes and templates app suite: workspace W (`Shop`, with the
//! hand-written snippet `templates/tenant-headers.snippet.yaml`) created through IPC and
//! bound to `main`; on request a second main window bound to W2 (another `Shop` without
//! templates); theme files written to a temp folder; the Extensions and Settings
//! windows; live event sinks (`on_window`) and bounded waits (`eventually`) as in
//! `m9b/support.rs`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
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

pub const EXTENSIONS: &str = "extensions";
pub const TENANT_HEADERS: &str = "templates/tenant-headers.snippet.yaml";
const TENANT_YAML: &str = "name: Tenant headers\ndescription: Headers every tenant call needs\nheaders:\n- key: X-Tenant\n  value: '{{tenant}}'\n- key: x-request-source\n  value: sendrook\n";

/// F1 `Frost`: light and dark.
pub const F1: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","author":"Ada","light":{"colors":{"bg":"#F8FAFC","fg":"#0f172a","accent":"#0369a1","bg-sidebar":"#e2e8f0"},"fonts":{"ui":["Inter","Helvetica Neue"],"mono":["JetBrains Mono"]}},"dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0","accent":"#38bdf8"}}}"##;
/// A `Frost` with only a dark version.
pub const FROST_DARK: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0"}}}"##;

pub struct Fx {
    pub h: AppFx,
    pub dir: tempfile::TempDir,
    pub base: PathBuf,
    pub w: PathBuf,
    pub w2: Option<(PathBuf, Window)>,
}

/// The app with W open in `main`.
pub fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    for sub in ["w", "w2", "in"] {
        fs::create_dir_all(base.join(sub)).unwrap();
    }
    let h = app();
    let w = create_workspace(&h.main, &base.join("w"), "Shop");
    fs::create_dir_all(w.join("templates")).unwrap();
    fs::write(w.join(TENANT_HEADERS), TENANT_YAML).unwrap();
    Fx {
        h,
        dir,
        base,
        w,
        w2: None,
    }
}

/// [`fx`] plus a second main window bound to W2.
pub fn fx2() -> Fx {
    let mut fx = fx();
    let w2 = create_workspace(fx.main(), &fx.base.join("w2"), "Shop");
    ok(fx.main(), "workspace_open", json!({ "path": fx.w }));
    let receipt = ok(
        fx.main(),
        "window_open",
        json!({ "target": { "type": "workspace", "path": w2 } }),
    );
    let main2 = fx.window(receipt["label"].as_str().unwrap());
    fx.w2 = Some((w2, main2));
    fx
}

/// Creates workspace `name` through `w` in a new folder under `parent`; its root.
fn create_workspace(w: &Window, parent: &Path, name: &str) -> PathBuf {
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent, "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    let mut made: Vec<PathBuf> = fs::read_dir(parent)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(made.len(), 1, "one workspace folder in {made:?}");
    made.remove(0)
}

impl Fx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    pub fn main2(&self) -> &Window {
        &self.w2.as_ref().expect("fx2").1
    }

    /// The window `label` once it exists.
    pub fn window(&self, label: &str) -> Window {
        let handle = self.h.app.handle().clone();
        eventually(&format!("window {label}"), || {
            handle.get_webview_window(label)
        })
    }

    /// Labels of every open window.
    pub fn labels(&self) -> Vec<String> {
        self.h.app.webview_windows().into_keys().collect()
    }

    /// `window_open_extensions({item})` from `from`; the Extensions window.
    pub fn open_extensions(&self, from: &Window, item: Option<&str>) -> Window {
        ok(from, "window_open_extensions", json!({ "item": item }));
        self.window(EXTENSIONS)
    }

    /// The Settings window opened from `main`.
    pub fn open_settings(&self) -> Window {
        ok(
            self.main(),
            "window_open_settings",
            json!({ "section": null }),
        );
        self.window("settings")
    }

    /// Writes `bytes` as `<tmp>/in/<name>`; its path.
    pub fn input(&self, name: &str, bytes: &str) -> PathBuf {
        let path = self.base.join("in").join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// `settings_set` from `main` with `edit` applied to the current settings.
    pub fn set_settings(&self, edit: impl FnOnce(&mut Value)) -> Value {
        let snapshot = ok(self.main(), "settings_get", json!({}));
        let mut settings = snapshot["settings"].clone();
        edit(&mut settings);
        ok(
            self.main(),
            "settings_set",
            json!({ "settings": settings, "expectedRevision": snapshot["revision"] }),
        )
    }

    /// Chooses colour theme `id` (`None` = Sendrook Default) through `settings_set`.
    pub fn choose(&self, id: Option<&str>) -> Value {
        self.set_settings(|s| s["color_theme"] = json!(id))
    }
}

/// `template_list` of window `w`.
pub fn template_list(w: &Window) -> Value {
    ok(w, "template_list", json!({}))
}

/// Paths of the items of a `TemplateList` value.
pub fn template_paths(list: &Value) -> Vec<String> {
    list["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items in {list}"))
        .iter()
        .map(|i| i["path"].as_str().unwrap_or_default().to_owned())
        .collect()
}

// ---------------------------------------------------------------- waits and events
// (as in `m9b/support.rs`, whose module is private to `m9b`)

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

// ---------------------------------------------------------------- payloads

/// Whether `TemplatesChanged` value `v` names `path`.
pub fn names_path(v: &Value, path: &str) -> bool {
    v["paths"]
        .as_array()
        .is_some_and(|p| p.iter().any(|x| x == path))
}

/// Id of the active theme of a `ThemeCatalog` value.
pub fn active_id(catalog: &Value) -> &str {
    catalog["active"]["info"]["id"].as_str().unwrap_or_default()
}

/// Whether `ThemeCatalog` value `catalog` lists theme `id`.
pub fn lists_theme(catalog: &Value, id: &str) -> bool {
    catalog["themes"]
        .as_array()
        .is_some_and(|t| t.iter().any(|t| t["id"] == id))
}
