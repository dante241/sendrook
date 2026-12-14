//! MCP sessions over stdio: the workspace trust gate and its census, the split command
//! line, the clean environment, `cwd` inside the root, spawn failures, early exit and the
//! close sequence (stdin, then the process group, then a kill).

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    CloseBy, McpCall, McpCallKind, McpEra, McpTransport, MessageDir, MessageKind, SendContext,
    UntrustedScripts,
};
use serde_json::Value;

use crate::grpc_services::rpc_fx::*;

/// `echo_env {name}` on the session open in `tab`: the variable as the server sees it.
async fn echo_env(engine: &Engine, tab: &str, name: &str) -> String {
    let call = McpCall {
        kind: McpCallKind::Tool,
        name: "echo_env".into(),
        arguments: serde_json::json!({ "name": name }).to_string(),
    };
    let r = engine
        .mcp_call(tab, call, &SendContext::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("echo_env failed: {} {:?}", e.code(), e.args()));
    let v: Value = serde_json::from_str(&r.result_json).unwrap();
    v["content"][0]["text"].as_str().unwrap().to_string()
}

fn with_mode(untrusted_scripts: UntrustedScripts) -> SendContext {
    SendContext {
        untrusted_scripts,
        ..SendContext::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_command_split_in_posix_words_without_a_shell() {
    let probe = probe();
    // Single quotes this time (the probe folder has a space): the quotes are removed and
    // `$HOME` stays literal, since no shell runs the line.
    let line = format!("node '{}' --era legacy '$HOME'", probe.script.display());
    let fx = rpc_with(|ws, ids| set_command(ws, ids.local_tools, &line)).await;
    let at = Instant::now();
    let mut live = fx.live("t", fx.ids.local_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    assert!(at.elapsed() <= WAIT, "{:?}", at.elapsed());
    let started = probe.started().await;
    assert_eq!(
        started["argv"],
        serde_json::json!([
            probe.script.display().to_string(),
            "--era",
            "legacy",
            "$HOME"
        ])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_command_line_is_interpolated() {
    // Spec, "Làm rõ cho T12": the stdio command is interpolated before the argv split.
    let probe = probe();
    let line = probe.command("--era legacy --who {{who}}");
    let fx = rpc_with(|ws, ids| set_command(ws, ids.local_tools, &line)).await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let started = probe.started().await;
    assert_eq!(
        started["argv"],
        serde_json::json!([
            probe.script.display().to_string(),
            "--era",
            "legacy",
            "--who",
            "Sendrook"
        ])
    );
}

/// The variables AC-12 keeps from the parent process on Unix (besides `PATH`).
const KEPT: [&str; 4] = ["HOME", "USER", "LANG", "TMPDIR"];

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_env_holds_only_the_kept_variables_and_the_interpolated_ones() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    // `FIXTURE_TOKEN: {{apiKey}}` reaches the server interpolated.
    assert_eq!(echo_env(&fx.engine, "t", "FIXTURE_TOKEN").await, API_KEY);
    #[cfg(unix)]
    for name in KEPT {
        if let Ok(value) = std::env::var(name) {
            assert_eq!(echo_env(&fx.engine, "t", name).await, value, "{name}");
        }
    }
    // Any other variable of the test process stays out (AC-12: "env chỉ có …").
    let windows_kept = [
        "SystemRoot",
        "ComSpec",
        "PATHEXT",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ];
    let other = std::env::vars()
        .map(|(k, _)| k)
        .find(|k| {
            // `__…` names (macOS `__CF_USER_TEXT_ENCODING`) may be set by the OS itself.
            k != "PATH"
                && k != "FIXTURE_TOKEN"
                && !k.starts_with("__")
                && !KEPT.contains(&k.as_str())
                && !windows_kept.iter().any(|w| w.eq_ignore_ascii_case(k))
        })
        .expect("the test process has some other variable");
    assert_eq!(
        echo_env(&fx.engine, "t", &other).await,
        "<unset>",
        "{other}"
    );
    #[cfg(windows)]
    assert_eq!(
        echo_env(&fx.engine, "t", "SystemRoot").await,
        std::env::var("SystemRoot").unwrap()
    );
}

/// Folder of the `node` the test process finds on its PATH.
fn node_dir() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .find(|d| d.join("node").is_file() || d.join("node.exe").is_file())
        .expect("node on PATH")
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_path_is_shared_options_command_path() {
    let command_path = format!("{}:/bin", node_dir().display());
    let wanted = command_path.clone();
    let fx = rpc_full(
        Default::default(),
        |o| o.command_path = Some(wanted),
        |_, _| {},
    )
    .await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    assert_eq!(echo_env(&fx.engine, "t", "PATH").await, command_path);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_stderr_line_is_an_info_stderr_message() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let m = live.message(|m| m.kind == MessageKind::Stderr).await;
    assert_eq!(m.dir, MessageDir::Info);
    assert_eq!(m.preview, "files-mcp ready");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_l_unknown_workspace_ask_or_skip_needs_trust_and_starts_nothing() {
    let probe = probe();
    let fx = rpc().await;
    let line = probe.command("--era legacy");
    let local = fx.ids.local_tools;
    let (_tmp, copy) = fx.untrusted_copy(|ws| set_command(ws, local, &line)).await;
    for mode in [UntrustedScripts::Ask, UntrustedScripts::Skip] {
        let (code, detail) = failure(&copy, "t", local, with_mode(mode)).await;
        assert_eq!(code, "workspace.trust_required", "{mode:?}");
        // AC-12.l: two local commands, no script.
        assert_eq!(detail.get("commands").map(String::as_str), Some("2"));
        assert_eq!(detail.get("total").map(String::as_str), Some("0"));
    }
    assert!(!probe.ran(), "a process was started");
    let census = copy.workspace_trust().await.unwrap().census;
    assert_eq!(census.commands, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_unknown_workspace_with_run_starts_the_server() {
    let fx = rpc().await;
    let (_tmp, copy) = fx.untrusted_copy(|_| {}).await;
    let mut live = open_live(
        &copy,
        "t",
        fx.ids.local_tools,
        with_mode(UntrustedScripts::Run),
    )
    .await
    .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    live.ready().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_f_census_counts_stdio_commands_not_http_servers() {
    let fx = rpc_with(|ws, _| {
        add(ws, http_mcp_request("Another remote", "/mcp"));
    })
    .await;
    let census = fx.engine.workspace_trust().await.unwrap().census;
    assert_eq!(census.commands, 2, "{census:?}");

    let fx = rpc_with(|ws, _| {
        add(ws, stdio_request("Third", &stdio_command("--era legacy")));
    })
    .await;
    let census = fx.engine.workspace_trust().await.unwrap().census;
    assert_eq!(census.commands, 3, "{census:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_cwd_outside_refused_missing_is_the_root_inside_is_used() {
    let probe = probe();
    let fx = rpc_with(|ws, ids| {
        set_command(ws, ids.local_tools, &probe.command("--era legacy"));
        set_command(ws, ids.modern_tools, &probe.command("--era modern"));
        if let McpTransport::Stdio { cwd, .. } = &mut mcp_mut(ws, ids.modern_tools).transport {
            *cwd = Some("../outside".into());
        }
    })
    .await;
    let (code, _) = failure(&fx.engine, "o", fx.ids.modern_tools, SendContext::default()).await;
    assert_eq!(code, "workspace.path_outside");
    assert!(!probe.ran(), "a process was started outside the root");

    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let cwd = PathBuf::from(probe.started().await["cwd"].as_str().unwrap());
    assert_eq!(cwd.canonicalize().unwrap(), fx.root);
    live.handle.close(None, None).await.unwrap();
    live.closed().await;

    // A folder inside the root is where the process runs.
    fs::remove_file(&probe.started).unwrap();
    let mut spec = fx
        .engine
        .request(fx.ids.local_tools)
        .await
        .unwrap()
        .request
        .mcp
        .unwrap();
    if let McpTransport::Stdio { cwd, .. } = &mut spec.transport {
        *cwd = Some("protos".into());
    }
    fx.edit(
        fx.ids.local_tools,
        sendrook_model::RequestEdit::Mcp(Some(spec)),
    )
    .await;
    let mut live = fx.live("p", fx.ids.local_tools).await;
    live.ready().await;
    let cwd = PathBuf::from(probe.started().await["cwd"].as_str().unwrap());
    assert_eq!(cwd.canonicalize().unwrap(), fx.root.join("protos"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_h_unknown_or_empty_program_is_spawn_failed() {
    let fx = rpc().await;
    for (line, program) in [
        ("nope-binary-xyz --era legacy", "nope-binary-xyz"),
        ("", ""),
    ] {
        fx.set_command(fx.ids.local_tools, line).await;
        let (code, detail) =
            failure(&fx.engine, "t", fx.ids.local_tools, SendContext::default()).await;
        assert_eq!(code, "mcp.spawn_failed", "{line:?}");
        assert_eq!(detail.get("program").map(String::as_str), Some(program));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_i_server_exit_closes_by_error_with_its_code() {
    let fx = rpc().await;
    fx.set_command(fx.ids.local_tools, r#"node -e "process.exit(3)""#)
        .await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let (_, _, by) = live.closed().await;
    let CloseBy::Error { error } = by else {
        panic!("closed by {by:?}, not by an error");
    };
    assert_eq!(error.code, "mcp.server_exited");
    assert_eq!(error.detail.get("code").map(String::as_str), Some("3"));
}

/// A server that survives both a closed stdin and SIGTERM, with a child of its own: it
/// writes `{pid, child}` to `started.json` and appends `stdin closed` / `sigterm` to
/// `events.log` next to itself as they happen, then serves `files-mcp.mjs`.
#[cfg(unix)]
const STUBBORN: &str = r#"import { appendFileSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
const mark = (line) => appendFileSync(new URL("./events.log", import.meta.url), line + "\n");
const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore" });
writeFileSync(new URL("./started.json", import.meta.url), JSON.stringify({ pid: process.pid, child: child.pid }));
process.on("SIGTERM", () => mark("sigterm"));
process.stdin.on("end", () => mark("stdin closed"));
process.exit = () => mark("exit ignored");
setInterval(() => {}, 1000);
await import(FIXTURE);
"#;

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac12_j_close_or_forget_closes_stdin_then_terms_the_group_then_kills_within_1s() {
    let fixture = url::Url::from_file_path(sendrook_mcp::fixture::stdio_script()).unwrap();
    let fixture = serde_json::to_string(fixture.as_str()).unwrap();
    for forget in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("stubborn.mjs");
        fs::write(&script, STUBBORN.replace("FIXTURE", &fixture)).unwrap();
        let line = format!("node \"{}\" --era legacy", script.display());
        let fx = rpc_with(|ws, ids| set_command(ws, ids.local_tools, &line)).await;
        let mut live = fx.live("t", fx.ids.local_tools).await;
        live.ready().await;
        let started_file = dir.path().join("started.json");
        eventually(|| started_file.exists(), "started.json").await;
        let started: Value =
            serde_json::from_str(&fs::read_to_string(&started_file).unwrap()).unwrap();
        let pid = started["pid"].as_u64().unwrap();
        let child = started["child"].as_u64().unwrap();
        assert!(alive(pid) && alive(child));

        let at = Instant::now();
        if forget {
            fx.engine.forget_session("t");
        } else {
            live.handle.close(None, None).await.unwrap();
        }
        let left = CANCEL_MAX.saturating_sub(at.elapsed());
        assert!(
            gone_within(pid, left).await,
            "server {pid} (forget: {forget})"
        );
        let left = CANCEL_MAX.saturating_sub(at.elapsed());
        // The child of the server is in its process group: SIGTERM reaches it too.
        assert!(
            gone_within(child, left).await,
            "child {child} (forget: {forget})"
        );

        // Spec, "Làm rõ cho T12": stdin is closed before any signal.
        let events = fs::read_to_string(dir.path().join("events.log")).unwrap_or_default();
        let events: Vec<&str> = events.lines().collect();
        let stdin = events.iter().position(|l| *l == "stdin closed");
        assert!(stdin.is_some(), "stdin never closed: {events:?}");
        if let Some(signal) = events.iter().position(|l| *l == "sigterm") {
            assert!(stdin < Some(signal), "{events:?} (forget: {forget})");
        }
    }
}
