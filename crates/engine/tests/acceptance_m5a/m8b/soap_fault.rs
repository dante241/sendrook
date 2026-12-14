//! AC-19.a–d: `sendrook_soap::fault::parse` on SOAP 1.1 / 1.2 Faults and other bodies.

use sendrook_model::SoapVersion;
use sendrook_soap::fault::{FAULT_DETAIL_MAX, Fault, parse};

use super::support::*;

fn fault11(actor: &str, detail: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<soap:Envelope xmlns:soap=\"{SOAP11_NS}\">\n  <soap:Body>\n    <soap:Fault>\n      <faultcode>soap:Client</faultcode>\n      <faultstring>Unknown currency XXX</faultstring>\n{actor}      <detail>{detail}</detail>\n    </soap:Fault>\n  </soap:Body>\n</soap:Envelope>\n"
    )
}

const FAULT12: &str = r#"<?xml version="1.0" encoding="utf-8"?>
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
      <soap:Role>urn:role</soap:Role>
      <soap:Detail><code>E42</code></soap:Detail>
    </soap:Fault>
  </soap:Body>
</soap:Envelope>
"#;

#[test]
fn ac19_a_soap11_fault() {
    assert_eq!(
        parse(fault11("", "<code>E42</code>").as_bytes()),
        Some(Fault {
            version: SoapVersion::Soap11,
            code: "soap:Client".into(),
            subcode: None,
            reason: "Unknown currency XXX".into(),
            actor: None,
            detail: Some("<code>E42</code>".into()),
        })
    );
    let with_actor = fault11("      <faultactor>urn:a</faultactor>\n", "<code>E42</code>");
    let f = parse(with_actor.as_bytes()).unwrap();
    assert_eq!(f.actor.as_deref(), Some("urn:a"));
}

#[test]
fn ac19_b_soap12_fault() {
    let f = parse(FAULT12.as_bytes()).unwrap();
    assert_eq!(f.version, SoapVersion::Soap12);
    assert_eq!(f.code, "soap:Sender");
    assert_eq!(f.subcode.as_deref(), Some("m:UnknownCurrency"));
    assert_eq!(f.reason, "Unknown currency XXX");
    assert_eq!(f.actor.as_deref(), Some("urn:role"));
    assert_eq!(f.detail.as_deref(), Some("<code>E42</code>"));
}

#[test]
fn ac19_c_not_a_fault_is_none() {
    let ok = format!(
        "<soap:Envelope xmlns:soap=\"{SOAP11_NS}\"><soap:Body><ConvertCurrencyResponse xmlns=\"{TNS}\"><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse></soap:Body></soap:Envelope>"
    );
    for body in [
        ok.as_str(),
        "<html><body>hi</body></html>",
        "not xml at all <<<",
        r#"{"fault": "x"}"#,
        "",
    ] {
        assert_eq!(parse(body.as_bytes()), None, "{body:?}");
    }
}

#[test]
fn ac19_d_long_detail_is_cut() {
    assert_eq!(FAULT_DETAIL_MAX, 4096);
    let detail = format!("<code>{}</code>", "x".repeat(6000));
    let f = parse(fault11("", &detail).as_bytes()).unwrap();
    let d = f.detail.unwrap();
    assert!(d.ends_with('…'), "{}", &d[d.len().saturating_sub(20)..]);
    assert!(d.len() <= FAULT_DETAIL_MAX + '…'.len_utf8(), "{}", d.len());
    assert!(d.starts_with("<code>xxx"));
}
