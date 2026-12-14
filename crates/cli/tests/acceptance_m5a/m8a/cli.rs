//! AC-16.a–b: `sendrook send` on Socket.IO and subscription requests is a setup error.

use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::support::*;

fn refused(fx: &Fixture, file: &str, kind: &str) {
    let missing_env = fx.send(file, "Nope", &[]);
    assert!(
        stderr(&missing_env).contains("env.not_found"),
        "{}",
        stderr(&missing_env)
    );
    let setup_code = missing_env.status.code();
    assert_ne!(setup_code, Some(0));

    let out = fx.send(file, "Local", &[]);
    assert_eq!(out.status.code(), setup_code, "{file}: {}", stderr(&out));
    assert!(
        stderr(&out).contains("send.kind_unsupported"),
        "{}",
        stderr(&out)
    );

    let out = fx.send(file, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), setup_code, "{file}");
    let doc: Value = serde_json::from_str(&stdout(&out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(&out), stderr(&out)));
    assert_eq!(doc["schema"], "sendrook.send/1");
    assert_eq!(doc["error"]["code"], "send.kind_unsupported");
    assert_eq!(doc["error"]["args"]["kind"], kind);
}

#[test]
fn ac16_a_send_socketio_is_kind_unsupported() {
    let fx = Fixture::new();
    refused(&fx, SIO_FILE, "socketio");
    thread::sleep(Duration::from_millis(200));
    assert!(fx.sio.handshakes().is_empty());
}

#[test]
fn ac16_b_send_subscription_is_kind_unsupported() {
    let fx = Fixture::new();
    refused(&fx, PRICES_FILE, "graphql_subscription");
    thread::sleep(Duration::from_millis(200));
    assert!(fx.gql.handshakes().is_empty());
}
