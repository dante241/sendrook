use super::{FAULT_DETAIL_MAX, Fault, parse};
use sendrook_model::SoapVersion;

// Fault bodies of the shared SOAP fixture server (`POST /currency.asmx` with `From` XXX).
const FAULT_11: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
  <soap:Body>
    <soap:Fault>
      <faultcode>soap:Client</faultcode>
      <faultstring>Unknown currency XXX</faultstring>
      <detail><code>E42</code></detail>
    </soap:Fault>
  </soap:Body>
</soap:Envelope>"#;

const FAULT_12: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" xmlns:m="http://example.test/currency">
  <soap:Body>
    <soap:Fault>
      <soap:Code>
        <soap:Value>soap:Sender</soap:Value>
        <soap:Subcode><soap:Value>m:UnknownCurrency</soap:Value></soap:Subcode>
      </soap:Code>
      <soap:Reason>
        <soap:Text xml:lang="de">Unbekannte Währung XXX</soap:Text>
        <soap:Text xml:lang="en">Unknown currency XXX</soap:Text>
      </soap:Reason>
      <soap:Role>urn:gateway</soap:Role>
      <soap:Detail><code>E42</code></soap:Detail>
    </soap:Fault>
  </soap:Body>
</soap:Envelope>"#;

fn fault_11_with(actor: &str, detail: &str) -> String {
    format!(
        r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><soap:Fault><faultcode>soap:Client</faultcode><faultstring>Unknown currency XXX</faultstring>{actor}<detail>{detail}</detail></soap:Fault></soap:Body></soap:Envelope>"#
    )
}

#[test]
fn ac19_a_fault_11_of_the_fixture() {
    assert_eq!(
        parse(FAULT_11.as_bytes()),
        Some(Fault {
            version: SoapVersion::Soap11,
            code: "soap:Client".into(),
            subcode: None,
            reason: "Unknown currency XXX".into(),
            actor: None,
            detail: Some("<code>E42</code>".into()),
        })
    );
}

#[test]
fn ac19_a_faultactor_becomes_actor() {
    let body = fault_11_with("<faultactor>urn:a</faultactor>", "<code>E42</code>");
    let fault = parse(body.as_bytes()).expect("fault");
    assert_eq!(fault.actor.as_deref(), Some("urn:a"));
    assert_eq!(fault.code, "soap:Client");
    assert_eq!(fault.reason, "Unknown currency XXX");
}

#[test]
fn ac19_b_fault_12_prefers_english_reason() {
    assert_eq!(
        parse(FAULT_12.as_bytes()),
        Some(Fault {
            version: SoapVersion::Soap12,
            code: "soap:Sender".into(),
            subcode: Some("m:UnknownCurrency".into()),
            reason: "Unknown currency XXX".into(),
            actor: Some("urn:gateway".into()),
            detail: Some("<code>E42</code>".into()),
        })
    );
}

#[test]
fn ac19_c_envelope_without_fault_is_none() {
    let body = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><ConvertCurrencyResponse xmlns="http://example.test/currency"><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse></soap:Body></soap:Envelope>"#;
    assert_eq!(parse(body.as_bytes()), None);
}

#[test]
fn ac19_c_non_envelope_bodies_are_none() {
    for body in [
        "<Fault><faultcode>soap:Client</faultcode><faultstring>x</faultstring></Fault>",
        "<html><body>Internal error</body></html>",
        "not xml at all <<<",
        r#"{"faultcode":"soap:Client","faultstring":"x"}"#,
        "",
    ] {
        assert_eq!(parse(body.as_bytes()), None, "body {body:?}");
    }
}

#[test]
fn ac19_d_long_detail_is_cut_with_ellipsis() {
    let inner = format!("<code>{}</code>", "x".repeat(5000));
    let body = fault_11_with("", &inner);
    let detail = parse(body.as_bytes())
        .expect("fault")
        .detail
        .expect("detail");
    let kept = detail.strip_suffix('…').expect("ends with an ellipsis");
    assert!(kept.len() <= FAULT_DETAIL_MAX, "kept {} bytes", kept.len());
    assert!(inner.starts_with(kept));
    assert_eq!(FAULT_DETAIL_MAX, 4096);
}

#[test]
fn ac19_d_detail_at_the_limit_is_kept_whole() {
    let inner = "y".repeat(FAULT_DETAIL_MAX);
    let body = fault_11_with("", &inner);
    assert_eq!(
        parse(body.as_bytes()).expect("fault").detail.as_deref(),
        Some(inner.as_str())
    );
}
