#![cfg(feature = "fixture")]

use std::process::Stdio;
use std::time::Duration;

use serde_json::json;
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use super::{StdioTransport, split_command};
use crate::fixture::stdio_script;
use crate::transport::{Incoming, Transport};

const WAIT: Duration = Duration::from_secs(5);

/// Runs `argv` (no shell) with piped stdio and wraps it in a `StdioTransport`.
fn spawn(argv: &[String]) -> (Child, StdioTransport, mpsc::Receiver<Incoming>) {
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let stderr = child.stderr.take().expect("stderr");
    let (transport, incoming) = StdioTransport::new(stdin, stdout, stderr);
    (child, transport, incoming)
}

fn local_tools_argv() -> Vec<String> {
    let line = format!("node \"{}\" --era legacy", stdio_script().display());
    split_command(&line).expect("split")
}

async fn next(incoming: &mut mpsc::Receiver<Incoming>) -> Incoming {
    tokio::time::timeout(WAIT, incoming.recv())
        .await
        .expect("incoming in time")
        .expect("incoming open")
}

#[test]
fn ac12_a_split_command_posix_words() {
    let cases: &[(&str, &[&str])] = &[
        ("", &[]),
        (
            "node files-mcp.mjs --era legacy",
            &["node", "files-mcp.mjs", "--era", "legacy"],
        ),
        (
            r#"node "/a b/files-mcp.mjs" --era legacy"#,
            &["node", "/a b/files-mcp.mjs", "--era", "legacy"],
        ),
        ("node '/a b/files-mcp.mjs'", &["node", "/a b/files-mcp.mjs"]),
        (r"node /a\ b/files-mcp.mjs", &["node", "/a b/files-mcp.mjs"]),
        (r#"echo "say \"hi\"""#, &["echo", r#"say "hi""#]),
        ("echo $HOME | cat", &["echo", "$HOME", "|", "cat"]),
        ("  node   x  ", &["node", "x"]),
    ];
    for (line, words) in cases {
        let got = split_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert_eq!(got, *words, "{line}");
    }
}

#[tokio::test]
async fn ac12_a_argv_reaches_the_script_without_a_shell() {
    let argv = local_tools_argv();
    let script = stdio_script().display().to_string();
    assert_eq!(argv[1..], [script.as_str(), "--era", "legacy"]);

    let (_child, mut transport, mut incoming) = spawn(&argv);
    transport
        .send(json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {}}))
        .await
        .expect("send");
    // `--era legacy` answers the probe with -32601.
    loop {
        match next(&mut incoming).await {
            Incoming::Message { value, raw } => {
                assert_eq!(value["id"], 1);
                assert_eq!(value["error"]["code"], -32601);
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&raw).expect("raw"),
                    value
                );
                break;
            }
            Incoming::Stderr(_) => {}
            _ => panic!("unexpected incoming before the answer"),
        }
    }
}

#[tokio::test]
async fn ac12_c_stderr_line_arrives_as_stderr() {
    let (_child, _transport, mut incoming) = spawn(&local_tools_argv());
    match next(&mut incoming).await {
        Incoming::Stderr(line) => assert_eq!(line, "files-mcp ready"),
        _ => panic!("first incoming is not the stderr line"),
    }
}

#[test]
fn a_template_stays_one_piece_of_its_word() {
    let words = split_command(r#"node srv.js --root {{ dir }} "a {{x}}"b {{y'}}"#).unwrap();
    assert_eq!(
        words,
        [
            "node",
            "srv.js",
            "--root",
            "{{ dir }}",
            "a {{x}}b",
            "{{y'}}"
        ]
    );
}

#[tokio::test]
async fn a_stdout_line_above_16_mib_fails_the_pending_requests() {
    // 17 MiB of `x` on one line, then a valid message: the first is refused, the
    // reader goes on with the next line.
    let script = "head -c 17825792 /dev/zero | tr '\\0' x; echo; echo '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}'";
    let argv = ["sh".to_owned(), "-c".to_owned(), script.to_owned()];
    let (_child, _transport, mut incoming) = spawn(&argv);
    match next(&mut incoming).await {
        Incoming::Failed {
            id: None,
            error: crate::error::McpError::MessageTooLarge { bytes, max },
        } => {
            assert_eq!(bytes, 17 * 1024 * 1024);
            assert_eq!(max, 16 * 1024 * 1024);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        next(&mut incoming).await,
        Incoming::Message { .. }
    ));
}
