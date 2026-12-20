//! Assistant commands over IPC on the real engine: `MockRuntime`, a workspace in
//! `main`, and the engine's fake provider P on the Ollama wire (no key needed), set
//! through `settings_set`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-21.c | `ac21_c_stream_reaches_only_the_calling_window` |
//! | AC-21.d | `ac21_d_cancel_ends_the_stream_and_a_second_send_is_busy` |
//! | AC-21.d | `ac21_d_a_finished_send_frees_the_window_for_the_next` |
//! | AC-21.e | `ac21_e_unknown_preview_is_a_coded_ipc_error` |
//! | AC-21.f | `ac21_f_closing_the_calling_window_cancels_and_frees_its_slot` |
//! | AC-27.d, AC-35.b, AC-35.d | `ac35_b_settings_window_works_on_the_main_workspace` |
//!
//! AC-21.a/b (registration, capabilities) are covered elsewhere. AC-21.f: P exposes no
//! connection state, so "the stream is cancelled" is shown by the pending `ai_send` of
//! the closed window resolving long before P's stall would end. The window closes
//! through `window_close`, the close path the UI takes: `MockRuntime` never emits
//! `WindowEvent::Destroyed`, so Tauri keeps label `main` registered and refuses to
//! build another window under it (`WindowLabelAlreadyExists`). The free slot is shown
//! by that same `main` label, bound to a new workspace, sending without `ai.busy`.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_test_support::ai::{FakeFormat, FakeProvider, FakeScript, Stall};
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use crate::support::{Window, WsDir, build_mock_app, create_workspace, err, invoke, ok, record};

mod agent;

/// Upper bound of every wait of this module.
const WAIT: Duration = Duration::from_secs(5);
/// P's pause after the first delta: far beyond [`WAIT`], and below the default
/// 60 s stream idle timeout (`DEFAULT_IDLE_SECS` in `crates/model/src/ai.rs`).
const STALL_MS: u64 = 30_000;
/// A second window label of the default capability (a listener only).
const OTHER: &str = "workspace-01ARZ3NDEKTSV4RRFFQ69G5FAV";
/// The ending events of a stream (`AiEvent::{Done, Failed, Cancelled}`, tag `type`).
const ENDINGS: [&str; 3] = ["done", "failed", "cancelled"];

type Events = std::sync::Arc<std::sync::Mutex<Vec<Value>>>;

/// Payloads of `event` delivered to window `w`, from a listener confirmed live.
fn on_window(w: &Window, event: &str) -> Events {
    record(w, event)
}

fn all(events: &Events) -> Vec<Value> {
    events.lock().unwrap().clone()
}

/// Polls `f` until it yields a value (≤ [`WAIT`]).
fn eventually<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Waits for an event of `events` whose `type` is `kind`.
fn typed(events: &Events, kind: &str) -> Value {
    eventually(&format!("{kind} in {:?}", all(events)), || {
        all(events).into_iter().find(|v| v["type"] == kind)
    })
}

fn endings(events: &Events) -> Vec<Value> {
    (all(events).into_iter())
        .filter(|v| ENDINGS.iter().any(|k| v["type"] == *k))
        .collect()
}

/// Provider P on the Ollama wire running `stall` (default deltas of `FakeScript`).
fn provider(stall: Stall) -> FakeProvider {
    tauri::async_runtime::block_on(FakeProvider::start(FakeScript {
        format: FakeFormat::Ollama,
        stall,
        ..FakeScript::default()
    }))
}

/// Turns Ollama on with base `base` and model `m-1` through `settings_set`.
fn ollama_on(w: &Window, base: &str) {
    let snap = ok(w, "settings_get", json!({}));
    let mut settings = snap["settings"].clone();
    settings["ai"] = json!({
        "provider": "ollama",
        "ollama": { "base_url": base, "models": ["m-1"] },
    });
    ok(
        w,
        "settings_set",
        json!({ "settings": settings, "expectedRevision": snap["revision"] }),
    );
}

/// `ai_prepare` of a question about nothing from `w`; the preview id.
fn prepare(w: &Window) -> String {
    let ask = json!({
        "request_id": null, "snapshot_id": null, "include_body": false,
        "include_error": false, "question": "hi", "locale": "en",
    });
    let preview = ok(w, "ai_prepare", json!({ "ask": ask }));
    preview["preview_id"].as_str().unwrap().to_owned()
}

fn send_args(preview: &str, stream: &str) -> Value {
    json!({ "previewId": preview, "streamId": stream })
}

/// `ai_send` from `w` on its own thread; the IPC result arrives on the receiver.
fn send_in_background(w: &Window, args: Value) -> mpsc::Receiver<Result<Value, Value>> {
    let (tx, rx) = mpsc::channel();
    let w = w.clone();
    thread::spawn(move || {
        let _ = tx.send(invoke(&w, "ai_send", args));
    });
    rx
}

/// A bare window `label` with no workspace.
fn window(app: &App<MockRuntime>, label: &str) -> Window {
    tauri::WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .unwrap()
}

/// The app with a workspace in `main` and Ollama on against P.
struct Fx {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    p: FakeProvider,
    _ws: WsDir,
    _data: tempfile::TempDir,
}

fn fx(stall: Stall) -> Fx {
    let data = tempfile::tempdir().unwrap();
    let (app, main) = build_mock_app(data.path());
    let ws = create_workspace(&main, "Shop");
    let p = provider(stall);
    ollama_on(&main, &p.base_url());
    Fx {
        app,
        main,
        p,
        _ws: ws,
        _data: data,
    }
}

