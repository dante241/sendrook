//! AC-17 (engine side): snippets and collection exports of the new kinds.

use sendrook_import::{ImportFormat, parse};
use sendrook_model::{Body, EnvironmentSelection, ExportFormat, Item, SnippetLang};
use serde_json::Value;

use super::support::*;

/// The body the server received for `Countries` (AC-04.a).
async fn wire_body(fx: &Proto) -> String {
    fx.ok(fx.ids.countries).await;
    fx.gql.on("/graphql").pop().unwrap().body_text()
}

async fn snippet(fx: &Proto, id: sendrook_model::Id, lang: SnippetLang) -> String {
    match fx
        .engine
        .export_snippet(id, lang, EnvironmentSelection::Active)
        .await
    {
        Ok(s) => s.text,
        Err(e) => panic!("snippet failed: {} {:?}", e.code(), e.args()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_postman_export_keeps_graphql_and_reimports() {
    let fx = proto().await;
    let exported = fx
        .engine
        .export_items(fx.ids.protocols, ExportFormat::Postman)
        .await
        .unwrap();
    let v: Value = serde_json::from_str(&exported.text).unwrap();
    let item = v["item"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "Countries")
        .unwrap();
    let body = &item["request"]["body"];
    assert_eq!(body["mode"], "graphql");
    assert_eq!(body["graphql"]["query"], COUNTRIES_QUERY);
    assert_eq!(body["graphql"]["variables"], COUNTRIES_VARIABLES);
    assert_eq!(body["graphql"]["operationName"], "Countries");

    let back = parse(ImportFormat::PostmanCollection, exported.text.as_bytes()).unwrap();
    let r = back.collections[0]
        .items
        .iter()
        .find_map(|i| match i {
            Item::Request(r) if r.name == "Countries" => Some(r),
            _ => None,
        })
        .unwrap();
    let Body::Graphql {
        query,
        variables,
        operation_name,
        ..
    } = &r.body
    else {
        panic!("not graphql: {:?}", r.body)
    };
    assert_eq!(query, COUNTRIES_QUERY);
    assert_eq!(variables, COUNTRIES_VARIABLES);
    assert_eq!(operation_name.as_deref(), Some("Countries"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_curl_and_python_post_the_wire_body() {
    let fx = proto().await;
    let wire = wire_body(&fx).await;
    let curl = snippet(&fx, fx.ids.countries, SnippetLang::Curl).await;
    assert!(curl.contains("-X POST"), "{curl}");
    let at = curl.find("--data-raw '").expect("no --data-raw") + "--data-raw '".len();
    let end = curl[at..].find('\'').unwrap();
    assert_eq!(&curl[at..at + end], wire);

    let python = snippet(&fx, fx.ids.countries, SnippetLang::PythonRequests).await;
    let at = python.find("data=").expect("no data=") + "data=".len();
    let end = python[at..].find(".encode()").expect("no .encode()");
    let literal: String = serde_json::from_str(&python[at..at + end]).unwrap();
    assert_eq!(literal, wire);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_sse_is_a_plain_get_websocket_unsupported() {
    let fx = proto().await;
    let curl = snippet(&fx, fx.ids.prices, SnippetLang::Curl).await;
    assert!(curl.contains("/sse/prices"), "{curl}");
    assert!(
        !curl.contains("-X POST") && !curl.contains("--data"),
        "{curl}"
    );
    for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
        let (code, args) = err_of(
            fx.engine
                .export_snippet(fx.ids.chat, lang, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(code, "export.kind_unsupported");
        assert_eq!(args.get("kind").map(String::as_str), Some("websocket"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_collection_exports_drop_realtime_requests() {
    let fx = proto().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = fx
            .engine
            .export_items(fx.ids.protocols, format)
            .await
            .unwrap();
        assert!(!exported.text.contains("Chat stream"), "{format:?}");
        assert!(!exported.text.contains("Live prices"), "{format:?}");
        let mut kinds: Vec<String> = with_code(&exported.warnings, "export.kind_skipped")
            .iter()
            .map(|d| d.args.get("kind").cloned().unwrap_or_default())
            .collect();
        kinds.sort();
        assert_eq!(kinds, ["sse", "websocket"], "{format:?}");
        assert!(exported.text.contains("Countries") || format == ExportFormat::Openapi3);
    }

    let har = fx
        .engine
        .export_items(fx.ids.protocols, ExportFormat::Har)
        .await
        .unwrap();
    let v: Value = serde_json::from_str(&har.text).unwrap();
    let entry = v["log"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["request"]["url"]
                .as_str()
                .unwrap_or("")
                .contains("/graphql")
        })
        .unwrap();
    assert_eq!(entry["request"]["method"], "POST");
    let post = &entry["request"]["postData"];
    assert!(
        post["mimeType"]
            .as_str()
            .unwrap()
            .contains("application/json")
    );
    let body: Value = serde_json::from_str(post["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["query"], COUNTRIES_QUERY);

    let openapi = fx
        .engine
        .export_items(fx.ids.protocols, ExportFormat::Openapi3)
        .await
        .unwrap();
    let v: Value = serde_json::from_str(&openapi.text)
        .ok()
        .or_else(|| sendrook_model::from_yaml(&openapi.text).ok())
        .unwrap();
    let op = &v["paths"]["/graphql"]["post"];
    assert!(op.is_object(), "{}", openapi.text);
    assert!(
        op["requestBody"]["content"]["application/json"].is_object(),
        "{op}"
    );
}
