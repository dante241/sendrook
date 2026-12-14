//! Secrets and resources of gRPC and MCP sends: a value a live call inserts stays out of
//! history, a value never adds argv words, errors and stderr are masked, the process
//! group is stopped, results and reflection are bounded, and the census counts only
//! `kind: mcp` requests.

use std::fs;
use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_model::{McpCallKind, McpSpec, McpTransport, RequestKind, SendContext};
use tokio::net::TcpListener;

use crate::grpc_services::rpc_fx::*;
use crate::mcp_calls::call;

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_a_live_call_inserts_is_masked_in_history() {
    let fx = rpc().await;
    let before = fx.history_count().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let args = r#"{"pattern": "{{apiKey}}", "limit": 1}"#;
    fx.engine
        .mcp_call(
            "t",
            call(McpCallKind::Tool, "search_files", args),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    live.drain(Duration::from_millis(200)).await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let entries = fx.new_entries(before).await;
    let text = fx.body_lines(entries[0].id).await.join("\n");
    assert!(text.contains("tools/call"), "{text}");
    assert!(!text.contains(API_KEY), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_template_value_is_one_argv_word() {
    let value = "/x --inspect=0.0.0.0:9229 'q";
    let fx = rpc_with(|ws, _| ws.environments[0].variables.push(var("dir", value))).await;
    let probe = probe();
    let line = probe.command("--era legacy --root {{dir}}");
    fx.set_command(fx.ids.local_tools, &line).await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let started = probe.started().await;
    let argv: Vec<&str> = (started["argv"].as_array().unwrap().iter())
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(argv[argv.len() - 2..], ["--root", value], "{argv:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spawn_failure_names_the_program_as_written() {
    let fx = rpc().await;
    fx.set_command(fx.ids.local_tools, "/no/such/{{apiKey}} --era legacy")
        .await;
    let (code, detail) = failure(&fx.engine, "t", fx.ids.local_tools, SendContext::default()).await;
    assert_eq!(code, "mcp.spawn_failed");
    assert_eq!(
        detail.get("program").map(String::as_str),
        Some("/no/such/{{apiKey}}")
    );
    assert!(!format!("{detail:?}").contains(API_KEY), "{detail:?}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_group_is_stopped_when_its_leader_exits_first() {
    let fx = rpc().await;
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let line = format!(
        r#"sh -c 'sleep 30 & echo $! > "{}"; exit 3'"#,
        pid_file.display()
    );
    fx.set_command(fx.ids.local_tools, &line).await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let (code, _) = live.closed_by_error().await;
    assert_eq!(code, "mcp.server_exited");
    eventually(|| pid_file.is_file(), "the pid file").await;
    let pid: u64 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        gone_within(pid, Duration::from_secs(3)).await,
        "the group's child {pid} survived"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stderr_of_a_server_that_exits_after_ready_is_kept_and_masked() {
    let fx = rpc().await;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("dies.mjs");
    let fixture = url::Url::from_file_path(sendrook_mcp::fixture::stdio_script()).unwrap();
    fs::write(
        &script,
        format!(
            "setTimeout(() => {{ process.stderr.write(\"fatal token=\" + process.env.FIXTURE_TOKEN + \"\\n\"); process.exit(4); }}, 500);\n\
             await import({});\n",
            serde_json::to_string(fixture.as_str()).unwrap()
        ),
    )
    .unwrap();
    let line = format!("node \"{}\" --era legacy", script.display());
    fx.set_command(fx.ids.local_tools, &line).await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "mcp.server_exited");
    assert_eq!(detail.get("code").map(String::as_str), Some("4"));
    let stderr = detail.get("stderr").cloned().unwrap_or_default();
    assert!(stderr.contains("fatal token=***"), "{stderr:?}");
    assert!(!stderr.contains(API_KEY), "{stderr:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_result_over_ipc_is_cut_and_a_huge_answer_refused() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    live.ready().await;
    let big = fx
        .engine
        .mcp_call(
            "t",
            call(McpCallKind::Tool, "big", ""),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(
        big.result_json.len() <= 2 * 1024 * 1024,
        "{}",
        big.result_json.len()
    );
    let huge = fx
        .engine
        .mcp_call(
            "t",
            call(McpCallKind::Tool, "huge", ""),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await;
    let (code, args) = err_of(huge);
    assert_eq!(code, "mcp.message_too_large");
    assert_eq!(args["max"], (16 * 1024 * 1024).to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn census_ignores_a_stale_mcp_spec_on_another_kind() {
    let fx = rpc_with(|ws, ids| {
        req_mut(ws, ids.say_hello).mcp = Some(McpSpec {
            transport: McpTransport::Stdio {
                command: "node stale.js".into(),
                env: vec![],
                cwd: None,
                extra: Default::default(),
            },
            call: None,
            extra: Default::default(),
        });
        assert_eq!(req_mut(ws, ids.say_hello).kind, RequestKind::Grpc);
    })
    .await;
    let census = fx.engine.workspace_trust().await.unwrap().census;
    assert_eq!(census.commands, 2, "{census:?}");
}

/// `rpc-api` whose `grpcHost` is `host`.
async fn rpc_at(host: String) -> Rpc {
    rpc_with(|ws, _| {
        let vars = &mut ws.environments[0].variables;
        vars.iter_mut().find(|v| v.key == "grpcHost").unwrap().value = host;
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_proto_message_fails_before_connecting() {
    // No server there: a connect attempt would fail with a network error instead.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    drop(listener);
    let fx = rpc_at(host).await;
    fx.set_message(fx.ids.proto, r#"{"nam": "x"}"#).await;
    let (code, _) = failure(&fx.engine, "t", fx.ids.proto, SendContext::default()).await;
    assert_eq!(code, "grpc.message_invalid");
}

#[tokio::test(flavor = "multi_thread")]
async fn reflection_is_bounded_by_the_timeout() {
    // An h2c server that never answers.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let service =
                    hyper::service::service_fn(|_: hyper::Request<hyper::body::Incoming>| async {
                        std::future::pending::<
                            Result<hyper::Response<String>, std::convert::Infallible>,
                        >()
                        .await
                    });
                let _ =
                    hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
                        .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                        .await;
            });
        }
    });
    let fx = rpc_at(host).await;
    fx.set_timeout(fx.ids.say_hello, 300).await;
    let started = Instant::now();
    let (code, _) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "http.timeout");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );

    let cancel = CancellationToken::new();
    let fire = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        fire.cancel();
    });
    fx.set_timeout(fx.ids.say_hello, 0).await;
    let called = fx
        .engine
        .grpc_call(fx.ids.say_hello, SendContext::default(), cancel)
        .await;
    let (code, _) = err_of(called);
    assert_eq!(code, "http.cancelled");
}
