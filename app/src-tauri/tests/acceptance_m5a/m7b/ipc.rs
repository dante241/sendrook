//! gRPC and MCP sessions and calls through IPC: `session_open` / `session_end` and their
//! `session://<tab>` events, `grpc_services`, `grpc_skeleton`, `mcp_list`, `mcp_call`, the
//! capability, tab close / detach / foreign windows, the trust question of local MCP
//! commands, and the login-shell `PATH` the app hands to stdio servers.

use std::collections::BTreeMap;
#[cfg(unix)]
use std::process::Command;

use sendrook_grpc::fixture::{FixtureOptions, Reflection};
use serde_json::{Value, json};

use super::support::*;

fn of_type<'a>(ty: &'a str) -> impl Fn(&Value) -> bool + 'a {
    move |v| v["type"] == ty
}

fn search_call() -> Value {
    json!({ "kind": "tool", "name": "search_files", "arguments": SEARCH_ARGS })
}

/// Opens `Local tools` on a fresh tab and waits for `ready`.
fn ready_local_tools(fx: &RpcFx) -> (String, Sink) {
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.local_tools);
    events.wait_type("ready");
    (tab, events)
}

#[test]
fn ac19_a_grpc_session_open_emits_open_message_status_closed_to_the_owner() {
    let fx = rpc_fx();
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.say_hello);
    events.wait_type("closed");
    let open = events.position("open", of_type("open"));
    let data = events.position("data message", |v| {
        v["type"] == "message" && v["dir"] == "received" && v["kind"] == "data"
    });
    let status = events.position("status", of_type("status"));
    let closed = events.position("closed", of_type("closed"));
    let all = events.all();
    assert!(open < data && data < status && status < closed, "{all:?}");
    assert!(
        all[data]["preview"]
            .as_str()
            .unwrap_or_default()
            .contains("Hello Sendrook"),
        "{}",
        all[data]
    );
    assert_eq!(all[status]["code"], 0, "{}", all[status]);
    assert_eq!(all[status]["name"], "OK", "{}", all[status]);
}

#[test]
fn ac19_b_mcp_session_open_is_ready_then_lists_and_calls() {
    let fx = rpc_fx();
    let (tab, events) = ready_local_tools(&fx);
    let ready = events.wait_type("ready");
    assert_eq!(ready["server"]["name"], "files-mcp", "{ready}");

    let tools = ok(
        fx.main(),
        "mcp_list",
        json!({ "tabId": tab, "kind": "tool" }),
    );
    let names: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 6, "{tools}");
    for name in [
        "read_file",
        "search_files",
        "write_file",
        "list_dir",
        "echo_env",
        "slow",
    ] {
        assert!(names.contains(&name), "{name} not in {names:?}");
    }

    let result = ok(
        fx.main(),
        "mcp_call",
        json!({ "tabId": tab, "call": search_call() }),
    );
    assert_eq!(result["is_error"], false, "{result}");
    assert_eq!(result["input_required"], false, "{result}");
    assert!(result["elapsed_ms"].is_u64(), "{result}");
    assert!(
        result["result_json"]
            .as_str()
            .unwrap()
            .contains("environments/dev.env.yaml"),
        "{result}"
    );
}

#[test]
fn ac19_c_session_end_on_chat_half_closes_then_status_and_closed() {
    let fx = rpc_fx();
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.chat);
    assert_eq!(
        ok(fx.main(), "session_end", json!({ "tabId": tab })),
        Value::Null
    );
    events.wait_type("closed");
    let status = events.position("status", of_type("status"));
    let closed = events.position("closed", of_type("closed"));
    assert!(status < closed, "{:?}", events.all());
    assert_eq!(events.all()[status]["code"], 0);
}

