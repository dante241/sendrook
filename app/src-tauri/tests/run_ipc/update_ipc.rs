//! The in-app updater over IPC and through `sendrook_app::update`: the launch check
//! (daily mark, switch, skipped version, pending update), the manual check, the
//! install with its progress channel, and an app without updater configuration.
//! Every request goes to a local release server signed with a throwaway key.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_app::update::{InstallOverride, UPDATE_AVAILABLE, UpdateProgress};
use sendrook_test_support::update::{UpdateKey, UpdateServer, latest_json};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::test::{MockRuntime, mock_builder};

use crate::support::{Sink, Window, err, invoke, ok, on_window};

const NEW: &str = "9.9.9";
const NOTES: &str = "Faster sends.";
const LATEST: &str = "latest.json";
const ARTIFACT: &str = "sendrook-update.tar.gz";
const ARTIFACT_LEN: usize = 300_000;
const HOUR_MS: i64 = 3_600_000;
const HEADERS: [&str; 5] = [
    "host",
    "user-agent",
    "accept",
    "accept-encoding",
    "connection",
];

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn artifact() -> Vec<u8> {
    (0..ARTIFACT_LEN).map(|i| (i * 7 % 253) as u8).collect()
}

/// Lets late events arrive before asserting there were none.
fn quiet() {
    thread::sleep(Duration::from_millis(300));
}

/// A local release server, its signing key and the data dir the apps share.
struct Rel {
    server: UpdateServer,
    key: UpdateKey,
    data: tempfile::TempDir,
}

impl Rel {
    fn new() -> Rel {
        Rel {
            server: tauri::async_runtime::block_on(UpdateServer::start()),
            key: UpdateKey::generate(),
            data: tempfile::tempdir().unwrap(),
        }
    }

    fn with(version: &str) -> Rel {
        let rel = Rel::new();
        rel.release(version, &rel.key);
        rel
    }

