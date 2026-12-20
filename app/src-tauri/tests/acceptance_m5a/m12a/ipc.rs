//! The assistant commands through IPC on `MockRuntime` with the real engine and the
//! engine's fake provider P (Ollama wire: no key): registration (`collect_commands!`,
//! `build.rs`, `tests/contract.rs`, `bindings.ts`), capabilities, the reply stream
//! `ai://<stream_id>` to the calling window only, cancel, one stream per window, a
//! coded IPC error, and the slot of a window freed when it closes (`window_close`;
//! label `main` then streams again).
//!
//! | Clause | Test |
//! |---|---|
//! | AC-21.a | `ac21_a_commands_registered_bound_and_thin` |
//! | AC-21.b | `ac21_b_capabilities_hold_exactly_the_ai_permissions` |
//! | AC-21.c | `ac21_c_stream_reaches_only_the_calling_window` |
//! | AC-21.d | `ac21_d_cancel_and_one_stream_per_window` |
//! | AC-21.e | `ac21_e_unknown_preview_is_a_coded_error` |
//! | AC-21.f | `ac21_f_closing_the_window_frees_its_stream` |

use std::collections::BTreeSet;
use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sendrook_test_support::ai::{FakeFormat, FakeProvider, FakeScript, Stall};
use serde_json::{Value, json};

use crate::support::{
    AppFx, Sink, Window, WsDir, app, commands_in_source, crate_dir, create_workspace, err, invoke,
    ok, on_window, read,
};

/// › IPC: the 9 commands and the start of their TS call (the agent adds `ai_continue`
/// and `ai_conversation_end`).
const COMMANDS: [(&str, &str); 9] = [
    ("ai_prepare", "aiPrepare: (ask: AiAsk"),
    ("ai_send", "aiSend: (previewId: string, streamId: string"),
    ("ai_cancel", "aiCancel: (streamId: string"),
    ("ai_key_state", "aiKeyState: (provider: AiProvider"),
    ("ai_open_request", "aiOpenRequest: (request: "),
    ("ai_models", "aiModels: (provider: AiProvider"),
    (
        "ai_test_connection",
        "aiTestConnection: (provider: AiProvider",
    ),
    ("ai_continue", "aiContinue: (conversationId: string"),
    (
        "ai_conversation_end",
        "aiConversationEnd: (conversationId: string",
    ),
];

/// › IPC: the permissions of `capabilities/settings.json`.
const SETTINGS_AI: [&str; 3] = [
    "allow-ai-key-state",
    "allow-ai-models",
    "allow-ai-test-connection",
];

/// A second window label of the default capability.
const OTHER: &str = "workspace-01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn capability(file: &str) -> Value {
    serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap()
}

fn ai_permissions(v: &Value) -> BTreeSet<String> {
    (v["permissions"].as_array().unwrap().iter())
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_owned(),
        })
        .filter(|p| p.starts_with("allow-ai-"))
        .collect()
}

/// Provider P on the Ollama wire running `stall`.
fn provider(stall: Stall) -> FakeProvider {
    tauri::async_runtime::block_on(FakeProvider::start(FakeScript {
        format: FakeFormat::Ollama,
        stall,
        ..FakeScript::default()
    }))
}

/// Turns Ollama on with base `base` and models `["m-1"]` through `settings_set`.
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

fn typed(sink: &Sink, kind: &str) -> Value {
    sink.wait(kind, |v| v["type"] == kind)
}

/// The app with a workspace in `main` and Ollama on against P.
struct Fx {
    h: AppFx,
    _ws: WsDir,
    p: FakeProvider,
}

fn fx(stall: Stall) -> Fx {
    let h = app();
    let ws = create_workspace(&h.main, "Shop");
    let p = provider(stall);
    ollama_on(&h.main, &p.base_url());
    Fx { h, _ws: ws, p }
}

/// A bare second window `label` (a listener only: it holds no workspace).
fn listener_window(h: &AppFx, label: &str) -> Window {
    tauri::WebviewWindowBuilder::new(&*h.app, label, Default::default())
        .build()
        .unwrap()
}

