//! AC-12: stdio MCP servers: spawn, clean env, stderr, trust gate, cwd, exit, close.

use std::path::PathBuf;
use std::sync::Once;
use std::time::Instant;

use sendrook_engine::{CancellationToken, Engine};
#[cfg(unix)]
use sendrook_model::CloseBy;
use sendrook_model::{
    McpCall, McpCallKind, McpEra, McpTransport, MessageDir, MessageKind, SendContext,
    UntrustedScripts,
};
use serde_json::Value;

use super::support::*;

/// `echo_env {name}` on the session open in `tab`.
async fn echo_env(engine: &Engine, tab: &str, name: &str) -> String {
    let call = McpCall {
        kind: McpCallKind::Tool,
        name: "echo_env".into(),
        arguments: format!(r#"{{"name": "{name}"}}"#),
    };
    let r = engine
        .mcp_call(tab, call, &SendContext::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("echo_env failed: {} {:?}", e.code(), e.args()));
    let v: Value = serde_json::from_str(&r.result_json).unwrap();
    v["content"][0]["text"].as_str().unwrap().to_string()
}

fn ask() -> SendContext {
    SendContext {
        untrusted_scripts: UntrustedScripts::Ask,
        ..SendContext::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_trusted_spawns_split_command_without_shell() {
    let probe = probe();
    let fx =
        rpc_with(|ws, ids| set_command(ws, ids.local_tools, &probe.command("--era legacy"))).await;
    let at = Instant::now();
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let server = live.ready().await;
    assert!(at.elapsed() <= WAIT);
    assert_eq!(server.era, McpEra::Legacy);
    let started = probe.started().await;
    assert_eq!(
        started["argv"],
        serde_json::json!([probe.script.display().to_string(), "--era", "legacy"])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_clean_env_with_interpolated_values() {
    static PARENT: Once = Once::new();
    // SAFETY: set once, before any child of this test is spawned; no test reads it back.
    PARENT.call_once(|| unsafe { std::env::set_var("SECRET_FROM_PARENT", "parent-only") });
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    assert_eq!(echo_env(&fx.engine, "t", "FIXTURE_TOKEN").await, API_KEY);
    assert_eq!(
        echo_env(&fx.engine, "t", "SECRET_FROM_PARENT").await,
        "<unset>"
    );
    #[cfg(windows)]
    assert_eq!(
        echo_env(&fx.engine, "t", "SystemRoot").await,
        std::env::var("SystemRoot").unwrap()
    );
}

/// Folder of the `node` the test process finds on its PATH.
#[cfg(unix)]
fn node_dir() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .find(|d| d.join("node").is_file() || d.join("node.exe").is_file())
        .expect("node on PATH")
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_path_is_the_command_path() {
    let command_path = format!("{}:/usr/bin:/bin", node_dir().display());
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
async fn ac12_c_stderr_line_is_an_info_message() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let m = live
        .message(|m| m.kind == MessageKind::Stderr && m.preview == "files-mcp ready")
        .await;
    assert_eq!(m.dir, MessageDir::Info);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_untrusted_ask_or_skip_refused_without_a_process() {
    let probe = probe();
    let fx = rpc().await;
    let line = probe.command("--era legacy");
    let local = fx.ids.local_tools;
    let (_tmp, copy) = fx.untrusted_copy(|ws| set_command(ws, local, &line)).await;
    for ctx in [
        ask(),
        SendContext {
            untrusted_scripts: UntrustedScripts::Skip,
            ..SendContext::default()
        },
    ] {
        let (code, args) = err_of(open_live(&copy, "t", local, ctx).await);
        assert_eq!(code, "workspace.trust_required");
        assert_eq!(args.get("commands").map(String::as_str), Some("2"));
        assert_eq!(args.get("total").map(String::as_str), Some("0"));
    }
    assert!(!probe.ran(), "a process was started");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_untrusted_with_run_starts() {
    let fx = rpc().await;
    let (_tmp, copy) = fx.untrusted_copy(|_| {}).await;
    let ctx = SendContext {
        untrusted_scripts: UntrustedScripts::Run,
        ..SendContext::default()
    };
    let mut live = open_live(&copy, "t", fx.ids.local_tools, ctx)
        .await
        .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    live.ready().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_f_census_counts_stdio_commands_only() {
    let fx = rpc().await;
    let trust = fx.engine.workspace_trust().await.unwrap();
    assert_eq!(trust.census.commands, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_cwd_inside_the_root() {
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

    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let started = probe.started().await;
    let cwd = PathBuf::from(started["cwd"].as_str().unwrap());
    assert_eq!(dunce::canonicalize(cwd).unwrap(), fx.root);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_h_missing_or_empty_program_spawn_failed() {
    let fx = rpc().await;
    for (line, program) in [("nope-binary-xyz", "nope-binary-xyz"), ("", "")] {
        fx.set_command(fx.ids.local_tools, line).await;
        let (code, args) =
            failure(&fx.engine, "t", fx.ids.local_tools, SendContext::default()).await;
        assert_eq!(code, "mcp.spawn_failed", "{line:?}");
        assert_eq!(args.get("program").map(String::as_str), Some(program));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_i_early_exit_closes_with_server_exited() {
    let fx = rpc().await;
    fx.set_command(fx.ids.local_tools, r#"node -e "process.exit(3)""#)
        .await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "mcp.server_exited");
    assert_eq!(detail.get("code").map(String::as_str), Some("3"));
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac12_j_close_or_forget_reaps_within_1s() {
    for forget in [false, true] {
        let probe = probe();
        let fx =
            rpc_with(|ws, ids| set_command(ws, ids.local_tools, &probe.command("--era legacy")))
                .await;
        let mut live = fx.live("t", fx.ids.local_tools).await;
        live.ready().await;
        let pid = probe.started().await["pid"].as_u64().unwrap();
        assert!(alive(pid));
        if forget {
            fx.engine.forget_session("t");
        } else {
            live.handle.close(None, None).await.unwrap();
            let (_, _, by) = live.closed().await;
            assert_eq!(by, CloseBy::Client);
        }
        assert!(
            gone_within(pid, CANCEL_MAX).await,
            "process {pid} still there (forget: {forget})"
        );
    }
}
