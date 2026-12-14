//! AC-17.j (engine side): runs skip gRPC / MCP requests; AC-18.e–f: exports skip or
//! refuse them.

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{
    Diagnostic, EnvironmentSelection, ExportFormat, RunOptions, RunTarget, SendContext, SnippetLang,
};

use super::support::*;

const NAMES: [&str; 9] = [
    "Greeter.SayHello",
    "Greeter.SayHelloStream",
    "Greeter.Collect",
    "Greeter.Chat",
    "Greeter proto",
    "Local tools",
    "Modern tools",
    "Remote tools",
    "Legacy remote",
];

fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = with_code(list, code)
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

fn nine_kinds() -> Vec<String> {
    let mut want = vec!["grpc".to_string(); 5];
    want.extend(vec!["mcp".to_string(); 4]);
    want
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_run_collection_skips_grpc_and_mcp() {
    let probe = probe();
    let fx = rpc_with(|ws, ids| {
        set_command(ws, ids.local_tools, &probe.command("--era legacy"));
        set_command(ws, ids.modern_tools, &probe.command("--era modern"));
    })
    .await;
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let options = RunOptions {
        context: SendContext::default(),
        iterations: None,
        data: None,
        delay_ms: 0,
        stop_on_failure: false,
        folders: vec![],
        requests: None,
    };
    let report = fx
        .engine
        .run_collection(
            RunTarget::Item(fx.ids.rpc),
            options,
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let mut all: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for it in &report.iterations {
        for item in &it.items {
            all.extend(item.warnings.iter().cloned());
            all.extend(item.error.iter().cloned());
        }
    }
    assert_eq!(kinds_of(&all, "run.kind_skipped"), nine_kinds());
    assert_eq!(report.totals.skipped, 9);
    assert!(fx.grpc.calls().is_empty());
    assert!(fx.mcp.requests().is_empty());
    assert!(!probe.ran());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_collection_exports_skip_grpc_and_mcp() {
    let fx = rpc().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = fx.engine.export_items(fx.ids.rpc, format).await.unwrap();
        for name in NAMES {
            assert!(!exported.text.contains(name), "{format:?}: {name}");
        }
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            nine_kinds(),
            "{format:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_f_snippets_of_grpc_and_mcp_unsupported() {
    let fx = rpc().await;
    for (id, kind) in [(fx.ids.say_hello, "grpc"), (fx.ids.local_tools, "mcp")] {
        for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
            let (code, args) = err_of(
                fx.engine
                    .export_snippet(id, lang, EnvironmentSelection::Active)
                    .await,
            );
            assert_eq!(code, "export.kind_unsupported");
            assert_eq!(args.get("kind").map(String::as_str), Some(kind));
        }
    }
}
