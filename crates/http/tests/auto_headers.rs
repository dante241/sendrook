//! `auto_headers` is the single source for the headers the transport adds: what it
//! reports as active is exactly what goes on the wire. Local servers only.

use crate::common;

use common::{OK_EMPTY, capture_server, captured_headers, headers, resolved};
use sendrook_http::{Outcome, SendOptions, auto_headers, send};
use sendrook_model::{AutoHeader, RawLang, ResolvedBody, ResolvedRequest};
use tokio_util::sync::CancellationToken;

const USER_AGENT: &str = concat!("sendrook/", env!("CARGO_PKG_VERSION"));

/// Points `req` at a capture server, sends it and returns the request's header lines.
async fn wire_headers(req: &mut ResolvedRequest) -> Vec<(String, String)> {
    let (addr, rx) = capture_server(OK_EMPTY).await;
    req.url = format!("http://{addr}/");
    match send(req, &SendOptions::default(), CancellationToken::new()).await {
        Ok(Outcome::Completed { .. }) => {}
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
    captured_headers(&rx.await.unwrap())
}

fn row<'a>(rows: &'a [AutoHeader], name: &str) -> &'a AutoHeader {
    rows.iter()
        .find(|r| r.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no auto header {name} in {rows:?}"))
}

fn named<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .collect()
}

/// Active auto rows (not disabled, not overridden) must equal the wire headers that are
/// not the user's own; a `None` value (computed at send time) matches any value.
fn assert_active_rows_match_wire(req: &ResolvedRequest, wire: &[(String, String)]) {
    let rows = auto_headers(req);
    let active: Vec<&AutoHeader> = rows
        .iter()
        .filter(|r| !r.disabled && !r.overridden)
        .collect();
    let auto_on_wire: Vec<&(String, String)> = (wire.iter())
        .filter(|(n, v)| !req.headers.iter().any(|u| &u.name == n && &u.value == v))
        .collect();
    assert_eq!(
        active.len(),
        auto_on_wire.len(),
        "active rows {active:?} vs wire auto headers {auto_on_wire:?}"
    );
    for r in &active {
        let sent = named(wire, &r.name);
        assert_eq!(sent.len(), 1, "{} sent {sent:?}", r.name);
        if let Some(value) = &r.value {
            assert_eq!(sent[0], value, "{} value", r.name);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn auto_headers_report_host_user_agent_accept_and_encoding() {
    let mut req = resolved("GET", "");
    wire_headers(&mut req).await;
    let rows = auto_headers(&req);
    let host = url::Url::parse(&req.url).unwrap();
    let host = format!("{}:{}", host.host_str().unwrap(), host.port().unwrap());
    assert_eq!(row(&rows, "Host").value.as_deref(), Some(host.as_str()));
    assert_eq!(row(&rows, "User-Agent").value.as_deref(), Some(USER_AGENT));
    assert_eq!(row(&rows, "Accept").value.as_deref(), Some("*/*"));
    row(&rows, "Accept-Encoding");
    assert!(rows.iter().all(|r| !r.disabled && !r.overridden));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06e_disabled_accept_is_flagged_and_not_sent() {
    let mut req = resolved("GET", "");
    req.disabled_auto_headers = vec!["Accept".to_owned()];
    let wire = wire_headers(&mut req).await;
    let rows = auto_headers(&req);
    assert!(row(&rows, "Accept").disabled);
    assert!(named(&wire, "Accept").is_empty(), "wire {wire:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06f_user_header_overrides_auto_one_on_the_wire() {
    let mut req = resolved("GET", "");
    req.headers = headers(&[("user-agent", "x")]);
    let wire = wire_headers(&mut req).await;
    let rows = auto_headers(&req);
    let ua = row(&rows, "User-Agent");
    assert_eq!(ua.name, "User-Agent");
    assert!(ua.overridden);
    assert_eq!(ua.value.as_deref(), Some(USER_AGENT));
    assert_eq!(named(&wire, "User-Agent"), vec!["x"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06g_active_rows_are_exactly_the_auto_headers_sent_without_body() {
    let mut req = resolved("GET", "");
    req.headers = headers(&[("X-Trace", "1")]);
    let wire = wire_headers(&mut req).await;
    assert_active_rows_match_wire(&req, &wire);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06g_active_rows_are_exactly_the_auto_headers_sent_with_body() {
    let mut req = resolved("POST", "");
    req.headers = headers(&[
        ("Content-Type", "application/json"),
        ("accept", "text/plain"),
    ]);
    req.body = ResolvedBody::Raw {
        lang: RawLang::Json,
        text: r#"{"a":1}"#.to_owned(),
    };
    let wire = wire_headers(&mut req).await;
    row(&auto_headers(&req), "Content-Length");
    assert_active_rows_match_wire(&req, &wire);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06g_disabled_rows_are_not_sent() {
    let mut req = resolved("POST", "");
    req.disabled_auto_headers = vec!["User-Agent".to_owned(), "Accept-Encoding".to_owned()];
    req.body = ResolvedBody::Raw {
        lang: RawLang::Text,
        text: "hello".to_owned(),
    };
    let wire = wire_headers(&mut req).await;
    let rows = auto_headers(&req);
    assert!(row(&rows, "User-Agent").disabled);
    assert!(row(&rows, "Accept-Encoding").disabled);
    assert_active_rows_match_wire(&req, &wire);
}
