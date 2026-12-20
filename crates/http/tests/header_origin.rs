//! Every header in `SentRequest` carries its origin: user rows keep the origin of their
//! `ResolvedHeader`, rows the transport generates or rewrites are `auto`. Local servers only.

use crate::common;

use common::{OK_EMPTY, capture_server, captured_headers, redirect, resolved, route_server};
use sendrook_http::{Outcome, SendOptions, send};
use sendrook_model::{
    HeaderOrigin, HeaderOriginKind, Id, RawLang, ResolvedBody, ResolvedHeader, ResolvedRequest,
    SentHeader, SentRequest,
};
use tokio_util::sync::CancellationToken;

fn origin(kind: HeaderOriginKind, name: &str) -> HeaderOrigin {
    HeaderOrigin {
        kind,
        id: Some(Id::new()),
        name: Some(name.to_owned()),
    }
}

fn row(name: &str, value: &str, origin: &HeaderOrigin) -> ResolvedHeader {
    ResolvedHeader {
        name: name.to_owned(),
        value: value.to_owned(),
        origin: origin.clone(),
    }
}

fn sent_row(h: &ResolvedHeader) -> SentHeader {
    SentHeader {
        name: h.name.clone(),
        value: h.value.clone(),
        origin: h.origin.clone(),
    }
}

async fn completed(req: &ResolvedRequest) -> SentRequest {
    match send(req, &SendOptions::default(), CancellationToken::new()).await {
        Ok(Outcome::Completed { sent, .. }) => sent,
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

fn pairs(sent: &SentRequest) -> Vec<(String, String)> {
    (sent.headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

fn find<'a>(sent: &'a SentRequest, name: &str) -> Vec<&'a SentHeader> {
    (sent.headers.iter())
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .collect()
}

/// AC-10.e: same-name rows are all sent, in order, with their own casing and origin.
#[tokio::test(flavor = "multi_thread")]
async fn ac10e_duplicate_names_keep_order_casing_and_origin() {
    let collection = origin(HeaderOriginKind::Collection, "Team");
    let request = origin(HeaderOriginKind::Request, "Get user");
    let user = vec![
        row("X-Multi", "a", &collection),
        row("X-Multi", "b", &collection),
        row("x-tenant", "beta", &request),
    ];
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.headers = user.clone();
    let sent = completed(&req).await;

    let user_sent: Vec<SentHeader> = (sent.headers.iter())
        .filter(|h| h.name == "X-Multi" || h.name == "x-tenant")
        .cloned()
        .collect();
    assert_eq!(user_sent, user.iter().map(sent_row).collect::<Vec<_>>());
    assert_eq!(pairs(&sent), captured_headers(&rx.await.unwrap()));
}

/// AC-10.e: once a request row `X-Multi: c` has replaced collection rows a, b, the merged
/// request carries only `c`; exactly one `X-Multi: c` is sent, with the request origin.
#[tokio::test(flavor = "multi_thread")]
async fn ac10e_request_row_replacing_multi_sends_only_c() {
    let request = origin(HeaderOriginKind::Request, "Get user");
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.headers = vec![row("X-Multi", "c", &request)];
    let sent = completed(&req).await;

    assert_eq!(find(&sent, "X-Multi"), [&sent_row(&req.headers[0])]);
    // AC-10.g: with no user row overriding them, generated headers are `auto`.
    for name in ["Host", "User-Agent", "Accept", "Accept-Encoding"] {
        let rows = find(&sent, name);
        assert_eq!(rows.len(), 1, "{name}: {:?}", sent.headers);
        assert_eq!(rows[0].origin, HeaderOrigin::auto(), "{name}");
    }
    let wire = captured_headers(&rx.await.unwrap());
    let wire_multi: Vec<&(String, String)> = (wire.iter())
        .filter(|(n, _)| n.eq_ignore_ascii_case("X-Multi"))
        .collect();
    assert_eq!(wire_multi, [&("X-Multi".to_owned(), "c".to_owned())]);
    assert_eq!(pairs(&sent), wire);
}

/// AC-10.g: generated headers are `auto` with no id/name; a user row overriding an auto
/// header keeps the user's origin.
#[tokio::test(flavor = "multi_thread")]
async fn ac10g_generated_headers_are_auto() {
    let folder = origin(HeaderOriginKind::Folder, "Admin");
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let mut req = resolved("POST", &format!("http://{addr}/"));
    req.body = ResolvedBody::Raw {
        lang: RawLang::Json,
        text: "{}".to_owned(),
    };
    req.headers = vec![row("User-Agent", "custom/1", &folder)];
    let sent = completed(&req).await;

    for name in [
        "Host",
        "Accept",
        "Accept-Encoding",
        "Content-Length",
        "Content-Type",
    ] {
        let rows = find(&sent, name);
        assert_eq!(rows.len(), 1, "{name}: {:?}", sent.headers);
        assert_eq!(rows[0].origin, HeaderOrigin::auto(), "{name}");
    }
    assert_eq!(find(&sent, "User-Agent"), [&sent_row(&req.headers[0])]);
    assert_eq!(pairs(&sent), captured_headers(&rx.await.unwrap()));
}

/// AC-10.g: after a 302 the final hop keeps the origin of the surviving user rows; the
/// `Host` the transport rewrites (user Host dropped cross-origin) is `auto`.
#[tokio::test(flavor = "multi_thread")]
async fn ac10g_redirect_final_hop_keeps_user_origins_and_rewritten_host_is_auto() {
    let (addr, recorded) = route_server(|own, path| match path {
        "/start" => redirect(302, &format!("http://localhost:{}/land", own.port())),
        _ => OK_EMPTY.to_vec(),
    })
    .await;
    let collection = origin(HeaderOriginKind::Collection, "Team");
    let request = origin(HeaderOriginKind::Request, "Get user");
    let mut req = resolved("GET", &format!("http://{addr}/start"));
    req.headers = vec![
        row("X-Tenant", "acme", &collection),
        row("Host", &addr.to_string(), &request),
        row("X-Req", "r", &request),
    ];
    let sent = completed(&req).await;

    assert_eq!(sent.url, format!("http://localhost:{}/land", addr.port()));
    assert_eq!(find(&sent, "X-Tenant"), [&sent_row(&req.headers[0])]);
    assert_eq!(find(&sent, "X-Req"), [&sent_row(&req.headers[2])]);
    let host = find(&sent, "Host");
    assert_eq!(host.len(), 1, "{:?}", sent.headers);
    assert_eq!(host[0].value, format!("localhost:{}", addr.port()));
    assert_eq!(host[0].origin, HeaderOrigin::auto());
    let raw = recorded.lock().unwrap()[1].clone();
    assert_eq!(pairs(&sent), captured_headers(&raw));
}