    fn release(&self, version: &str, signer: &UpdateKey) {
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

    fn config(&self) -> Value {
        json!({
            "pubkey": self.key.pubkey(),
            "endpoints": [self.server.url(LATEST)],
            "dangerousInsecureTransportProtocol": true,
        })
    }

    fn app(&self) -> App {
        App::build(self.data.path(), Some(self.config()))
    }

    fn hits(&self, path: &str) -> usize {
        self.server
            .requests()
            .iter()
            .filter(|r| r.path.trim_start_matches('/') == path)
            .count()
    }

    fn mark_path(&self) -> std::path::PathBuf {
        self.data.path().join("update-check.json")
    }

    fn mark(&self) -> Option<i64> {
        let text = std::fs::read_to_string(self.mark_path()).ok()?;
        serde_json::from_str::<Value>(&text).ok()?["last_check_ms"].as_i64()
    }

    fn set_mark(&self, ms: i64) {
        std::fs::write(self.mark_path(), json!({ "last_check_ms": ms }).to_string()).unwrap();
    }
}

/// The app on `MockRuntime` with `plugins.updater` = `updater` (`None` removes it).
struct App {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
}

impl App {
    fn build(data: &Path, updater: Option<Value>) -> App {
        let mut ctx = crate::context();
        let plugins = &mut ctx.config_mut().plugins.0;
        match updater {
            Some(cfg) => plugins.insert("updater".into(), cfg),
            None => plugins.remove("updater"),
        };
        let app = sendrook_app::build_app(
            mock_builder(),
            sendrook_app::AppOptions {
                data_dir: data.to_path_buf(),
                transform_worker: Some(env!("CARGO_BIN_EXE_sendrook-app").into()),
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
        App { app, main }
    }

    fn version(&self) -> String {
        self.app.package_info().version.to_string()
    }

    fn check_on_launch(&self) {
        tauri::async_runtime::block_on(sendrook_app::update::check_on_launch(self.app.handle()))
            .unwrap();
    }

    fn available(&self) -> Sink {
        on_window(&self.main, UPDATE_AVAILABLE)
    }

    fn updates(&self, updates: Value) {
        let snap = ok(&self.main, "settings_get", json!({}));
        let mut settings = snap["settings"].clone();
        settings["updates"] = updates;
        ok(
            &self.main,
            "settings_set",
            json!({ "settings": settings, "expectedRevision": snap["revision"] }),
        );
    }

    fn installs(&self) -> Arc<Mutex<Vec<Vec<u8>>>> {
        let got = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&got);
        self.app.manage(InstallOverride(Box::new(move |bytes| {
            store.lock().unwrap().push(bytes);
            Ok(())
        })));
        got
    }

    fn check(&self) -> Result<Value, Value> {
        invoke(&self.main, "update_check", json!({}))
    }

    fn install(&self) -> Result<Value, Value> {
        invoke(
            &self.main,
            "update_install",
            json!({ "onProgress": "__CHANNEL__:7" }),
        )
    }

    fn pending(&self) -> Value {
        ok(&self.main, "update_pending", json!({}))
    }

    /// `update::install` with a channel collecting every progress message.
    fn install_collecting(&self) -> (Result<(), Value>, Vec<Value>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let channel = Channel::<UpdateProgress>::new(move |body: InvokeResponseBody| {
            let v: Value = body.deserialize().expect("progress json");
            sink.lock().unwrap().push(v);
            Ok(())
        });
        let res = tauri::async_runtime::block_on(sendrook_app::update::install(
            self.app.handle(),
            channel,
        ))
        .map_err(|e| serde_json::to_value(e).unwrap());
        let seen = seen.lock().unwrap().clone();
        (res, seen)
    }
}

fn assert_reason(e: &Value) {
    let reason = e["detail"]["reason"].as_str().unwrap_or_default();
    assert!(!reason.trim().is_empty(), "no detail.reason: {e}");
}

// ---------------------------------------------------------------- launch check

#[test]
fn ac02_a_b_h_launch_check_asks_once_tells_main_marks_and_keeps_pending() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    assert!(h.pending().is_null(), "pending before any check");
    let events = h.available();
    let start = now_ms();
    h.check_on_launch();
    let end = now_ms();
    assert_eq!(rel.hits(LATEST), 1, "{:?}", rel.server.requests());
    let e = events.wait(UPDATE_AVAILABLE, |v| v["version"] == NEW);
    assert_eq!(e["current_version"], h.version(), "{e}");
    assert_eq!(e["notes"], NOTES, "{e}");
    let mark = rel.mark().expect("update-check.json with last_check_ms");
    assert!(
        (start..=end).contains(&mark),
        "{mark} not in [{start}, {end}]"
    );
    let p = h.pending();
    assert_eq!(p["version"], NEW, "{p}");
    assert_eq!(p["current_version"], h.version(), "{p}");
    assert_eq!(p["notes"], NOTES, "{p}");
}

#[test]
fn ac02_c_relaunch_within_a_day_makes_no_request() {
    let rel = Rel::with(NEW);
    drop({
        let h = rel.app();
        h.check_on_launch();
        h
    });
    let h = rel.app();
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(rel.hits(LATEST), 1, "{:?}", rel.server.requests());
    assert!(events.all().is_empty(), "{:?}", events.all());
}

#[test]
fn ac02_d_switch_off_makes_no_request_and_keeps_the_mark() {
    let rel = Rel::with(NEW);
    let old = now_ms() - 30 * HOUR_MS;
    rel.set_mark(old);
    let h = rel.app();
    h.updates(json!({ "check": false, "skipped_version": null }));
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert!(
        rel.server.requests().is_empty(),
        "{:?}",
        rel.server.requests()
    );
    assert_eq!(rel.mark(), Some(old), "mark changed while switched off");
    assert!(events.all().is_empty(), "{:?}", events.all());
}

#[test]
fn ac02_e_mark_25_hours_old_checks_once() {
    let rel = Rel::with(NEW);
    rel.set_mark(now_ms() - 25 * HOUR_MS);
    let h = rel.app();
    h.check_on_launch();
    assert_eq!(rel.hits(LATEST), 1, "{:?}", rel.server.requests());
}

#[test]
fn ac02_f_running_or_skipped_version_checks_without_event() {
    let rel = Rel::new();
    let h = rel.app();
    rel.release(&h.version(), &rel.key);
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(rel.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
    assert!(h.pending().is_null());

    let rel = Rel::with(NEW);
    let h = rel.app();
    h.updates(json!({ "check": true, "skipped_version": NEW }));
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(rel.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
}

#[test]
fn ac02_g_server_error_is_silent_and_still_marks() {
    let rel = Rel::new();
    rel.server.set(LATEST, 500, b"boom".to_vec());
    let h = rel.app();
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(rel.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
    assert!(
        rel.mark().is_some(),
        "mark not written after a failed check"
    );
    assert!(h.pending().is_null());
    drop(h);
    rel.app().check_on_launch();
    assert_eq!(rel.hits(LATEST), 1, "checked again within a day");
}

// ---------------------------------------------------------------- privacy

#[test]
fn ac03_b_c_d_check_is_one_bare_get_and_never_downloads() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    h.check().expect("update_check");
    quiet();
    let reqs = rel.server.requests();
    assert_eq!(reqs.len(), 1, "{reqs:?}");
    let r = &reqs[0];
    assert_eq!(r.method, "GET");
    assert_eq!(r.path.trim_start_matches('/'), LATEST, "{r:?}");
    assert!(r.query.as_deref().unwrap_or("").is_empty(), "{r:?}");
    assert_eq!(r.body_len, 0, "{r:?}");
    for (name, _) in &r.headers {
        let lower = name.to_ascii_lowercase();
        assert!(HEADERS.contains(&lower.as_str()), "header {name}: {r:?}");
    }
    assert_eq!(rel.hits(ARTIFACT), 0);
}

// ---------------------------------------------------------------- manual check

#[test]
fn ac04_a_manual_check_ignores_switch_and_recent_mark() {
    let rel = Rel::with(NEW);
    rel.set_mark(now_ms() - 60_000);
    let h = rel.app();
    h.updates(json!({ "check": false, "skipped_version": null }));
    let info = h.check().expect("update_check");
    assert_eq!(rel.hits(LATEST), 1);
    assert_eq!(info["version"], NEW, "{info}");
    assert_eq!(info["current_version"], h.version(), "{info}");
    assert_eq!(info["notes"], NOTES, "{info}");
    assert!(
        info["date"].as_str().is_some_and(|d| !d.is_empty()),
        "{info}"
    );
}

#[test]
fn ac04_b_up_to_date_is_null() {
    let rel = Rel::new();
    let h = rel.app();
    rel.release(&h.version(), &rel.key);
    assert_eq!(h.check().expect("update_check"), Value::Null);
}

#[test]
fn ac04_c_manual_check_offers_the_skipped_version() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    h.updates(json!({ "check": true, "skipped_version": NEW }));
    let info = h.check().expect("update_check");
    assert_eq!(info["version"], NEW, "{info}");
}

#[test]
fn ac04_d_server_down_or_broken_manifest_is_check_failed() {
    let rel = Rel::new();
    let config = rel.config();
    let data = tempfile::tempdir().unwrap();
    drop(rel);
    let h = App::build(data.path(), Some(config));
    let e = h.check().expect_err("server down");
    assert_eq!(e["code"], "update.check_failed", "{e}");
    assert_reason(&e);

    let rel = Rel::new();
    rel.server.set(LATEST, 200, br#"{"oops":1}"#.to_vec());
    let e = rel.app().check().expect_err("broken latest.json");
    assert_eq!(e["code"], "update.check_failed", "{e}");
    assert_reason(&e);
}

#[test]
fn ac04_g_app_without_updater_config_answers_coded() {
    let data = tempfile::tempdir().unwrap();
    let h = App::build(data.path(), None);
    let e = h.check().expect_err("no updater");
    assert_eq!(e["code"], "update.check_failed", "{e}");
    let e = h.install().expect_err("no updater");
    assert_eq!(e["code"], "update.check_failed", "{e}");
    assert!(h.pending().is_null());
    h.check_on_launch();
    assert!(h.pending().is_null());
}

// ---------------------------------------------------------------- install

#[test]
fn ac05_a_b_install_hands_the_served_bytes_over_and_reports_progress() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    let installs = h.installs();
    h.check().expect("update_check");
    let (res, progress) = h.install_collecting();
    res.expect("install");
    let got = installs.lock().unwrap();
    assert_eq!(got.len(), 1, "installer called {} times", got.len());
    assert_eq!(got[0].len(), ARTIFACT_LEN);
    assert!(
        got[0] == artifact(),
        "installed bytes differ from the artifact"
    );
    let downloaded: Vec<u64> = progress
        .iter()
        .map(|p| p["downloaded"].as_u64().expect("downloaded"))
        .collect();
    assert!(
        downloaded.windows(2).all(|w| w[0] <= w[1]),
        "decreasing: {downloaded:?}"
    );
    assert_eq!(downloaded.last(), Some(&(ARTIFACT_LEN as u64)));
    for p in &progress {
        assert_eq!(p["total"], json!(ARTIFACT_LEN), "{p}");
    }
}

#[test]
fn ac05_a_install_over_ipc_with_a_frontend_channel() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    let installs = h.installs();
    h.check().expect("update_check");
    h.install().expect("update_install");
    let got = installs.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert!(got[0] == artifact());
}

#[test]
fn ac05_c_install_before_any_check_is_not_pending() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    h.installs();
    let e = err(
        &h.main,
        "update_install",
        json!({ "onProgress": "__CHANNEL__:7" }),
    );
    assert_eq!(e["code"], "update.not_pending", "{e}");
}

