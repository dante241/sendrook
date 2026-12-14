//! SOAP requests in exports and imports: Postman, HAR and OpenAPI write them as a plain
//! `POST` with the envelope as raw XML and the automatic `Content-Type` / `SOAPAction`
//! (a header the user set wins, a disabled one is left out), cURL and snippets carry the
//! same headers, and a SOAP-looking Postman / Insomnia item imports as plain HTTP.
//!
//! Collection `Protocols` with `CurrencyConverter` (1.1) and `CurrencyConverter 12`
//! (`POST {{soapBase}}/currency.asmx`), env `Local` (`soapBase` selected).

use sendrook_engine::{Engine, EngineShared};
use sendrook_model::{
    Body, Diagnostic, EnvironmentSelection, ExportFormat, Id, ImportFormat, Item, KeyValue,
    RawLang, Request, RequestKind, SnippetLang, SoapSpec, SoapVersion,
};
use sendrook_script::Limits;
use serde_json::Value;
use tempfile::TempDir;

use crate::support::{Fx, collection, environment, request, store, team_options, var, workspace};

const ACTION: &str = "http://example.test/currency/ConvertCurrency";
const QUOTED_ACTION: &str = "\"http://example.test/currency/ConvertCurrency\"";
const XML11: &str = "text/xml; charset=utf-8";
const BASE: &str = "http://soap.test";

const ENVELOPE_11: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

const ENVELOPE_12: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

/// `CurrencyConverter` (1.1) or `CurrencyConverter 12` as the fixture describes them.
fn converter(version: SoapVersion) -> Request {
    let (name, port, envelope) = match version {
        SoapVersion::Soap11 => ("CurrencyConverter", "CurrencyConverterSoap", ENVELOPE_11),
        SoapVersion::Soap12 => (
            "CurrencyConverter 12",
            "CurrencyConverterSoap12",
            ENVELOPE_12,
        ),
    };
    let mut r = request(name, "POST", "{{soapBase}}/currency.asmx");
    r.kind = RequestKind::Soap;
    r.body = Body::raw(RawLang::Xml, envelope);
    r.soap = Some(SoapSpec {
        wsdl: "{{soapBase}}/currency.wsdl".into(),
        service: "CurrencyConverter".into(),
        port: port.into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        ..SoapSpec::default()
    });
    r
}

struct Ws {
    fx: Fx,
    _data: TempDir,
    protocols: Id,
    currency: Id,
}

/// `Protocols` with both converters (`edit` applied to `CurrencyConverter`), env
/// `Local` selected.
async fn protocols(edit: impl FnOnce(&mut Request)) -> Ws {
    let mut r11 = converter(SoapVersion::Soap11);
    edit(&mut r11);
    let currency = r11.id;
    let c = collection(
        "Protocols",
        vec![
            Item::Request(r11),
            Item::Request(converter(SoapVersion::Soap12)),
        ],
    );
    let protocols = c.id;
    let mut ws = workspace(vec![c]);
    let local = environment("Local", vec![var("soapBase", BASE)]);
    let local_id = local.id;
    ws.environments = vec![local];
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store(), data.path(), Limits::default());
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local_id).await;
    Ws {
        fx,
        _data: data,
        protocols,
        currency,
    }
}

impl Ws {
    /// `Protocols` in `format`, parsed, with its warnings.
    async fn export(&self, format: ExportFormat) -> (Value, Vec<Diagnostic>) {
        let e = (self.fx.engine)
            .export_items(self.protocols, format)
            .await
            .unwrap();
        let v = serde_json::from_str(&e.text)
            .or_else(|_| sendrook_model::from_yaml::<Value>(&e.text).map_err(|e| e.to_string()))
            .unwrap_or_else(|err| panic!("{format:?} not JSON/YAML: {err}\n{}", e.text));
        (v, e.warnings)
    }

