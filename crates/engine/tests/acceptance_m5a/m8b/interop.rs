//! AC-22.a–e: SOAP requests export as plain `POST` (Postman, HAR, OpenAPI, snippets)
//! with the automatic `Content-Type` / `SOAPAction`. AC-22.g: an unknown `kind` still
//! fails only its own file. (AC-22.f: `sendrook-import` `m8b::interop`.)

use std::fs;

use sendrook_model::{EnvironmentSelection, ExportFormat, SnippetLang, SoapVersion};
use serde_json::Value;

use super::support::*;

const XML11: &str = "text/xml; charset=utf-8";

fn quoted_action() -> String {
    format!("\"{ACTION}\"")
}

async fn exported(fx: &Fx, format: ExportFormat) -> (Value, Vec<sendrook_model::Diagnostic>) {
    let e = fx
        .engine
        .export_items(fx.ids.protocols, format)
        .await
        .unwrap_or_else(|e| panic!("export {format:?}: {} {:?}", e.code(), e.args()));
    let v = serde_json::from_str(&e.text)
        .or_else(|_| sendrook_model::from_yaml::<Value>(&e.text).map_err(|e| e.to_string()))
        .unwrap_or_else(|e| panic!("{format:?} not JSON/YAML: {e}"));
    (v, e.warnings)
}

/// The Postman item named `name`, at any depth.
fn postman_item<'a>(v: &'a Value, name: &str) -> &'a Value {
    fn walk<'a>(items: &'a Value, name: &str) -> Option<&'a Value> {
        items.as_array()?.iter().find_map(|i| {
            if i["name"] == name && i.get("request").is_some() {
                Some(i)
            } else {
                walk(&i["item"], name)
            }
        })
    }
    walk(&v["item"], name).unwrap_or_else(|| panic!("no item {name}"))
}

/// Values of header `name` (any case) of a Postman / HAR header array.
fn header_values(headers: &Value, name: &str) -> Vec<String> {
    headers
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|h| {
                    h["key"]
                        .as_str()
                        .or(h["name"].as_str())
                        .is_some_and(|k| k.eq_ignore_ascii_case(name))
                })
                .filter(|h| h["disabled"] != true)
                .map(|h| h["value"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Every object key of `v`, recursively, lower-cased.
fn keys(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                out.push(k.to_lowercase());
                keys(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| keys(x, out)),
        _ => {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_a_postman_plain_post_with_soap_headers() {
    let fx = fx().await;
    let (v, _) = exported(&fx, ExportFormat::Postman).await;
    let item = postman_item(&v, "CurrencyConverter");
    let r = &item["request"];
    assert_eq!(r["method"], "POST");
    assert_eq!(r["body"]["mode"], "raw");
    assert_eq!(
        r["body"]["raw"],
        envelope(SoapVersion::Soap11, "USD", "EUR", "10")
    );
    assert_eq!(header_values(&r["header"], "Content-Type"), [XML11]);
    assert_eq!(header_values(&r["header"], "SOAPAction"), [quoted_action()]);
    let mut all = vec![];
    keys(item, &mut all);
    assert!(
        !all.iter().any(|k| k.contains("wsdl") || k.contains("soap")),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_har_and_openapi() {
    let fx = fx().await;
    let (har, _) = exported(&fx, ExportFormat::Har).await;
    let entries = har["log"]["entries"].as_array().expect("entries");
    assert!(
        entries.iter().any(|e| {
            e["request"]["postData"]["mimeType"] == XML11
                && header_values(&e["request"]["headers"], "SOAPAction") == [quoted_action()]
        }),
        "{entries:?}"
    );

    let (api, _) = exported(&fx, ExportFormat::Openapi3).await;
    let post = &api["paths"]["/currency.asmx"]["post"];
    assert!(post.is_object(), "{api}");
    assert!(
        post["requestBody"]["content"]["text/xml"].is_object(),
        "{post}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_c_curl_snippet() {
    let fx = fx().await;
    let s = fx
        .engine
        .export_snippet(
            fx.ids.currency,
            SnippetLang::Curl,
            EnvironmentSelection::Active,
        )
        .await
        .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    assert!(
        s.text
            .contains(&format!("-H 'SOAPAction: {}'", quoted_action())),
        "{}",
        s.text
    );
    assert!(s.text.contains("--data-raw"), "{}", s.text);
    assert!(s.text.contains("<tns:From>USD</tns:From>"), "{}", s.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_d_no_skip_for_soap_and_12_action() {
    let fx = fx().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let (_, warnings) = exported(&fx, format).await;
        assert!(
            !with_code(&warnings, "export.kind_skipped")
                .iter()
                .any(|d| arg(&d.args, "kind") == Some("soap")),
            "{format:?}: {warnings:?}"
        );
    }
    let (v, _) = exported(&fx, ExportFormat::Postman).await;
    let r = &postman_item(&v, "CurrencyConverter 12")["request"];
    let ct = header_values(&r["header"], "Content-Type");
    assert_eq!(ct.len(), 1, "{ct:?}");
    assert!(ct[0].contains("action="), "{ct:?}");
    assert!(header_values(&r["header"], "SOAPAction").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_e_user_content_type_and_disabled_soapaction() {
    let fx = fx_with(|ws, ids| {
        let r = req_mut(ws, ids.currency);
        r.headers = vec![kv("Content-Type", "application/xml")];
        r.disabled_auto_headers = vec!["SOAPAction".into()];
    })
    .await;
    let (v, _) = exported(&fx, ExportFormat::Postman).await;
    let r = &postman_item(&v, "CurrencyConverter")["request"];
    assert_eq!(
        header_values(&r["header"], "Content-Type"),
        ["application/xml"]
    );
    assert!(header_values(&r["header"], "SOAPAction").is_empty());

    let s = fx
        .engine
        .export_snippet(
            fx.ids.currency,
            SnippetLang::Curl,
            EnvironmentSelection::Active,
        )
        .await
        .unwrap();
    assert_eq!(s.text.matches("Content-Type").count(), 1, "{}", s.text);
    assert!(s.text.contains("application/xml"), "{}", s.text);
    assert!(!s.text.contains("SOAPAction"), "{}", s.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_g_unknown_kind_warns_for_that_file_only() {
    let fx = fx().await;
    let file = fx.root.join(SENSORS_FILE);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("kind: mqtt"), "{text}");
    fs::write(&file, text.replace("kind: mqtt", "kind: carrier_pigeon")).unwrap();
    let snap = fx.engine.open_workspace(&fx.root).await.unwrap();
    let parse = with_code(&snap.warnings, "workspace.parse");
    assert_eq!(parse.len(), 1, "{:?}", snap.warnings);
    assert!(
        arg(&parse[0].args, "path").is_some_and(|p| p.contains("sensors.req.yaml")),
        "{:?}",
        parse[0]
    );
    for id in [
        fx.ids.sensors_311,
        fx.ids.sensors_ws,
        fx.ids.currency,
        fx.ids.currency_12,
        fx.ids.currency_file,
    ] {
        fx.engine.request(id).await.unwrap();
    }
}
