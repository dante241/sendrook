//! AC-18.a–c: exports skip or refuse Socket.IO; a subscription exports as GraphQL without
//! its `graphql_ws` block.

use sendrook_model::{Diagnostic, EnvironmentSelection, ExportFormat, SnippetLang};
use serde_json::Value;

use super::support::*;

fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = with_code(list, code)
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_collection_exports_skip_socketio() {
    let fx = dialects().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = fx
            .engine
            .export_items(fx.ids.realtime, format)
            .await
            .unwrap();
        for name in ["SIO Notifications", "SIO root"] {
            assert!(!exported.text.contains(name), "{format:?}: {name}");
        }
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            ["socketio", "socketio"],
            "{format:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_snippets_of_socketio_unsupported() {
    let fx = dialects().await;
    for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
        let (code, args) = err_of(
            fx.engine
                .export_snippet(fx.ids.sio, lang, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(code, "export.kind_unsupported", "{lang:?}");
        assert_eq!(arg(&args, "kind"), Some("socketio"), "{lang:?}");
    }
}

fn items(doc: &Value) -> Vec<&Value> {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        for i in v["item"].as_array().into_iter().flatten() {
            if i.get("request").is_some() {
                out.push(i);
            }
            walk(i, out);
        }
    }
    let mut out = vec![];
    walk(doc, &mut out);
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_postman_subscription_is_graphql_without_ws_keys() {
    let fx = dialects().await;
    let exported = fx
        .engine
        .export_items(fx.ids.realtime, ExportFormat::Postman)
        .await
        .unwrap();
    let doc = json(&exported.text);
    let all = items(&doc);
    assert_eq!(all.len(), 3, "{doc}");
    let prices = all.iter().find(|i| i["name"] == "Prices").expect("Prices");
    assert_eq!(prices["request"]["body"]["mode"], "graphql");
    assert_eq!(prices["request"]["body"]["graphql"]["query"], ON_PRICE);
    assert!(!exported.text.contains("graphql_ws"), "{}", exported.text);
    assert!(!exported.text.contains("init_payload"), "{}", exported.text);

    let curl = fx
        .engine
        .export_snippet(
            fx.ids.prices,
            SnippetLang::Curl,
            EnvironmentSelection::Active,
        )
        .await
        .unwrap();
    assert!(curl.text.contains("POST"), "{}", curl.text);
    assert!(curl.text.contains("OnPrice"), "{}", curl.text);
}