#[test]
fn ac05_d_foreign_signature_is_refused_before_install() {
    let rel = Rel::new();
    rel.release(NEW, &UpdateKey::generate());
    let h = rel.app();
    let installs = h.installs();
    h.check().expect("update_check");
    let (res, _) = h.install_collecting();
    let e = res.expect_err("foreign signature");
    assert_eq!(e["code"], "update.signature_invalid", "{e}");
    assert!(installs.lock().unwrap().is_empty(), "installer called");
}

#[test]
fn ac05_e_missing_artifact_is_install_failed() {
    let rel = Rel::with(NEW);
    rel.server.set(ARTIFACT, 404, b"not found".to_vec());
    let h = rel.app();
    let installs = h.installs();
    h.check().expect("update_check");
    let e = h.install().expect_err("artifact 404");
    assert_eq!(e["code"], "update.install_failed", "{e}");
    assert_reason(&e);
    assert!(installs.lock().unwrap().is_empty());
}

#[test]
fn ac05_f_shipped_configs_never_allow_plain_http() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("tauri") && name.ends_with(".json") {
            seen += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains("dangerousInsecureTransportProtocol"),
                "{name} allows insecure transport"
            );
        }
    }
    assert!(seen >= 1, "no tauri*.json in {}", dir.display());
}

#[test]
fn ac05_h_install_after_the_launch_check_needs_no_manual_check() {
    let rel = Rel::with(NEW);
    let h = rel.app();
    let installs = h.installs();
    let events = h.available();
    h.check_on_launch();
    events.wait(UPDATE_AVAILABLE, |v| v["version"] == NEW);
    h.install().expect("update_install after the launch check");
    let got = installs.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert!(got[0] == artifact());
}
