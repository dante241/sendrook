//! Fixture of the spec app suite: a new workspace `Pets` created through IPC in a temp
//! folder (bound to `main`), with `specs/pets.yaml` written outside the app as `PETS_V1`
//! (the app cannot reach `sendrook_spec::fixture`, so the text is copied verbatim), the
//! API Design window opened from `main`, live event sinks and bounded waits.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::Manager;

pub use crate::support::{AppFx, Window, app, err, invoke, ok, revision};

/// Upper bound of every wait.
pub const WAIT: Duration = Duration::from_secs(5);

/// Workspace-relative path of the fixture spec.
pub const PETS: &str = "specs/pets.yaml";

/// `PETS_V1` of the shared fixture, verbatim.
pub const PETS_V1: &str = r#"openapi: 3.0.3
info:
  title: Pets API
  version: 1.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v1
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List pets
      parameters:
        - name: limit
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
    post:
      tags: [pets]
      operationId: createPet
      summary: Create pet
      requestBody:
        content:
          application/json:
            example: {name: Rex}
      responses:
        '201':
          description: Created
  /pets/{id}:
    get:
      tags: [pets]
      operationId: getPet
      summary: Get pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
"#;

/// The app with workspace `Pets` open in `main` and `specs/pets.yaml` on disk.
pub struct SpecFx {
    pub h: AppFx,
    pub root: PathBuf,
    _dir: tempfile::TempDir,
}

pub fn fx() -> SpecFx {
    let dir = tempfile::tempdir().unwrap();
    let h = app();
    ok(
        &h.main,
        "workspace_create",
        json!({ "parent": dir.path(), "name": "Pets", "template": "Empty", "git": false, "gitignore": false }),
    );
    let mut made: Vec<PathBuf> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(made.len(), 1, "one workspace folder in {made:?}");
    let root = made.remove(0);
    let fx = SpecFx { h, root, _dir: dir };
    fx.write_spec(PETS, PETS_V1);
    fx
}

impl SpecFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// Writes `text` to the workspace file `rel` outside the app.
    pub fn write_spec(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read_file(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// Opens the API Design window from `main` on `spec`; its label and window.
    pub fn api_design(&self, spec: Value) -> (String, Window) {
        let label = ok(
            self.main(),
            "window_open_api_design",
            json!({ "open": { "spec": spec } }),
        );
        let label = label.as_str().unwrap().to_owned();
        let w = self.window(&label);
        (label, w)
    }

    /// The window `label` once it exists (≤ 5 s).
    pub fn window(&self, label: &str) -> Window {
        let app = self.h.app.handle().clone();
        eventually(&format!("window {label}"), || app.get_webview_window(label))
    }

    /// Labels of the open `apidesign-*` windows.
    pub fn api_design_labels(&self) -> Vec<String> {
        let all = self.h.app.webview_windows();
        all.into_keys()
            .filter(|l| l.starts_with("apidesign-"))
            .collect()
    }
}

/// Polls `f` until it yields a value (≤ 5 s).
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

/// `^apidesign-[0-9A-HJKMNP-TV-Z]{26}$`
pub fn is_api_design_label(label: &str) -> bool {
    const ULID: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    label
        .strip_prefix("apidesign-")
        .is_some_and(|u| u.len() == 26 && u.chars().all(|c| ULID.contains(c)))
}

/// Whether `w` is still bound to an engine. MockRuntime keeps a destroyed window
/// registered, so a closed window is one whose commands no longer find its binding.
pub fn bound(w: &Window) -> bool {
    invoke(w, "env_list", json!({})).is_ok()
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) for an event matching `pred`; returns it.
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
