//! SOAP through IPC: `soap_operations` lists the services of the WSDL a request names (or
//! reports why it cannot), `soap_envelope` builds the sample envelope of an operation.

use sendrook_model::SoapVersion;
use serde_json::{Value, json};

use super::support::*;

fn operations_args(id: sendrook_model::Id) -> Value {
    json!({ "id": id, "refresh": false, "draft": null })
}

#[test]
fn ac15_e_soap_operations_lists_one_service_with_two_ports() {
    let fx = fx();
    let services = ok(
        fx.main(),
        "soap_operations",
        operations_args(fx.ids.currency),
    );
    let list = services["services"].as_array().expect("services array");
    assert_eq!(list.len(), 1, "{services}");
    assert_eq!(list[0]["name"], "CurrencyConverter", "{services}");
    let mut ports: Vec<&str> = list[0]["ports"]
        .as_array()
        .expect("ports array")
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    ports.sort_unstable();
    assert_eq!(
        ports,
        ["CurrencyConverterSoap", "CurrencyConverterSoap12"],
        "{services}"
    );
}

#[test]
fn ac15_e_missing_wsdl_is_wsdl_fetch_failed_with_location_and_status() {
    let fx = fx_with(|_| {
        vec![soap_request(
            "Missing WSDL",
            "{{soapBase}}/missing.wsdl",
            "CurrencyConverterSoap",
            SoapVersion::Soap11,
        )]
    });
    let e = err(fx.main(), "soap_operations", operations_args(fx.extra[0]));
    assert_eq!(code(&e), "soap.wsdl_fetch_failed", "{e}");
    assert_eq!(
        e["detail"]["location"],
        format!("{}/missing.wsdl", fx.soap.base()),
        "{e}"
    );
    assert_eq!(e["detail"]["status"], "404", "{e}");
}

#[test]
fn ac15_f_soap_envelope_returns_the_sample_envelope_of_convert_currency() {
    let fx = fx();
    let r = ok(
        fx.main(),
        "soap_envelope",
        json!({
            "id": fx.ids.currency,
            "service": "CurrencyConverter",
            "port": "CurrencyConverterSoap",
            "operation": "ConvertCurrency",
            "draft": null
        }),
    );
    let envelope = r.as_str().expect("envelope string");
    for part in [
        "<soap:Envelope",
        "http://schemas.xmlsoap.org/soap/envelope/",
        r#"xmlns:tns="http://example.test/currency""#,
        "  <soap:Body>",
        "<tns:ConvertCurrency>",
        "<tns:From></tns:From>",
        "<tns:To></tns:To>",
        "<tns:Amount>0</tns:Amount>",
        "<tns:Mode>half_up</tns:Mode>",
        "<tns:Live>false</tns:Live>",
        "<tns:At>1970-01-01T00:00:00Z</tns:At>",
    ] {
        assert!(
            envelope.contains(part),
            "envelope lacks {part}:\n{envelope}"
        );
    }
    assert!(!envelope.contains("soap:Header"), "{envelope}");
    assert_eq!(envelope.matches("<tns:Parent/>").count(), 1, "{envelope}");
    let lines: Vec<&str> = envelope.lines().map(str::trim).collect();
    let note = lines
        .iter()
        .position(|l| l.starts_with("<tns:Note>") || l.starts_with("<tns:Note/>"))
        .unwrap_or_else(|| panic!("no <tns:Note>:\n{envelope}"));
    assert_eq!(lines[note - 1], "<!-- optional -->", "{envelope}");
}
