//! AC-10–AC-12: `mock_start` / `mock_list` / `mock_stop` of a spec mock, start errors
//! that leave no socket listening, and the loopback-only bind.

use sendrook_engine::CancellationToken;
use sendrook_http::{Outcome, SendOptions};
use sendrook_model::{MockKnobs, RequestSettings, ResolvedBody, ResolvedRequest, ResponseBody};
use serde_json::Value;

use super::support::*;

fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_start_returns_a_running_info_on_loopback() {
    let fx = users().await;
    let d = def(spec(USERS), MockKnobs::default());
    let info = fx.start(d.clone()).await;
    assert_eq!(info.id, d.id);
    assert!(info.running);
    assert!(info.port > 0);
    // AC-10.a: `url` matches `^http://127\.0\.0\.1:\d+$`, its port = `port`.
    assert_eq!(loopback_port(&info.url), Some(info.port), "{}", info.url);
    assert_eq!(info.url, format!("http://127.0.0.1:{}", info.port));
    assert_eq!((info.operations, info.examples), (5, 0));
    assert_eq!(info.error, None);
    assert_eq!(info.warnings, vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_get_users_through_sendrook_http() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let req = resolved("GET", &format!("{}/v1/users", info.url));
    let out = sendrook_http::send(&req, &SendOptions::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("send: {} {e}", e.code()));
    let Outcome::Completed { response, .. } = out else {
        panic!("cancelled");
    };
    assert_eq!(response.status, 200);
    let ResponseBody::Memory(body) = response.body else {
        panic!("body spilled to a file");
    };
    assert_eq!(body, br#"[{"id":1,"name":"Ada"}]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_keep_alive_and_chunked_request_body() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    let one = raw_request(port, "GET", "/v1/users", &[], None, false);
    assert_eq!(conn.send(&one).await.status, 200);
    assert_eq!(conn.send(&one).await.status, 200);
    let chunked = format!(
        "POST /v1/users HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\n{{\"a\":\r\n2\r\n1}}\r\n0\r\n\r\n"
    );
    let mut conn = Conn::open(port).await;
    assert_eq!(conn.send(chunked.as_bytes()).await.status, 201);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_mock_list_has_the_running_mock() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let list = fx.mocks.mock_list(&fx.engine);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, info.id);
    assert!(list[0].running);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_stop_refuses_connections() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    assert!(fx.mocks.mock_stop(&fx.engine, info.id).await.unwrap());
    assert!(refused(info.port).await, "port {} still open", info.port);
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    assert!(!fx.mocks.mock_stop(&fx.engine, info.id).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_taken_port_is_port_in_use() {
    let fx = users().await;
    let (_hold, port) = taken_port();
    let mut d = def(spec(USERS), MockKnobs::default());
    d.port = port;
    let e = fx.mocks.mock_start(&fx.engine, d).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "mock.port_in_use".into(),
            args(&[("port", &port.to_string())])
        )
    );
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_same_id_twice_is_already_running() {
    let fx = users().await;
    let d = def(spec(USERS), MockKnobs::default());
    fx.start(d.clone()).await;
    let e = fx
        .mocks
        .mock_start(&fx.engine, d.clone())
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        (
            "mock.already_running".into(),
            args(&[("id", &d.id.to_string())])
        )
    );
    assert_eq!(fx.mocks.mock_list(&fx.engine).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_invalid_knobs_name_the_field() {
    let fx = users().await;
    let cases = [
        (knobs(60_001, 0.0), "latency_ms"),
        (knobs(0, 100.5), "error_rate"),
        (knobs(0, -1.0), "error_rate"),
        (knobs(0, f64::NAN), "error_rate"),
    ];
    for (k, field) in cases {
        let e = fx
            .mocks
            .mock_start(&fx.engine, def(spec(USERS), k.clone()))
            .await
            .unwrap_err();
        assert_eq!(
            err(e),
            ("mock.invalid_knobs".into(), args(&[("field", field)])),
            "{k:?}"
        );
        assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_spec_errors_leave_nothing_running() {
    let fx = fx(&[
        ("specs/broken.yaml", MOCK_USERS_BROKEN),
        ("specs/swagger.yaml", PETS_SWAGGER2),
    ])
    .await;
    let cases = [
        ("specs/missing.yaml", "spec.not_found"),
        ("specs/broken.yaml", "spec.syntax"),
        ("specs/swagger.yaml", "spec.version_unsupported"),
    ];
    for (path, code) in cases {
        let e = fx
            .mocks
            .mock_start(&fx.engine, def(spec(path), MockKnobs::default()))
            .await
            .unwrap_err();
        assert_eq!(e.code(), code, "{path}");
        assert_eq!(fx.mocks.mock_list(&fx.engine), vec![], "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_spec_with_lint_errors_still_starts() {
    let fx = fx(&[("specs/users.openapi.yaml", USERS_SPEC)]).await;
    let info = fx
        .start(def(spec("specs/users.openapi.yaml"), MockKnobs::default()))
        .await;
    assert_eq!(get(info.port, "/users").await.status, 200);
}

fn keys(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_binds_loopback_only_and_has_no_host_field() {
    let fx = users().await;
    let d = def(spec(USERS), MockKnobs::default());
    let info = fx.start(d.clone()).await;
    assert_eq!(loopback_port(&info.url), Some(info.port), "{}", info.url);
    assert_eq!(info.warnings, vec![]);
    tokio::net::TcpStream::connect(("127.0.0.1", info.port))
        .await
        .expect("connect 127.0.0.1");
    for v in [
        serde_json::to_value(&d).unwrap(),
        serde_json::to_value(&info).unwrap(),
    ] {
        assert!(!keys(&v).iter().any(|k| k == "host"), "{v}");
    }
}
