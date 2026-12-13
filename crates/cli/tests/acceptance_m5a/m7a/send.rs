//! AC-04.f and AC-15.d: `sendrook send` on the new request kinds.

use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::support::*;

/// The keys of a JSON object text, in the order written.
fn key_order(text: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(text).unwrap();
    let mut keys: Vec<(usize, String)> = v
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (text.find(&format!("\"{k}\":")).unwrap(), k.clone()))
        .collect();
    keys.sort();
    keys.into_iter().map(|(_, k)| k).collect()
}

#[test]
fn ac04_f_cli_send_graphql_posts_the_wire_body() {
    let fx = Fixture::new();
    let out = fx.send(COUNTRIES_FILE, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(doc["schema"], "sendrook.send/1");
    assert_eq!(doc["response"]["status"], 200);

    let hits = fx.gql.hits();
    assert_eq!(hits.len(), 1, "{hits:?}");
    let hit = &hits[0];
    assert_eq!(hit.method, "POST");
    assert_eq!(hit.target, "/graphql");
    assert_eq!(
        hit.header("Authorization").as_deref(),
        Some("Bearer t-plain")
    );
    let body = String::from_utf8(hit.body.clone()).unwrap();
    assert_eq!(key_order(&body), ["query", "variables", "operationName"]);
    // The same bytes the engine puts on the wire for every caller.
    let expected = format!(
        "{{\"query\":{},\"variables\":{{\"continent\":\"AS\"}},\"operationName\":\"Countries\"}}",
        serde_json::to_string(COUNTRIES_QUERY).unwrap()
    );
    assert_eq!(body, expected);
}

#[test]
fn ac15_d_cli_send_realtime_is_kind_unsupported() {
    let fx = Fixture::new();
    let missing_env = fx.send(GET_JSON_FILE, "Nope", &[]);
    assert!(
        stderr(&missing_env).contains("env.not_found"),
        "{}",
        stderr(&missing_env)
    );
    let setup_code = missing_env.status.code();
    assert_ne!(setup_code, Some(0));

    for (file, kind) in [(CHAT_FILE, "websocket"), (PRICES_FILE, "sse")] {
        let out = fx.send(file, "Local", &[]);
        assert_eq!(out.status.code(), setup_code, "{file}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("send.kind_unsupported"),
            "{}",
            stderr(&out)
        );

        let out = fx.send(file, "Local", &["--format", "json"]);
        assert_eq!(out.status.code(), setup_code, "{file}");
        let doc: Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(doc["schema"], "sendrook.send/1");
        assert_eq!(doc["error"]["code"], "send.kind_unsupported");
        assert_eq!(doc["error"]["args"]["kind"], kind);
    }
    thread::sleep(Duration::from_millis(200));
    assert_eq!(fx.ws.count(), 0);
    assert_eq!(fx.sse.count(), 0);
}
