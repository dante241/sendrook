//! AC-13–AC-15: live knobs (latency, error rate, seed, `mock_update` without restart),
//! the traffic ring (`seq`, limit 200, masked query values) and `MockEvent`s.

use std::time::{Duration, Instant};

use sendrook_model::{Id, MockEvent, MockHitSource, MockKnobs};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_latency_delays_the_reply_and_the_hit() {
    let fx = users().await;
    let info = fx.start_users(knobs(300, 0.0)).await;
    let t = Instant::now();
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    assert!(
        t.elapsed() >= Duration::from_millis(300),
        "{:?}",
        t.elapsed()
    );
    let hit = &fx.hits(info.id, 1).await[0];
    assert!(hit.ms >= 300, "{hit:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_error_rate_100_fails_every_request() {
    let fx = users().await;
    let info = fx.start_users(knobs(0, 100.0)).await;
    for _ in 0..5 {
        let r = get(info.port, "/v1/users").await;
        assert_eq!(r.status, 500);
        assert_eq!(r.json()["code"], "mock.injected_error");
    }
}

async fn statuses(port: u16) -> Vec<u16> {
    let mut out = vec![];
    for _ in 0..20 {
        out.push(get(port, "/v1/users").await.status);
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_same_seed_same_status_sequence() {
    let fx = users().await;
    let mut a = def(spec(USERS), knobs(0, 50.0));
    a.seed = Some(7);
    let mut b = a.clone();
    b.id = Id::new();
    let a = fx.start(a).await;
    let first = statuses(a.port).await;
    let b = fx.start(b).await;
    let second = statuses(b.port).await;
    assert_eq!(first, second);
    assert!(first.contains(&200) && first.contains(&500), "{first:?}");
    let unseeded = fx.start_users(knobs(0, 50.0)).await;
    let r = get(unseeded.port, "/v1/users").await;
    assert!([200, 500].contains(&r.status));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_stop_does_not_wait_for_a_sleeping_request() {
    let fx = users().await;
    let info = fx.start_users(knobs(30_000, 0.0)).await;
    let port = info.port;
    let pending = tokio::spawn(async move {
        let mut conn = Conn::open(port).await;
        let raw = raw_request(port, "GET", "/v1/users", &[], None, true);
        conn.stream.write_all(&raw).await.ok();
        let mut sink = vec![];
        conn.stream.read_to_end(&mut sink).await.ok();
    });
    // The request is in its latency sleep well before this.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let t = Instant::now();
    assert!(fx.mocks.mock_stop(&fx.engine, info.id).await.unwrap());
    assert!(t.elapsed() <= Duration::from_secs(1), "{:?}", t.elapsed());
    tokio::time::timeout(BUDGET, pending)
        .await
        .expect("request still pending 2 s after stop")
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_update_changes_knobs_in_place() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let updated = fx
        .mocks
        .mock_update(&fx.engine, info.id, knobs(0, 100.0))
        .await
        .unwrap();
    assert_eq!(updated.knobs, knobs(0, 100.0));
    assert_eq!((updated.port, &updated.url), (info.port, &info.url));
    let r = get(info.port, "/v1/users").await;
    assert_eq!(r.status, 500);
    assert_eq!(r.json()["code"], "mock.injected_error");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_open_keep_alive_connection_survives_update() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    let one = raw_request(port, "GET", "/v1/users", &[], None, false);
    assert_eq!(conn.send(&one).await.status, 200);
    fx.mocks
        .mock_update(&fx.engine, info.id, knobs(0, 100.0))
        .await
        .unwrap();
    assert_eq!(conn.send(&one).await.status, 500);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_update_emits_changed_with_new_knobs() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let mut rx = fx.mocks.subscribe_mocks();
    fx.mocks
        .mock_update(&fx.engine, info.id, knobs(0, 100.0))
        .await
        .unwrap();
    let got = changed_where(&mut rx, info.id, |i| i.knobs.error_rate == 100.0).await;
    assert!(got.running);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_invalid_update_keeps_knobs_and_unknown_id_is_not_found() {
    let fx = users().await;
    let info = fx.start_users(knobs(10, 0.0)).await;
    let e = fx
        .mocks
        .mock_update(&fx.engine, info.id, knobs(60_001, 0.0))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "mock.invalid_knobs");
    assert_eq!(fx.mocks.mock_list(&fx.engine)[0].knobs, knobs(10, 0.0));
    let nope = Id::new();
    let e = fx
        .mocks
        .mock_update(&fx.engine, nope, MockKnobs::default())
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        ("mock.not_found".into(), args(&[("id", &nope.to_string())]))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_hits_have_every_field_and_count_from_one() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    get(info.port, "/v1/users?page=2").await;
    http(info.port, "POST", "/v1/users", &[], None).await;
    get(info.port, "/v1/nope").await;
    let hits = fx.hits(info.id, 3).await;
    let seen: Vec<_> = hits
        .iter()
        .map(|h| {
            (
                h.mock,
                h.seq,
                h.method.as_str(),
                h.path.as_str(),
                h.status,
                h.source.clone(),
                h.operation.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            (
                info.id,
                1,
                "GET",
                "/v1/users?page=2",
                200,
                MockHitSource::SpecExample,
                Some("GET /users")
            ),
            (
                info.id,
                2,
                "POST",
                "/v1/users",
                201,
                MockHitSource::SpecExample,
                Some("POST /users")
            ),
            (
                info.id,
                3,
                "GET",
                "/v1/nope",
                404,
                MockHitSource::NoRoute,
                None
            ),
        ]
    );
    assert!(hits.iter().all(|h| h.at_ms > 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_traffic_events_arrive_in_seq_order() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let mut rx = fx.mocks.subscribe_mocks();
    for _ in 0..3 {
        get(info.port, "/v1/users").await;
    }
    let mut seqs = vec![];
    for _ in 0..3 {
        if let MockEvent::Traffic { hit } =
            event_where(&mut rx, WAIT, |e| matches!(e, MockEvent::Traffic { .. })).await
        {
            seqs.push(hit.seq);
        }
    }
    assert_eq!(seqs, vec![1, 2, 3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_ring_keeps_the_last_200() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    let one = raw_request(port, "GET", "/v1/users", &[], None, false);
    for _ in 0..250 {
        assert_eq!(conn.send(&one).await.status, 200);
    }
    let (m, e) = (&fx.mocks, &fx.engine);
    let id = info.id;
    let hits = eventually(WAIT, || async move {
        m.mock_traffic(e, id)
            .ok()
            .filter(|h| h.last().is_some_and(|l| l.seq == 250))
    })
    .await
    .expect("hit 250 never recorded");
    assert_eq!(hits.len(), 200);
    let seqs: Vec<u64> = hits.iter().map(|h| h.seq).collect();
    assert_eq!(seqs, (51..=250).collect::<Vec<u64>>());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_sensitive_query_values_are_masked_and_no_headers_or_body() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    get(info.port, "/v1/users?page=1&token=abc").await;
    get(info.port, "/v1/users?Access_Token=x").await;
    let hits = fx.hits(info.id, 2).await;
    assert_eq!(hits[0].path, "/v1/users?page=1&token=***");
    assert_eq!(hits[1].path, "/v1/users?Access_Token=***");
    let v = serde_json::to_value(&hits[0]).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "at_ms",
            "method",
            "mock",
            "ms",
            "operation",
            "path",
            "seq",
            "source",
            "status"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_changed_on_start_and_stop_and_unknown_traffic_id() {
    let fx = users().await;
    let mut rx = fx.mocks.subscribe_mocks();
    let info = fx.start_users(MockKnobs::default()).await;
    changed_where(&mut rx, info.id, |i| i.running).await;
    fx.mocks.mock_stop(&fx.engine, info.id).await.unwrap();
    changed_where(&mut rx, info.id, |i| !i.running).await;
    let e = fx.mocks.mock_traffic(&fx.engine, Id::new()).unwrap_err();
    assert_eq!(e.code(), "mock.not_found");
}