    async fn curl(&self) -> String {
        (self.fx.engine)
            .export_snippet(
                self.currency,
                SnippetLang::Curl,
                EnvironmentSelection::Active,
            )
            .await
            .unwrap()
            .text
    }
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
    walk(&v["item"], name).unwrap_or_else(|| panic!("no item {name} in {v}"))
}

/// Values of the enabled headers `name` (any case) of a Postman (`key`) or HAR
/// (`name`) header array.
fn header_values(headers: &Value, name: &str) -> Vec<String> {
    (headers.as_array().into_iter().flatten())
        .filter(|h| {
            (h["key"].as_str().or(h["name"].as_str())).is_some_and(|k| k.eq_ignore_ascii_case(name))
        })
        .filter(|h| h["disabled"] != true)
        .map(|h| h["value"].as_str().unwrap_or_default().to_string())
        .collect()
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

/// The HAR entry of `POST …/currency.asmx` whose body is `envelope`.
fn har_entry<'a>(har: &'a Value, envelope: &str) -> &'a Value {
    (har["log"]["entries"].as_array().into_iter().flatten())
        .find(|e| e["request"]["postData"]["text"] == envelope)
        .unwrap_or_else(|| panic!("no entry with the envelope in {har}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_a_postman_plain_post_with_soap_headers() {
    let ws = protocols(|_| {}).await;
    let (v, _) = ws.export(ExportFormat::Postman).await;
    let item = postman_item(&v, "CurrencyConverter");
    let r = &item["request"];
    assert_eq!(r["method"], "POST", "{item}");
    assert_eq!(r["body"]["mode"], "raw", "{item}");
    assert_eq!(r["body"]["raw"], ENVELOPE_11, "{item}");
    assert_eq!(
        header_values(&r["header"], "Content-Type"),
        [XML11],
        "{item}"
    );
    assert_eq!(
        header_values(&r["header"], "SOAPAction"),
        [QUOTED_ACTION],
        "{item}"
    );
    let mut all = vec![];
    keys(item, &mut all);
    assert!(
        !all.iter().any(|k| k.contains("wsdl") || k.contains("soap")),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_har_mime_type_and_soapaction() {
    let ws = protocols(|_| {}).await;
    let (har, _) = ws.export(ExportFormat::Har).await;
    let request = &har_entry(&har, ENVELOPE_11)["request"];
    assert_eq!(request["method"], "POST", "{request}");
    assert_eq!(request["postData"]["mimeType"], XML11, "{request}");
    assert_eq!(
        header_values(&request["headers"], "SOAPAction"),
        [QUOTED_ACTION],
        "{request}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_openapi_post_with_text_xml_body() {
    let ws = protocols(|_| {}).await;
    let (api, _) = ws.export(ExportFormat::Openapi3).await;
    let post = &api["paths"]["/currency.asmx"]["post"];
    assert!(post.is_object(), "{api}");
    assert!(
        post["requestBody"]["content"]["text/xml"].is_object(),
        "{post}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_c_curl_has_soapaction_and_envelope() {
    let ws = protocols(|_| {}).await;
    let text = ws.curl().await;
    assert!(
        text.contains(&format!("-H 'SOAPAction: {QUOTED_ACTION}'")),
        "{text}"
    );
    assert!(text.contains("--data-raw"), "{text}");
    assert!(text.contains("<tns:From>USD</tns:From>"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_d_no_kind_skipped_for_soap() {
    let ws = protocols(|_| {}).await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let (_, warnings) = ws.export(format).await;
        assert!(
            !warnings.iter().any(|d| d.code == "export.kind_skipped"),
            "{format:?}: {warnings:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_d_soap12_one_content_type_with_action() {
    let ws = protocols(|_| {}).await;
    let (v, _) = ws.export(ExportFormat::Postman).await;
    let r = &postman_item(&v, "CurrencyConverter 12")["request"];
    let ct = header_values(&r["header"], "Content-Type");
    assert_eq!(ct.len(), 1, "{r}");
    assert!(ct[0].contains("action="), "{r}");
    assert!(header_values(&r["header"], "SOAPAction").is_empty(), "{r}");

    let (har, _) = ws.export(ExportFormat::Har).await;
    let request = &har_entry(&har, ENVELOPE_12)["request"];
    let ct = header_values(&request["headers"], "Content-Type");
    assert_eq!(ct.len(), 1, "{request}");
    assert!(ct[0].contains("action="), "{request}");
    assert!(
        header_values(&request["headers"], "SOAPAction").is_empty(),
        "{request}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_e_user_content_type_once_and_disabled_soapaction_left_out() {
    let ws = protocols(|r| {
        r.headers = vec![KeyValue::new("Content-Type", "application/xml")];
        r.disabled_auto_headers = vec!["SOAPAction".into()];
    })
    .await;

    let (v, _) = ws.export(ExportFormat::Postman).await;
    let r = &postman_item(&v, "CurrencyConverter")["request"];
    assert_eq!(
        header_values(&r["header"], "Content-Type"),
        ["application/xml"],
        "{r}"
    );
    assert!(header_values(&r["header"], "SOAPAction").is_empty(), "{r}");

    let (har, _) = ws.export(ExportFormat::Har).await;
    let request = &har_entry(&har, ENVELOPE_11)["request"];
    assert_eq!(
        header_values(&request["headers"], "Content-Type"),
        ["application/xml"],
        "{request}"
    );
    assert!(
        header_values(&request["headers"], "SOAPAction").is_empty(),
        "{request}"
    );

    let text = ws.curl().await;
    assert_eq!(text.matches("Content-Type").count(), 1, "{text}");
    assert!(text.contains("application/xml"), "{text}");
    assert!(!text.contains("SOAPAction"), "{text}");
}

/// The only request of the only collection `bytes` import into as `format`.
fn imported_request(format: ImportFormat, bytes: &str) -> Request {
    let imported = sendrook_import::parse(format, bytes.as_bytes()).unwrap();
    let c = &imported.collections[0];
    match &c.items[..] {
        [Item::Request(r)] => r.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac22_f_postman_soap_item_imports_as_http() {
    let item = serde_json::json!({
        "info": {
            "name": "Soapy",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "CurrencyConverter",
            "request": {
                "method": "POST",
                "header": [
                    {"key": "Content-Type", "value": XML11},
                    {"key": "SOAPAction", "value": QUOTED_ACTION}
                ],
                "body": {"mode": "raw", "raw": ENVELOPE_11, "options": {"raw": {"language": "xml"}}},
                "url": {"raw": "{{soapBase}}/currency.asmx"}
            }
        }]
    });
    let r = imported_request(ImportFormat::PostmanCollection, &item.to_string());
    assert_eq!(r.kind, RequestKind::Http, "{r:?}");
    assert_eq!(r.soap, None, "{r:?}");
    assert_eq!(r.method, "POST");
}

#[test]
fn ac22_f_insomnia_soap_request_imports_as_http() {
    let export = serde_json::json!({
        "_type": "export",
        "__export_format": 4,
        "resources": [
            {"_id": "wrk_1", "_type": "workspace", "parentId": null, "name": "Soapy"},
            {
                "_id": "req_1",
                "_type": "request",
                "parentId": "wrk_1",
                "name": "CurrencyConverter",
                "method": "POST",
                "url": "{{soapBase}}/currency.asmx",
                "headers": [
                    {"name": "Content-Type", "value": XML11},
                    {"name": "SOAPAction", "value": QUOTED_ACTION}
                ],
                "body": {"mimeType": "text/xml", "text": ENVELOPE_11}
            }
        ]
    });
    let r = imported_request(ImportFormat::Insomnia4, &export.to_string());
    assert_eq!(r.kind, RequestKind::Http, "{r:?}");
    assert_eq!(r.soap, None, "{r:?}");
    assert_eq!(r.method, "POST");
}
