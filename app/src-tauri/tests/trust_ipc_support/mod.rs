//! Fixtures of the trust IPC tests: the app harness of the interop suite (re-exported),
//! the `team-api` parts (`team.rs`), and workspace `Trusting` (no git) built through
//! IPC: collection `C` (pre + post) → folder `F` (pre) → request `R`, trust revoked.

#![allow(dead_code)]

#[path = "../acceptance_m4c/support.rs"]
mod m4c;
mod team;

pub use m4c::*;
pub use team::*;

use std::fs;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::Listener;

pub struct Fx {
    pub h: Harness,
    _ws: WsDir,
    pub col: String,
    pub folder: String,
    pub req: String,
    pub hits: Arc<Mutex<usize>>,
}

/// `Trusting` with its scripts set, then trust revoked (state `unknown`).
pub fn fx() -> Fx {
    let h = harness();
    let ws = create_workspace(&h.main, "Trusting");
    let (base, hits) = fixture_server();
    let col = create(&h.main, json!("Workspace"), "Collection", "C");
    let folder = create(&h.main, json!({ "Collection": col }), "Folder", "F");
    let req = create(&h.main, json!({ "Folder": folder }), "Request", "R");
    let edit = json!({ "id": req, "edit": { "Url": format!("{base}/r") } });
    ok(&h.main, "request_edit", edit);
    let col_scripts = json!({ "pre_request": "const c = 1;", "post_response": "const d = 1;" });
    set_scripts(&h, &col, col_scripts);
    set_scripts(&h, &folder, json!({ "pre_request": "const f = 1;" }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "revoke" }),
    );
    Fx {
        h,
        _ws: ws,
        col,
        folder,
        req,
        hits,
    }
}

pub fn set_scripts(h: &Harness, id: &str, scripts: Value) -> Value {
    let rev = ok(&h.main, "item_config_get", json!({ "id": id }))["revision"].clone();
    let args = json!({ "id": id, "scripts": scripts, "expectedRevision": rev });
    ok(&h.main, "item_scripts_set", args)
}

/// Every capability file: `(file name, its JSON)`.
pub fn capabilities() -> Vec<(String, Value)> {
    let dir = crate_dir().join("capabilities");
    let mut out = vec![];
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let json = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            out.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                json,
            ));
        }
    }
    out
}

/// Permission identifiers of one capability.
pub fn permissions_of(cap: &Value) -> Vec<String> {
    let perms = cap["permissions"].as_array().unwrap().iter();
    perms
        .map(|p| {
            p.as_str()
                .unwrap_or_else(|| p["identifier"].as_str().unwrap_or_default())
        })
        .map(str::to_owned)
        .collect()
}

/// Permissions of the capabilities that list window `label`.
pub fn window_permissions(label: &str) -> Vec<String> {
    capabilities()
        .iter()
        .filter(|(_, c)| c["windows"].as_array().unwrap().iter().any(|w| w == label))
        .flat_map(|(_, c)| permissions_of(c))
        .collect()
}

/// Payloads of `event` from now on.
pub fn record(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let events = sink.clone();
    w.listen_any(event, move |e| {
        events
            .lock()
            .unwrap()
            .push(serde_json::from_str(e.payload()).unwrap());
    });
    sink
}

/// The first `Completed` response view among `events`, waiting up to 10 s.
pub fn completed(events: &Arc<Mutex<Vec<Value>>>) -> Value {
    for _ in 0..500 {
        let found = events
            .lock()
            .unwrap()
            .iter()
            .find_map(|v| v.get("Completed").cloned());
        if let Some(view) = found {
            return view;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("no Completed response event: {:?}", events.lock().unwrap());
}

pub fn send_args(id: impl serde::Serialize) -> Value {
    json!({ "tabId": "tab-1", "id": id, "promptAnswers": {}, "remember": false })
}

/// The only `_folder.yaml` under `root`.
pub fn folder_file(root: &std::path::Path) -> std::path::PathBuf {
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(d).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.file_name().is_some_and(|n| n == "_folder.yaml") {
                out.push(p);
            }
        }
    }
    let mut found = vec![];
    walk(root, &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}
