//! `sendrook mcp` with no app to bridge to (no keychain, the server port closed): it says
//! why on stderr, then serves the read tools of a trusted workspace over stdio; stdout
//! carries JSON-RPC only.

use std::fs;
use std::process::Output;

use serde_json::{Value, json};

use super::support::{Fx, initialize, lines, notification, parsed, rpc};

/// The English messages the fallback prints.
const TOKEN_UNAVAILABLE: &str =
    "No system keychain is available, so the MCP server can't keep its access token.";
const FALLBACK: &str = "Serving read-only tools for";

fn call(id: u64, tool: &str, arguments: Value) -> Value {
    rpc(
        id,
        "tools/call",
        json!({"name": tool, "arguments": arguments}),
    )
}

fn session(rest: &[Value]) -> Vec<Value> {
    let mut msgs = vec![
        initialize(1, "2025-06-18"),
        notification("notifications/initialized", json!({})),
    ];
    msgs.extend_from_slice(rest);
    msgs
}

fn run(fx: &Fx, args: &[&str], cwd: Option<&std::path::Path>, input: &[Value]) -> Output {
    let mut cmd = fx.sendrook();
    cmd.arg("mcp").args(args).write_stdin(lines(input));
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.output().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn ac22_a_fallback_is_explained_on_stderr_only() {
    let fx = Fx::new(false);
    let w = fx.w.display().to_string();
    let out = run(&fx, &[&w], None, &session(&[]));
    let err = stderr(&out);
    assert!(err.contains(TOKEN_UNAVAILABLE), "{err}");
    assert!(err.contains(FALLBACK), "{err}");
    assert!(err.contains(&w), "{err}");
    let text = stdout(&out);
    assert!(
        !text.contains(FALLBACK) && !text.contains("keychain"),
        "{text}"
    );
    parsed(&text);
}

#[test]
fn ac22_b_stdio_session_lists_tools_and_collections() {
    let fx = Fx::new(false);
    let w = fx.w.display().to_string();
    let input = session(&[
        rpc(2, "tools/list", json!({})),
        call(3, "list_collections", json!({"workspace": fx.w})),
    ]);
    let out = run(&fx, &[&w], None, &input);
    let got = parsed(&stdout(&out));
    assert_eq!(got.len(), 3, "{got:?}\n{}", stderr(&out));
    assert_eq!(got[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(got[1]["result"]["tools"].as_array().unwrap().len(), 4);
    let listed = &got[2]["result"];
    assert_ne!(listed["isError"], json!(true), "{listed}");
    assert!(listed.to_string().contains("Post JSON"), "{listed}");
}

#[test]
fn ac22_c_send_is_unavailable_without_the_app() {
    let fx = Fx::new(false);
    let w = fx.w.display().to_string();
    let input = session(&[call(2, "send_request", fx.post_json_on_w())]);
    let out = run(&fx, &[&w], None, &input);
    let got = parsed(&stdout(&out));
    let result = &got.last().unwrap()["result"];
    assert_eq!(result["isError"], json!(true), "{result}");
    assert_eq!(
        result["structuredContent"]["code"],
        "mcp_server.permission_unavailable"
    );
    assert_eq!(fx.s.hits(), 0);
}

#[test]
fn ac22_d_eof_exits_0_with_json_lines_only() {
    let fx = Fx::new(false);
    let w = fx.w.display().to_string();
    let out = run(
        &fx,
        &[&w],
        None,
        &session(&[rpc(2, "tools/list", json!({}))]),
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(parsed(&stdout(&out)).len(), 2);
}

#[test]
fn ac22_e_untrusted_workspace_and_unknown_flags_exit_2() {
    let fx = Fx::new(false);
    let (w, u) = (fx.w.display().to_string(), fx.u.display().to_string());
    let input = session(&[]);
    let out = run(&fx, &[&u], None, &input);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("trust the workspace"),
        "{}",
        stderr(&out)
    );
    assert!(out.stdout.is_empty(), "{}", stdout(&out));
    for args in [
        vec!["--trust", u.as_str()],
        vec!["--env", "Dev", w.as_str()],
    ] {
        let out = run(&fx, &args, None, &input);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }
}

/// `path` as a process started in it reads its current folder. The fixture paths are
/// canonical, which on Windows is the verbatim form `\\?\C:\…`; the OS hands a child
/// the plain `C:\…`.
fn as_cwd(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    let plain = text
        .strip_prefix(r"\\?\")
        .filter(|rest| cfg!(windows) && rest.as_bytes().get(1) == Some(&b':'));
    plain.unwrap_or(&text).to_owned()
}

#[test]
fn ac22_f_root_found_from_a_subfolder() {
    let fx = Fx::new(false);
    let sub = fx.w.join("collections");
    fs::create_dir_all(&sub).unwrap();
    let input = session(&[call(2, "list_workspaces", json!({}))]);
    let out = run(&fx, &[], Some(&sub), &input);
    let got = parsed(&stdout(&out));
    let listed = &got.last().unwrap()["result"]["structuredContent"]["workspaces"];
    let roots: Vec<&Value> = (listed
        .as_array()
        .unwrap_or_else(|| panic!("{got:?}"))
        .iter())
    .map(|w| &w["workspace"])
    .collect();
    assert_eq!(roots, [&json!(as_cwd(&fx.w))]);
}
