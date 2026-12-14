//! Tests of the SOAP fixture server with a raw HTTP/1.1 client.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use sendrook_model::SoapVersion;
use sendrook_soap::fault;
use sendrook_soap::fixture::{CURRENCY_WSDL, TYPES_XSD, WSDL2_SAMPLE};

use super::{RecordedRequest, SoapOptions, spawn};

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        super::header(&self.headers, name)
    }
}

fn request(method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> String {
    let mut text = format!("{method} {path} HTTP/1.1\r\nhost: fixture\r\n");
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str(&format!("content-length: {}\r\n\r\n{body}", body.len()));
    text
}

fn parse(raw: &[u8]) -> Reply {
    let raw = String::from_utf8(raw.to_vec()).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap();
    let headers = lines
        .map(|l| {
            let (n, v) = l.split_once(':').unwrap();
            (n.to_ascii_lowercase(), v.trim().to_owned())
        })
        .collect();
    Reply {
        status: status.parse().unwrap(),
        headers,
        body: body.to_owned(),
    }
}

fn send(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
    let mut tcp = TcpStream::connect(addr).unwrap();
    tcp.write_all(request(method, path, headers, body).as_bytes())
        .unwrap();
    let mut raw = Vec::new();
    tcp.read_to_end(&mut raw).unwrap();
    parse(&raw)
}

fn get(addr: SocketAddr, path: &str) -> Reply {
    send(addr, "GET", path, &[], "")
}

fn post(addr: SocketAddr, content_type: &str, body: &str) -> Reply {
    send(
        addr,
        "POST",
        "/currency.asmx",
        &[("Content-Type", content_type)],
        body,
    )
}

const CONVERT: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><tns:ConvertCurrency xmlns:tns="http://example.test/currency"><tns:From>USD</tns:From><tns:To>EUR</tns:To></tns:ConvertCurrency></soap:Body></soap:Envelope>"#;

#[test]
fn serves_documents_with_the_address_replaced() {
    let fx = spawn(SoapOptions::default());
    let base = fx.base();
    assert_eq!(base, format!("http://127.0.0.1:{}", fx.addr.port()));

    let wsdl = get(fx.addr, "/currency.wsdl");
    assert_eq!(wsdl.status, 200);
    assert_eq!(wsdl.header("content-type"), Some("text/xml; charset=utf-8"));
    assert_eq!(wsdl.body, CURRENCY_WSDL.replace("{{address}}", &base));
    assert!(wsdl.body.contains(&format!("{base}/currency.asmx")));
    assert!(!wsdl.body.contains("{{address}}"));

    assert_eq!(get(fx.addr, "/types.xsd").body, TYPES_XSD);
    assert_eq!(get(fx.addr, "/common.xsd").status, 200);
    assert_eq!(get(fx.addr, "/v2.wsdl").body, WSDL2_SAMPLE);
    assert_eq!(get(fx.addr, "/missing.wsdl").status, 404);
    assert_eq!(post(fx.addr, "text/xml", "").status, 200);
    assert_eq!(send(fx.addr, "POST", "/other", &[], "").status, 404);

    let paths: Vec<_> = fx
        .requests()
        .into_iter()
        .map(|r| (r.method, r.path))
        .collect();
    let expected = [
        ("GET", "/currency.wsdl"),
        ("GET", "/types.xsd"),
        ("GET", "/common.xsd"),
        ("GET", "/v2.wsdl"),
        ("GET", "/missing.wsdl"),
        ("POST", "/currency.asmx"),
        ("POST", "/other"),
    ]
    .map(|(m, p)| (m.to_owned(), p.to_owned()));
    assert_eq!(paths, expected);
}

#[test]
fn records_lowercase_headers_and_the_body() {
    let fx = spawn(SoapOptions::default());
    send(
        fx.addr,
        "POST",
        "/currency.asmx",
        &[
            ("Content-Type", "text/xml; charset=utf-8"),
            (
                "SOAPAction",
                "\"http://example.test/currency/ConvertCurrency\"",
            ),
        ],
        CONVERT,
    );
    let requests = fx.requests();
    let [
        RecordedRequest {
            method,
            path,
            headers,
            body,
        },
    ] = requests.as_slice()
    else {
        panic!("one request: {requests:?}");
    };
    assert_eq!((method.as_str(), path.as_str()), ("POST", "/currency.asmx"));
    assert_eq!(body, CONVERT);
    let len = CONVERT.len().to_string();
    let expected = [
        ("host", "fixture"),
        ("content-type", "text/xml; charset=utf-8"),
        (
            "soapaction",
            "\"http://example.test/currency/ConvertCurrency\"",
        ),
        ("content-length", len.as_str()),
    ]
    .map(|(n, v)| (n.to_owned(), v.to_owned()));
    assert_eq!(headers.as_slice(), expected);
}

#[test]
fn basic_guards_every_get() {
    let fx = spawn(SoapOptions {
        basic: Some(("u", "p")),
        ..SoapOptions::default()
    });
    let missing = get(fx.addr, "/currency.wsdl");
    assert_eq!(missing.status, 401);
    assert!(missing.header("www-authenticate").is_some());
    // base64("u:p") = "dTpw", base64("u:x") = "dTp4"
    let wrong = send(
        fx.addr,
        "GET",
        "/types.xsd",
        &[("Authorization", "Basic dTp4")],
        "",
    );
    assert_eq!(wrong.status, 401);
    let right = send(
        fx.addr,
        "GET",
        "/types.xsd",
        &[("Authorization", "Basic dTpw")],
        "",
    );
    assert_eq!(right.status, 200);
    assert_eq!(right.body, TYPES_XSD);
    assert_eq!(fx.requests().len(), 3);
}

#[test]
fn soap_11_result_and_fault() {
    let fx = spawn(SoapOptions::default());
    let ok = post(fx.addr, "text/xml; charset=utf-8", CONVERT);
    assert_eq!(ok.status, 200);
    assert_eq!(ok.header("content-type"), Some("text/xml; charset=utf-8"));
    assert!(
        ok.body
            .contains(r#"xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/""#)
    );
    assert!(ok.body.contains(super::RESULT));
    assert_eq!(fault::parse(ok.body.as_bytes()), None);

    let body = CONVERT.replace("<tns:From>USD</tns:From>", "<tns:From>XXX</tns:From>");
    let bad = post(fx.addr, "text/xml; charset=utf-8", &body);
    assert_eq!(bad.status, 500);
    assert_eq!(bad.header("content-type"), Some("text/xml; charset=utf-8"));
    let fault = fault::parse(bad.body.as_bytes()).expect("fault");
    assert_eq!(fault.version, SoapVersion::Soap11);
    assert_eq!(fault.code, "soap:Client");
    assert_eq!(fault.reason, "Unknown currency XXX");
    assert_eq!(fault.detail.as_deref(), Some("<code>E42</code>"));

    // Any element prefix: `From>XXX<`.
    assert_eq!(post(fx.addr, "text/xml", "<From>XXX</From>").status, 500);
}

#[test]
fn soap_12_result_and_fault() {
    let fx = spawn(SoapOptions::default());
    let content_type = "application/soap+xml; charset=utf-8; action=\"x\"";
    let ok = post(fx.addr, content_type, CONVERT);
    assert_eq!(ok.status, 200);
    assert_eq!(
        ok.header("content-type"),
        Some("application/soap+xml; charset=utf-8")
    );
    assert!(
        ok.body
            .contains(r#"xmlns:soap="http://www.w3.org/2003/05/soap-envelope""#)
    );
    assert!(ok.body.contains(super::RESULT));

    let bad = post(fx.addr, content_type, "<m:From>XXX</m:From>");
    assert_eq!(bad.status, 500);
    let fault = fault::parse(bad.body.as_bytes()).expect("fault");
    assert_eq!(fault.version, SoapVersion::Soap12);
    assert_eq!(fault.code, "soap:Sender");
    assert_eq!(fault.subcode.as_deref(), Some("m:UnknownCurrency"));
    assert_eq!(fault.reason, "Unknown currency XXX");
    assert_eq!(fault.detail.as_deref(), Some("<code>E42</code>"));
    assert!(bad.body.contains(r#"<soap:Text xml:lang="en">"#));
}

#[test]
fn tls_serves_localhost() {
    let fx = spawn(SoapOptions {
        tls: true,
        ..SoapOptions::default()
    });
    let base = fx.base();
    assert_eq!(base, format!("https://localhost:{}", fx.addr.port()));
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(fx.ca_pem.as_deref().unwrap().as_bytes()).unwrap())
        .unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let conn =
        rustls::ClientConnection::new(Arc::new(config), ServerName::try_from("localhost").unwrap())
            .unwrap();
    let mut tls = rustls::StreamOwned::new(conn, TcpStream::connect(fx.addr).unwrap());
    tls.write_all(request("GET", "/currency.wsdl", &[], "").as_bytes())
        .unwrap();
    let mut raw = Vec::new();
    tls.read_to_end(&mut raw).unwrap();
    let reply = parse(&raw);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, CURRENCY_WSDL.replace("{{address}}", &base));
}
