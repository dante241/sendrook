//! Acceptance of distribution and the in-app updater, black-box: the pure due rule of
//! `UpdateSettings`, the launch check, the manual check and the install through the
//! app's IPC on `MockRuntime` against a local release server signed with a throwaway
//! key (`sendrook_test_support::update`, never the internet), and the packaging
//! configuration files read from disk.
//!
//! The updater plugin gets its configuration through the context, the way only tests
//! do it: `plugins.updater` = `{pubkey, endpoints: [<local latest.json>],
//! dangerousInsecureTransportProtocol: true}`.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance m13::`.

#![allow(dead_code)]

mod check;
mod distribution;
mod install;
mod launch;
mod privacy;
mod settings;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_app::update::InstallOverride;
use sendrook_test_support::update::{RecordedRequest, UpdateKey, UpdateServer, latest_json};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder};

pub use crate::support::{Sink, Window, err, invoke, ok, on_window, read};

/// The version the local release server offers.
pub const NEW: &str = "9.9.9";
pub const NOTES: &str = "Faster sends.\n- Fixed a crash on close";
/// Path of the update artifact on the local server.
pub const ARTIFACT: &str = "sendrook-9.9.9-update.tar.gz";
pub const ARTIFACT_LEN: usize = 300_000;
pub const LATEST: &str = "latest.json";
pub const HOUR_MS: i64 = 3_600_000;
/// The URL the shipped configuration may call, and nothing else.
pub const RELEASE_URL: &str =
    "https://github.com/dante241/sendrook/releases/latest/download/latest.json";
pub const REPO_URL: &str = "https://github.com/dante241/sendrook";

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// The artifact bytes: deterministic, not all equal.
pub fn artifact() -> Vec<u8> {
    (0..ARTIFACT_LEN).map(|i| (i * 31 % 251) as u8).collect()
}

/// `app/src-tauri/<rel>` as JSON.
pub fn json_file(rel: &str) -> Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `(file name, text)` of every `tauri*.json` configuration of the app.
pub fn tauri_configs() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate::support::crate_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("tauri") && name.ends_with(".json") {
            out.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
    out
}