#[test]
fn ac19_d_grpc_services_and_skeleton_return_their_types() {
    let fx = rpc_fx();
    let services = ok(
        fx.main(),
        "grpc_services",
        json!({ "id": fx.ids.say_hello, "refresh": false, "draft": null }),
    );
    assert!(services["fetched_unix_ms"].is_u64(), "{services}");
    let greeter = services["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "helloworld.Greeter")
        .unwrap_or_else(|| panic!("no helloworld.Greeter in {services}"));
    let kinds: BTreeMap<String, String> = greeter["methods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["name"].as_str().unwrap().to_owned(),
                m["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let want: BTreeMap<String, String> = [
        ("SayHello", "unary"),
        ("SayHelloStream", "server"),
        ("Collect", "client"),
        ("Chat", "bidi"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect();
    assert_eq!(kinds, want, "{greeter}");
    let say_hello = greeter["methods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "SayHello")
        .unwrap();
    assert_eq!(say_hello["input"], "helloworld.HelloRequest", "{say_hello}");
    assert_eq!(say_hello["output"], "helloworld.HelloReply", "{say_hello}");

    let skeleton = ok(
        fx.main(),
        "grpc_skeleton",
        json!({ "id": fx.ids.say_hello, "method": "helloworld.Greeter/SayHello", "draft": null }),
    );
    assert_eq!(skeleton, SAYHELLO_SKELETON);
}

#[test]
fn ac19_d_grpc_services_error_is_coded_with_detail() {
    let fx = rpc_fx_with(
        FixtureOptions {
            reflection: Reflection::None,
            ..FixtureOptions::default()
        },
        true,
        |_| vec![],
    );
    let e = err(
        fx.main(),
        "grpc_services",
        json!({ "id": fx.ids.say_hello, "refresh": false, "draft": null }),
    );
    assert_eq!(code(&e), "grpc.reflection_unavailable", "{e}");
    assert_eq!(e["detail"]["status"], "12", "{e}");
    assert!(e["message"].is_string(), "{e}");
}

/// `(command, bindings.ts function)` of the new commands.
const M7B_COMMANDS: [(&str, &str); 5] = [
    ("session_end", "sessionEnd"),
    ("grpc_services", "grpcServices"),
    ("grpc_skeleton", "grpcSkeleton"),
    ("mcp_list", "mcpList"),
    ("mcp_call", "mcpCall"),
];

#[test]
fn ac19_e_capability_adds_exactly_five_permissions_and_the_contract_pins_them() {
    let perms = permissions();
    let contract = read("tests/contract.rs");
    let bindings = read("../ui/src/lib/bindings.ts");
    for (cmd, f) in M7B_COMMANDS {
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&allow), "capability lacks {allow}");
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "tests/contract.rs lacks {cmd}"
        );
        assert!(
            bindings.contains(&format!("{f}: (")),
            "bindings.ts lacks {f}"
        );
    }
    let rpc: Vec<&String> = perms
        .iter()
        .filter(|p| {
            p.starts_with("allow-grpc-")
                || (p.starts_with("allow-mcp-") && !p.starts_with("allow-mcp-server-"))
        })
        .collect();
    assert_eq!(rpc.len(), 4, "{rpc:?}");
}

#[cfg(unix)]
#[test]
fn ac19_f_closing_the_tab_ends_the_stdio_server_within_a_second() {
    use std::thread;
    use std::time::{Duration, Instant};
    let fx = rpc_fx();
    let (tab, _events) = ready_local_tools(&fx);
    assert!(!fx.servers().is_empty(), "no files-mcp process is running");

    let start = Instant::now();
    ok(fx.main(), "response_close", json!({ "tabId": tab }));
    while !fx.servers().is_empty() {
        assert!(
            start.elapsed() <= Duration::from_secs(1),
            "files-mcp still runs after {:?}: {:?}",
            start.elapsed(),
            fx.servers()
        );
        thread::sleep(Duration::from_millis(10));
    }

    let e = err(
        fx.main(),
        "mcp_list",
        json!({ "tabId": tab, "kind": "tool" }),
    );
    assert_eq!(code(&e), "session.not_open", "{e}");
    // The slot is free: the same tab opens a session again.
    let again = fx.open(&tab, fx.ids.local_tools);
    again.wait_type("ready");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}

#[test]
fn ac19_g_detach_refuses_a_tab_with_an_open_grpc_session() {
    let fx = rpc_fx();
    let tab = tab_id();
    let _events = fx.open(&tab, fx.ids.chat);
    let e = err(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert_eq!(code(&e), "window.transfer_failed", "{e}");
}

#[test]
fn ac19_g_detach_refuses_a_tab_with_an_open_mcp_session() {
    let fx = rpc_fx();
    let (tab, _events) = ready_local_tools(&fx);
    let e = err(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert_eq!(code(&e), "window.transfer_failed", "{e}");
}

#[test]
fn ac19_h_mcp_call_from_another_window_is_tab_not_owned() {
    let fx = rpc_fx();
    let (tab, _events) = ready_local_tools(&fx);
    let other = fx.other_window(fx.ids.say_hello);
    let e = err(
        &other,
        "mcp_call",
        json!({ "tabId": tab, "call": search_call() }),
    );
    assert_eq!(code(&e), "window.tab_not_owned", "{e}");
}

#[test]
fn ac12_l_untrusted_local_tools_asks_for_two_local_commands() {
    let fx = rpc_fx_with(FixtureOptions::default(), false, |_| vec![]);
    let tab = tab_id();
    fx.own_tab(&tab, fx.ids.local_tools);
    let e = err(
        fx.main(),
        "session_open",
        send_args(&tab, fx.ids.local_tools),
    );
    assert_eq!(code(&e), "workspace.trust_required", "{e}");
    assert_eq!(e["detail"]["commands"], "2", "{e}");
    assert_eq!(e["detail"]["total"], "0", "{e}");
    let message = e["message"].as_str().unwrap_or_default();
    assert!(message.contains("2 local commands"), "{e}");
    assert!(!message.contains("0 scripts"), "{e}");
    assert!(fx.servers().is_empty(), "a files-mcp process was started");
}

// ---------------------------------------------------------------- login-shell PATH

/// Name of the probe below, run in a child process of this test binary.
#[cfg(unix)]
const CHILD: &str = "m7b::ipc::ac19_i_child_probe_reports_the_stdio_path";
const CHILD_NODE: &str = "SENDROOK_M7B_CHILD_NODE";
const CHILD_EXPECT: &str = "SENDROOK_M7B_CHILD_EXPECT";

/// Absolute path of the `node` binary (not a shim, which would need `PATH`).
#[cfg(unix)]
fn node_binary() -> String {
    let out = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .expect("node runs");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Runs the probe in a child process whose `SHELL` is a fake shell running `body` (after
/// recording its arguments, one per line); the probe checks that the stdio server's
/// `PATH` is `expect`. Returns the recorded arguments.
#[cfg(unix)]
fn with_fake_shell(body: &str, expect: &str) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let shell = dir.path().join("fake-shell");
    let args = dir.path().join("args.log");
    std::fs::write(
        &shell,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{body}\n",
            args.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            CHILD,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SHELL", &shell)
        .env(CHILD_NODE, node_binary())
        .env(CHILD_EXPECT, expect)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("running 1 test") && stdout.contains("1 passed"),
        "probe failed:\n{stdout}\n{stderr}"
    );
    std::fs::read_to_string(&args)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(unix)]
#[test]
fn ac19_i_login_shell_path_is_the_command_path() {
    let args = with_fake_shell("printf '/opt/x/bin'", "/opt/x/bin");
    assert_eq!(
        args.first().map(String::as_str),
        Some("-ilc"),
        "fake shell got {args:?}"
    );
}

#[cfg(unix)]
#[test]
fn ac19_i_banner_lines_before_the_path_are_dropped() {
    with_fake_shell("printf 'hello\\n/opt/x/bin'", "/opt/x/bin");
}

#[cfg(unix)]
#[test]
fn ac19_i_a_hanging_shell_falls_back_to_the_process_path() {
    let path = std::env::var("PATH").unwrap();
    with_fake_shell("sleep 5\nprintf '/opt/x/bin'", &path);
}

/// Child side of `ac19_i_*`: the app started under the fake `SHELL`; `echo_env PATH` of a
/// stdio server run by an absolute `node` must be the expected `PATH`.
#[test]
#[ignore = "run by ac19_i_* in a child process with a fake SHELL"]
fn ac19_i_child_probe_reports_the_stdio_path() {
    let (Ok(node), Ok(expect)) = (std::env::var(CHILD_NODE), std::env::var(CHILD_EXPECT)) else {
        return;
    };
    let fx = rpc_fx_with(FixtureOptions::default(), true, |script| {
        vec![stdio_request(
            "Path probe",
            &format!("\"{node}\" \"{}\" --era legacy", script.display()),
        )]
    });
    let tab = tab_id();
    let events = fx.open(&tab, fx.extra[0]);
    events.wait_type("ready");
    let result = ok(
        fx.main(),
        "mcp_call",
        json!({ "tabId": tab, "call": {
            "kind": "tool", "name": "echo_env", "arguments": r#"{"name": "PATH"}"#
        } }),
    );
    let body: Value = serde_json::from_str(result["result_json"].as_str().unwrap()).unwrap();
    assert_eq!(body["content"][0]["text"], expect.as_str(), "{result}");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}