/// The Settings window is bound to the engine without a workspace; its key state,
/// `secret_set`, model list and connection test act on the workspace in `main` (P on
/// the Ollama wire). No key is written: the OS keychain behind the app is the user's.
#[test]
fn ac35_b_settings_window_works_on_the_main_workspace() {
    let fx = fx(Stall::None);
    ok(
        &fx.main,
        "window_open_settings",
        json!({ "section": "assistant" }),
    );
    let settings = fx.app.get_webview_window("settings").unwrap();
    let ollama = json!({ "provider": "ollama" });

    assert_eq!(ok(&settings, "ai_key_state", ollama.clone()), false);
    // Reaching the workspace check of the key proves a session; nothing is stored.
    let scope = json!({ "type": "globals" });
    let refused = err(
        &settings,
        "secret_set",
        json!({ "scope": scope, "key": "absent", "value": "x" }),
    );
    assert_eq!(refused["code"], "secret.not_secret", "{refused}");

    let models = ok(&settings, "ai_models", ollama.clone());
    assert_eq!(models["discovered"], json!(["m-a", "m-b"]), "{models}");
    assert_eq!(models["warnings"], json!([]), "{models}");
    let connection = ok(&settings, "ai_test_connection", ollama);
    assert_eq!(connection, json!({ "model": "m-1", "status": 200 }));
    assert_eq!(fx.p.requests().len(), 2, "{:?}", fx.p.requests());
}

#[test]
fn ac21_c_stream_reaches_only_the_calling_window() {
    let fx = fx(Stall::None);
    let other = window(&fx.app, OTHER);
    let mine = on_window(&fx.main, "ai://s1");
    let theirs = on_window(&other, "ai://s1");
    let preview = prepare(&fx.main);
    let r = invoke(&fx.main, "ai_send", send_args(&preview, "s1"));
    assert_eq!(r, Ok(Value::Null));
    // `ai_send` resolves once its one ending event went out (› IPC).
    let got = all(&mine);
    assert_eq!(endings(&mine).len(), 1, "{got:?}");
    let (last, before) = got.split_last().expect("no ai://s1 event");
    assert_eq!(last["type"], "done", "{got:?}");
    assert!(!before.is_empty(), "no delta before done: {got:?}");
    assert!(before.iter().all(|v| v["type"] == "delta"), "{got:?}");
    assert!(all(&theirs).is_empty(), "{:?}", all(&theirs));
}

#[test]
fn ac21_d_cancel_ends_the_stream_and_a_second_send_is_busy() {
    let fx = fx(Stall::MidStream(STALL_MS));
    let sink = on_window(&fx.main, "ai://s1");
    let (first, second) = (prepare(&fx.main), prepare(&fx.main));
    let streaming = send_in_background(&fx.main, send_args(&first, "s1"));
    typed(&sink, "delta");

    let busy = err(&fx.main, "ai_send", send_args(&second, "s2"));
    assert_eq!(busy["code"], "ai.busy", "{busy}");

    ok(&fx.main, "ai_cancel", json!({ "streamId": "s1" }));
    typed(&sink, "cancelled");
    let r = streaming
        .recv_timeout(WAIT)
        .expect("ai_send never resolved");
    assert_eq!(r, Ok(Value::Null));
    let ends = endings(&sink);
    assert_eq!(ends.len(), 1, "{:?}", all(&sink));
    assert_eq!(ends[0]["type"], "cancelled", "{:?}", all(&sink));
}

#[test]
fn ac21_d_a_finished_send_frees_the_window_for_the_next() {
    let fx = fx(Stall::None);
    let (first, second) = (prepare(&fx.main), prepare(&fx.main));
    for (preview, stream) in [(first, "s1"), (second, "s2")] {
        let sink = on_window(&fx.main, &format!("ai://{stream}"));
        let sent = invoke(&fx.main, "ai_send", send_args(&preview, stream));
        assert_eq!(sent, Ok(Value::Null), "{stream}");
        typed(&sink, "done");
    }
}

#[test]
fn ac21_e_unknown_preview_is_a_coded_ipc_error() {
    let fx = fx(Stall::None);
    let sink = on_window(&fx.main, "ai://s2");
    let e = err(&fx.main, "ai_send", send_args("nope", "s2"));
    assert_eq!(e["code"], "ai.preview_expired", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    assert_eq!(e["detail"], json!({}), "{e}");
    // An error before the request is on the wire comes with no event (› IPC, D16).
    thread::sleep(Duration::from_millis(300));
    assert!(all(&sink).is_empty(), "{:?}", all(&sink));
    assert!(fx.p.requests().is_empty());
}

#[test]
fn ac21_f_closing_the_calling_window_cancels_and_frees_its_slot() {
    let fx = fx(Stall::MidStream(STALL_MS));
    let sink = on_window(&fx.main, "ai://s1");
    let preview = prepare(&fx.main);
    let pending = send_in_background(&fx.main, send_args(&preview, "s1"));
    typed(&sink, "delta");

    ok(&fx.main, "window_close", json!({}));
    // P pauses STALL_MS after the first delta: an answer within WAIT means the close
    // ended the stream.
    let r = pending
        .recv_timeout(WAIT)
        .expect("stream of the closed window still runs");
    assert_eq!(r, Ok(Value::Null));

    // The closed window is unbound; label `main` gets a workspace again.
    let again = fx.main.clone();
    let _ws = create_workspace(&again, "Again");
    let quick = provider(Stall::None);
    ollama_on(&again, &quick.base_url());
    let sink = on_window(&again, "ai://s3");
    let preview = prepare(&again);
    let r = invoke(&again, "ai_send", send_args(&preview, "s3"));
    assert_eq!(r, Ok(Value::Null));
    typed(&sink, "done");
}