/// The repository root.
pub fn repo_root() -> PathBuf {
    crate::support::crate_dir()
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Runs `program args` in the repository root; `(exit code, stdout, stderr)`.
pub fn run_in_repo(program: &str, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(program)
        .args(args)
        .current_dir(repo_root())
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Standard base64 (padding optional, whitespace ignored).
pub fn b64_decode(s: &str) -> Vec<u8> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = T
            .iter()
            .position(|t| *t == c)
            .unwrap_or_else(|| panic!("not base64: {:?}", c as char)) as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

pub fn b64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.len();
        let v = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= n {
                out.push(T[(v >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

// ---------------------------------------------------------------- release server

/// A local release server, its signing key and a data dir the apps share.
pub struct Fx {
    pub server: UpdateServer,
    pub key: UpdateKey,
    pub data: tempfile::TempDir,
}

impl Fx {
    /// Server up, nothing served yet.
    pub fn new() -> Fx {
        Fx {
            server: tauri::async_runtime::block_on(UpdateServer::start()),
            key: UpdateKey::generate(),
            data: tempfile::tempdir().unwrap(),
        }
    }

    /// Server serving release `version` (notes [`NOTES`]) and its artifact, both
    /// signed with the configured key.
    pub fn with_release(version: &str) -> Fx {
        let fx = Fx::new();
        fx.release(version);
        fx
    }

    pub fn data_dir(&self) -> &Path {
        self.data.path()
    }

    /// Serves `latest.json` for `version` with the artifact signed by `signer`.
    pub fn release_signed_by(&self, version: &str, signer: &UpdateKey) {
        let bytes = artifact();
        let latest = latest_json(
            version,
            Some(NOTES),
            &self.server.url(ARTIFACT),
            &signer.sign(&bytes),
        );
        self.server
            .set(LATEST, 200, serde_json::to_vec(&latest).unwrap());
        self.server.set(ARTIFACT, 200, bytes);
    }

    pub fn release(&self, version: &str) {
        self.release_signed_by(version, &self.key);
    }

    /// The updater configuration of the app under test.
    pub fn updater_config(&self) -> Value {
        json!({
            "pubkey": self.key.pubkey(),
            "endpoints": [self.server.url(LATEST)],
            "dangerousInsecureTransportProtocol": true,
        })
    }

    /// A fresh app over this data dir with the local updater configured.
    pub fn app(&self) -> AppFx {
        AppFx::build(self.data_dir(), Some(self.updater_config()))
    }

    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.server.requests()
    }

    /// Requests to `path` (leading `/` ignored).
    pub fn hits(&self, path: &str) -> usize {
        self.requests()
            .iter()
            .filter(|r| r.path.trim_start_matches('/') == path)
            .count()
    }

    pub fn mark_path(&self) -> PathBuf {
        self.data_dir().join("update-check.json")
    }

    /// `last_check_ms` of `update-check.json`, if any.
    pub fn mark(&self) -> Option<i64> {
        let text = fs::read_to_string(self.mark_path()).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        v["last_check_ms"].as_i64()
    }

    pub fn set_mark(&self, ms: i64) {
        fs::write(
            self.mark_path(),
            serde_json::to_vec(&json!({ "last_check_ms": ms })).unwrap(),
        )
        .unwrap();
    }
}

// ---------------------------------------------------------------- app

/// The app on `MockRuntime` and its `main` window, released on drop.
pub struct AppFx {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
}

impl AppFx {
    /// The app over `data` with `plugins.updater` = `updater` (`None` = no updater).
    pub fn build(data: &Path, updater: Option<Value>) -> AppFx {
        let mut ctx = crate::context();
        let plugins = &mut ctx.config_mut().plugins.0;
        match updater {
            Some(cfg) => {
                plugins.insert("updater".into(), cfg);
            }
            None => {
                plugins.remove("updater");
            }
        }
        let app = sendrook_app::build_app(
            mock_builder(),
            sendrook_app::AppOptions {
                data_dir: data.to_path_buf(),
                transform_worker: Some(PathBuf::from(env!("CARGO_BIN_EXE_sendrook-app"))),
                secret_stores: sendrook_test_support::memory_stores(),
                mcp: sendrook_app::McpAppOptions::new(Arc::new(
                    sendrook_storage::MemoryStore::default(),
                )),
            },
        )
        .build(ctx)
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
        let main = match app.get_webview_window("main") {
            Some(w) => w,
            None => tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
                .build()
                .unwrap(),
        };
        AppFx { app, main }
    }

    /// The version of the running app.
    pub fn current_version(&self) -> String {
        self.app.package_info().version.to_string()
    }

    /// Runs the launch check to its end.
    pub fn check_on_launch(&self) {
        tauri::async_runtime::block_on(sendrook_app::update::check_on_launch(self.app.handle()))
            .unwrap();
    }

    /// `update://available` events delivered to `main` from now on.
    pub fn available(&self) -> Sink {
        on_window(&self.main, sendrook_app::update::UPDATE_AVAILABLE)
    }

    /// `settings_set` from `main` with `edit` applied to the current settings.
    pub fn set_settings(&self, edit: impl FnOnce(&mut Value)) {
        let snapshot = ok(&self.main, "settings_get", json!({}));
        let mut settings = snapshot["settings"].clone();
        edit(&mut settings);
        ok(
            &self.main,
            "settings_set",
            json!({ "settings": settings, "expectedRevision": snapshot["revision"] }),
        );
    }

    /// `updates.check = false`.
    pub fn turn_off_checks(&self) {
        self.set_settings(|s| s["updates"] = json!({ "check": false, "skipped_version": null }));
    }

    pub fn skip(&self, version: &str) {
        self.set_settings(|s| s["updates"] = json!({ "check": true, "skipped_version": version }));
    }

    /// Replaces install + restart with a hook recording the verified bytes.
    pub fn record_installs(&self) -> Arc<Mutex<Vec<Vec<u8>>>> {
        let got = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&got);
        self.app
            .manage(InstallOverride(Box::new(move |bytes: Vec<u8>| {
                store.lock().unwrap().push(bytes);
                Ok(())
            })));
        got
    }

    pub fn update_check(&self) -> Result<Value, Value> {
        invoke(&self.main, "update_check", json!({}))
    }

    /// `update_install` with a frontend channel.
    pub fn update_install(&self) -> Result<Value, Value> {
        invoke(
            &self.main,
            "update_install",
            json!({ "onProgress": "__CHANNEL__:4242" }),
        )
    }

    pub fn update_pending(&self) -> Value {
        ok(&self.main, "update_pending", json!({}))
    }
}

/// Lets late events arrive before asserting there were none.
pub fn quiet() {
    thread::sleep(Duration::from_millis(300));
}
