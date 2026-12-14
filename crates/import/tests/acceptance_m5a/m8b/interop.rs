//! AC-22.f: a SOAP-looking request (POST + `SOAPAction` + XML body) in a Postman v2.1
//! or Insomnia v4 file imports as plain `kind: http`.

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Body, Item, Request, RequestKind};
use serde_json::json;

const ACTION: &str = "\"http://example.test/currency/ConvertCurrency\"";
const ENVELOPE: &str = "<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"><soap:Body><ConvertCurrency xmlns=\"http://example.test/currency\"><From>USD</From></ConvertCurrency></soap:Body></soap:Envelope>";

fn convert(imported: &Imported) -> &Request {
    fn walk(items: &[Item]) -> Option<&Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.name == "Convert" => Some(r),
            Item::Folder(f) => walk(&f.items),
            _ => None,
        })
    }
    imported
        .collections
        .iter()
        .find_map(|c| walk(&c.items))
        .expect("no request Convert")
}

fn postman() -> Imported {
    let doc = json!({
        "info": {
            "name": "Soapy",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "Convert",
            "request": {
                "method": "POST",
                "url": "http://localhost:8080/currency.asmx",
                "header": [
                    {"key": "Content-Type", "value": "text/xml; charset=utf-8"},
                    {"key": "SOAPAction", "value": ACTION}
                ],
                "body": {"mode": "raw", "raw": ENVELOPE, "options": {"raw": {"language": "xml"}}}
            }
        }]
    });
    parse(ImportFormat::PostmanCollection, doc.to_string().as_bytes()).unwrap()
}

fn insomnia() -> Imported {
    let doc = json!({
        "_type": "export",
        "__export_format": 4,
        "__export_date": "2026-12-01T00:00:00.000Z",
        "__export_source": "insomnia.desktop.app:v2024.1.0",
        "resources": [
            {"_id": "wrk_1", "parentId": null, "name": "Soapy", "scope": "collection", "_type": "workspace"},
            {
                "_id": "req_1",
                "parentId": "wrk_1",
                "_type": "request",
                "name": "Convert",
                "method": "POST",
                "url": "http://localhost:8080/currency.asmx",
                "headers": [
                    {"name": "Content-Type", "value": "text/xml; charset=utf-8"},
                    {"name": "SOAPAction", "value": ACTION}
                ],
                "body": {"mimeType": "text/xml", "text": ENVELOPE}
            }
        ]
    });
    parse(ImportFormat::Insomnia4, doc.to_string().as_bytes()).unwrap()
}

#[test]
fn ac22_f_soap_looking_requests_import_as_http() {
    for (source, imported) in [("postman", postman()), ("insomnia", insomnia())] {
        let r = convert(&imported);
        assert_eq!(r.kind, RequestKind::Http, "{source}");
        assert_eq!(r.soap, None, "{source}");
        assert_eq!(r.method, "POST", "{source}");
        let action: Vec<&str> = r
            .headers
            .iter()
            .filter(|h| h.key.eq_ignore_ascii_case("SOAPAction"))
            .map(|h| h.value.as_str())
            .collect();
        assert_eq!(action, [ACTION], "{source}");
        match &r.body {
            Body::Raw { text, .. } => assert_eq!(text, ENVELOPE, "{source}"),
            other => panic!("{source}: body {other:?}"),
        }
    }
}
