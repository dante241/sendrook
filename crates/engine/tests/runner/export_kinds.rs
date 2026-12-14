//! Exports of the `rpc-api` collection `RPC` (5 gRPC + 4 MCP requests): Postman, HAR
//! and OpenAPI leave every request out with one `export.kind_skipped {kind}`; a code
//! snippet (cURL and the other languages) of a gRPC or MCP request is refused with
//! `export.kind_unsupported {kind}`.

use sendrook_model::{Diagnostic, EnvironmentSelection, ExportFormat, Id, SnippetLang};

use crate::grpc_services::rpc_fx::*;

/// `kind` of each `code` diagnostic, sorted.
fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = (with_code(list, code).into_iter())
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

/// Five `grpc` and four `mcp`: the requests of collection `RPC`.
fn nine_kinds() -> Vec<String> {
    let mut want = vec!["grpc".to_string(); 5];
    want.extend(vec!["mcp".to_string(); 4]);
    want
}

/// The gRPC and MCP requests of `RPC`, each with its kind.
fn rpc_requests(fx: &Rpc) -> [(Id, &'static str); 9] {
    let i = &fx.ids;
    [
        (i.say_hello, "grpc"),
        (i.stream, "grpc"),
        (i.collect, "grpc"),
        (i.chat, "grpc"),
        (i.proto, "grpc"),
        (i.local_tools, "mcp"),
        (i.modern_tools, "mcp"),
        (i.remote_tools, "mcp"),
        (i.legacy_remote, "mcp"),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_collection_exports_skip_grpc_and_mcp() {
    let fx = rpc().await;
    let names = [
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
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = fx.engine.export_items(fx.ids.rpc, format).await.unwrap();
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            nine_kinds(),
            "{format:?}: {:?}",
            exported.warnings
        );
        for name in names {
            assert!(
                !exported.text.contains(name),
                "{format:?}: {name} in\n{}",
                exported.text
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_f_curl_of_grpc_and_mcp_unsupported() {
    let fx = rpc().await;
    for (id, kind) in rpc_requests(&fx) {
        let (code, args) = err_of(
            (fx.engine)
                .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(code, "export.kind_unsupported", "{kind}");
        assert_eq!(args.get("kind").map(String::as_str), Some(kind), "{args:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_f_snippets_of_grpc_and_mcp_unsupported() {
    let fx = rpc().await;
    for (id, kind) in [(fx.ids.say_hello, "grpc"), (fx.ids.remote_tools, "mcp")] {
        for lang in [SnippetLang::PythonRequests, SnippetLang::Curl] {
            let (code, args) = err_of(
                (fx.engine)
                    .export_snippet(id, lang, EnvironmentSelection::Active)
                    .await,
            );
            assert_eq!(code, "export.kind_unsupported", "{kind} {lang:?}");
            assert_eq!(args.get("kind").map(String::as_str), Some(kind), "{args:?}");
        }
    }
}