#[test]
fn ac21_a_commands_registered_bound_and_thin() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let bindings = read("../ui/src/lib/bindings.ts");
    let src = read("src/commands/ai.rs");
    let found = commands_in_source();
    for (cmd, ts) in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs COMMANDS lacks {cmd}"
        );
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "tests/contract.rs lacks {cmd}"
        );
        assert!(bindings.contains(ts), "bindings.ts lacks {ts}");
        assert!(
            src.contains(&format!("fn {cmd}")),
            "{cmd} not in commands/ai.rs"
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    for name in [
        "AiAsk",
        "AiPreview",
        "AiEvent",
        "AiProvider",
        "AiModels",
        "AiConnection",
    ] {
        assert!(
            bindings.contains(&format!("export type {name} ")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac21_b_capabilities_hold_exactly_the_ai_permissions() {
    let want: BTreeSet<String> = COMMANDS
        .iter()
        .map(|(cmd, _)| format!("allow-{}", cmd.replace('_', "-")))
        .collect();
    assert_eq!(
        ai_permissions(&capability("default.json")),
        want,
        "default.json"
    );
    let settings: BTreeSet<String> = SETTINGS_AI.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        ai_permissions(&capability("settings.json")),
        settings,
        "settings.json"
    );
    for entry in fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if ["default.json", "settings.json"].contains(&name.as_str()) {
            continue;
        }
        let others = ai_permissions(&capability(&name));
        assert!(others.is_empty(), "{name} has {others:?}");
    }
}

#[test]
fn ac21_c_stream_reaches_only_the_calling_window() {
    let fx = fx(Stall::None);
    let other = listener_window(&fx.h, OTHER);
    let mine = on_window(&fx.h.main, "ai://s1");
    let theirs = on_window(&other, "ai://s1");
    let preview = prepare(&fx.h.main);
    ok(&fx.h.main, "ai_send", send_args(&preview, "s1"));
    let done = typed(&mine, "done");
    assert_eq!(done["result"]["text"], "Hello", "{done}");
    let deltas: Vec<Value> = (mine.all().into_iter())
        .filter(|v| v["type"] == "delta")
        .map(|v| v["text"].clone())
        .collect();
    assert_eq!(deltas, [json!("Hel"), json!("lo")]);
    thread::sleep(Duration::from_secs(1));
    assert!(theirs.all().is_empty(), "{:?}", theirs.all());
    assert_eq!(fx.p.requests().len(), 1);
}

#[test]
fn ac21_d_cancel_and_one_stream_per_window() {
    let fx = fx(Stall::MidStream(2500));
    let sink = on_window(&fx.h.main, "ai://s1");
    let (first, second) = (prepare(&fx.h.main), prepare(&fx.h.main));
    let main = fx.h.main.clone();
    let streaming = thread::spawn(move || invoke(&main, "ai_send", send_args(&first, "s1")));
    typed(&sink, "delta");
    let busy = err(&fx.h.main, "ai_send", send_args(&second, "s2"));
    assert_eq!(busy["code"], "ai.busy", "{busy}");
    let cancelled = ok(&fx.h.main, "ai_cancel", json!({ "streamId": "s1" }));
    assert_eq!(cancelled, json!(true));
    let end = typed(&sink, "cancelled");
    assert_eq!(end["text"], "Hel", "{end}");
    let r = streaming.join().unwrap();
    assert!(r.is_ok(), "{r:?}");
    assert!(
        sink.all().iter().all(|v| v["type"] != "failed"),
        "{:?}",
        sink.all()
    );
}

#[test]
fn ac21_e_unknown_preview_is_a_coded_error() {
    let fx = fx(Stall::None);
    let e = err(&fx.h.main, "ai_send", send_args("nope", "s2"));
    assert_eq!(e["code"], "ai.preview_expired", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    assert_eq!(e["detail"], json!({}), "{e}");
    assert!(fx.p.requests().is_empty());
}

#[test]
fn ac21_f_closing_the_window_frees_its_stream() {
    // P pauses 30 s after the first delta, far beyond the 5 s the close may take and
    // below the 60 s default stream idle timeout.
    let fx = fx(Stall::MidStream(30_000));
    let sink = on_window(&fx.h.main, "ai://s1");
    let preview = prepare(&fx.h.main);
    let sender = fx.h.main.clone();
    let (tx, pending) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(invoke(&sender, "ai_send", send_args(&preview, "s1")));
    });
    typed(&sink, "delta");
    // `MockRuntime` never emits `WindowEvent::Destroyed`: Tauri keeps label `main`
    // registered (no new window can take it) and the destroy path never releases the
    // window. The window closes through `window_close`, the UI's path, which releases
    // it; the same `main` handle, bound to a new workspace, stands for the new window.
    ok(&fx.h.main, "window_close", json!({}));
    let r = pending
        .recv_timeout(Duration::from_secs(5))
        .expect("stream of the closed window still runs");
    assert!(r.is_ok(), "{r:?}");

    let again = fx.h.main.clone();
    let _ws = create_workspace(&again, "Again");
    let quick = provider(Stall::None);
    ollama_on(&again, &quick.base_url());
    let sink = on_window(&again, "ai://s3");
    let preview = prepare(&again);
    let r = invoke(&again, "ai_send", send_args(&preview, "s3"));
    assert!(r.is_ok(), "{r:?}");
    let done = typed(&sink, "done");
    assert_eq!(done["result"]["text"], "Hello", "{done}");
}
