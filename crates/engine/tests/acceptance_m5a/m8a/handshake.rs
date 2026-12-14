//! AC-08.a–e: dialect sessions open through the shared send path: URL rewrite, TLS, proxy,
//! pre-request script, skipped post-response script.

use sendrook_engine::fixture::graphql_ws::GqlOptions;
use sendrook_engine::fixture::sio::SioOptions;
use sendrook_model::{Id, RequestEdit};

use super::support::*;

async fn set_proxy(fx: &Dialects, id: Id, url: &str) {
    let mut settings = fx.request(id).await.settings;
    settings.proxy = Some(url.into());
    fx.edit(id, RequestEdit::Settings(settings)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_graphql_ws_url_overrides_the_request_url() {
    let fx = dialects().await;
    let port = fx.gql.addr.port();
    fx.gql_spec(fx.ids.prices, |s| {
        s.url = format!("ws://127.0.0.1:{port}/custom")
    })
    .await;
    let (_live, hs) = fx.open("t", fx.ids.prices).await;
    assert_eq!(fx.gql.handshakes()[0].path_and_query, "/custom");
    assert_eq!(hs.sent.url, format!("ws://127.0.0.1:{port}/custom"));

    // Empty `url`: the request URL with its scheme changed, host/port/path/query kept.
    fx.gql_spec(fx.ids.prices_once, |s| s.url = String::new())
        .await;
    fx.edit(
        fx.ids.prices_once,
        RequestEdit::Url("{{gqlUrl}}/graphql?x=1".into()),
    )
    .await;
    let (_once, hs) = fx.open("u", fx.ids.prices_once).await;
    assert_eq!(hs.sent.url, format!("ws://127.0.0.1:{port}/graphql?x=1"));
    assert_eq!(fx.gql.handshakes()[1].path_and_query, "/graphql?x=1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_https_becomes_wss_for_both_dialects() {
    let fx = dialects_full(
        GqlOptions {
            tls: true,
            ..GqlOptions::default()
        },
        SioOptions {
            tls: true,
            ..SioOptions::default()
        },
        |_, _| {},
    )
    .await;
    let pg = fx.gql.addr.port();
    fx.edit(
        fx.ids.prices,
        RequestEdit::Url(format!("https://localhost:{pg}/graphql")),
    )
    .await;
    let (_g, hs) = fx.open("g", fx.ids.prices).await;
    assert_eq!(hs.sent.url, format!("wss://localhost:{pg}/graphql"));
    assert!(hs.tls.is_some());

    let ps = fx.sio.addr.port();
    fx.edit(
        fx.ids.sio_root,
        RequestEdit::Url(format!("https://localhost:{ps}/admin")),
    )
    .await;
    let (_s, hs) = fx.open("s", fx.ids.sio_root).await;
    assert!(
        hs.sent.url.starts_with(&format!("wss://localhost:{ps}/")),
        "{}",
        hs.sent.url
    );
    assert!(hs.tls.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_request_proxy_gets_connect_for_both_dialects() {
    let fx = dialects().await;
    let proxy = crate::support::proxy(None);
    set_proxy(&fx, fx.ids.prices, &proxy.url).await;
    set_proxy(&fx, fx.ids.sio, &proxy.url).await;
    let _g = fx.open("g", fx.ids.prices).await;
    let _s = fx.open("s", fx.ids.sio).await;
    let connects: Vec<String> = proxy
        .log()
        .iter()
        .filter(|h| h.method == "CONNECT")
        .map(|h| h.target.clone())
        .collect();
    for port in [fx.gql.addr.port(), fx.sio.addr.port()] {
        assert!(
            connects.contains(&format!("127.0.0.1:{port}")),
            "{connects:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_pre_request_script_header_on_both_handshakes() {
    let fx = dialects().await;
    let script = crate::support::pre(r#"pm.request.headers.add({key: "x-pre", value: "1"});"#);
    for id in [fx.ids.prices, fx.ids.sio] {
        fx.edit(id, RequestEdit::Scripts(script.clone())).await;
    }
    let _g = fx.open("g", fx.ids.prices).await;
    let _s = fx.open("s", fx.ids.sio).await;
    assert_eq!(values(&fx.gql.handshakes()[0].headers, "x-pre"), ["1"]);
    assert_eq!(values(&fx.sio.handshakes()[0].headers, "x-pre"), ["1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_post_response_script_skipped_with_warning() {
    let fx = dialects().await;
    let script = crate::support::post(r#"pm.environment.set("ran", "yes");"#);
    for (tab, id) in [("g", fx.ids.prices), ("s", fx.ids.sio)] {
        fx.edit(id, RequestEdit::Scripts(script.clone())).await;
        let (_live, hs) = fx.open(tab, id).await;
        assert!(
            codes(&hs.warnings).contains(&"session.post_skipped".to_string()),
            "{tab}: {:?}",
            hs.warnings
        );
    }
}
