//! AC-03.a–d: changing a request to and from MQTT / SOAP, and creating one.

use sendrook_model::{
    Body, KeyValue, MqttSpec, RawLang, Request, RequestEdit, RequestKind, SOAP11_EMPTY_ENVELOPE,
    SoapSpec,
};

use super::support::*;

/// `Ping`: `GET https://api.test/ping`, header `x-a: 1`, body JSON `{}`.
fn ping() -> Request {
    let mut r = request("Ping", RequestKind::Http, "GET", "https://api.test/ping");
    r.headers = vec![KeyValue::new("x-a", "1")];
    r.body = Body::raw(RawLang::Json, "{}");
    r
}

#[test]
fn ac03_a_http_to_mqtt_keeps_method_url_headers_body() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Mqtt));
    assert_eq!(r.kind, RequestKind::Mqtt);
    assert_eq!(r.mqtt, Some(MqttSpec::default()));
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, "https://api.test/ping");
    assert_eq!(r.headers, ping().headers);
    assert_eq!(r.body, Body::raw(RawLang::Json, "{}"));
}

#[test]
fn ac03_b_http_to_soap_posts_the_empty_envelope() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Soap));
    assert_eq!(r.kind, RequestKind::Soap);
    assert_eq!(r.method, "POST");
    assert_eq!(r.body, Body::raw(RawLang::Xml, SOAP11_EMPTY_ENVELOPE));
    assert!(SOAP11_EMPTY_ENVELOPE.contains("<soap:Envelope"));
    assert!(SOAP11_EMPTY_ENVELOPE.contains("http://schemas.xmlsoap.org/soap/envelope/"));
    assert_eq!(r.soap, Some(SoapSpec::default()));

    let mut xml = ping();
    xml.body = Body::raw(RawLang::Xml, "<a/>");
    xml.apply(RequestEdit::Kind(RequestKind::Soap));
    assert_eq!(xml.body, Body::raw(RawLang::Xml, "<a/>"));
}

#[test]
fn ac03_c_blocks_and_body_kept_across_kind_changes() {
    let mut m = ping();
    m.apply(RequestEdit::Kind(RequestKind::Mqtt));
    m.mqtt.as_mut().unwrap().client_id = "c1".into();
    m.apply(RequestEdit::Kind(RequestKind::Http));
    m.apply(RequestEdit::Kind(RequestKind::Mqtt));
    assert_eq!(m.mqtt.as_ref().unwrap().client_id, "c1");

    let mut s = ping();
    s.apply(RequestEdit::Kind(RequestKind::Soap));
    s.soap.as_mut().unwrap().service = "S".into();
    s.body = Body::raw(RawLang::Xml, "<edited/>");
    s.apply(RequestEdit::Kind(RequestKind::Http));
    s.apply(RequestEdit::Kind(RequestKind::Soap));
    assert_eq!(s.soap.as_ref().unwrap().service, "S");
    assert_eq!(s.body, Body::raw(RawLang::Xml, "<edited/>"));
}

#[test]
fn ac03_d_new_of_kind_mqtt_and_soap() {
    let m = Request::new_of_kind("M", RequestKind::Mqtt);
    assert_eq!(m.kind, RequestKind::Mqtt);
    assert_eq!(m.method, "GET");
    assert_eq!(m.body, Body::None);
    assert_eq!(m.mqtt, Some(MqttSpec::default()));

    let s = Request::new_of_kind("S", RequestKind::Soap);
    assert_eq!(s.kind, RequestKind::Soap);
    assert_eq!(s.method, "POST");
    assert_eq!(s.body, Body::raw(RawLang::Xml, SOAP11_EMPTY_ENVELOPE));
    assert_eq!(s.soap, Some(SoapSpec::default()));
}
