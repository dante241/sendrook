use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::*;

fn decoded(b64: &str) -> String {
    String::from_utf8(STANDARD.decode(b64).unwrap()).unwrap()
}

fn verifies(pubkey: &str, bytes: &[u8], sig: &str) -> bool {
    let pk = minisign_verify::PublicKey::decode(&decoded(pubkey)).unwrap();
    let sig = minisign_verify::Signature::decode(&decoded(sig)).unwrap();
    pk.verify(bytes, &sig, true).is_ok()
}

#[test]
fn signature_verifies_with_its_own_pubkey() {
    let key = UpdateKey::generate();
    let bytes = vec![7u8; 4096];
    assert!(verifies(&key.pubkey(), &bytes, &key.sign(&bytes)));
}

#[test]
fn signature_of_another_key_or_other_bytes_is_rejected() {
    let key = UpdateKey::generate();
    let other = UpdateKey::generate();
    let bytes = b"artifact".to_vec();
    assert!(!verifies(&key.pubkey(), &bytes, &other.sign(&bytes)));
    assert!(!verifies(&key.pubkey(), b"tampered", &key.sign(&bytes)));
}

#[test]
fn latest_json_announces_the_release_for_this_platform() {
    let latest = latest_json("9.9.9", Some("notes"), "http://h/a.tar.gz", "SIG");
    assert_eq!(latest["version"], "9.9.9");
    assert_eq!(latest["notes"], "notes");
    let entry = &latest["platforms"][platform_key()];
    assert_eq!(entry["url"], "http://h/a.tar.gz");
    assert_eq!(entry["signature"], "SIG");
    assert!(latest_json("1.0.0", None, "u", "s").get("notes").is_none());
}

async fn send(server: &UpdateServer, raw: &str) -> String {
    let mut tcp = TcpStream::connect(server.addr).await.unwrap();
    tcp.write_all(raw.as_bytes()).await.unwrap();
    let mut out = String::new();
    tcp.read_to_string(&mut out).await.unwrap();
    out
}

#[tokio::test]
async fn server_serves_set_paths_and_records_every_request() {
    let server = UpdateServer::start().await;
    server.set("latest.json", 200, b"{}".to_vec());
    assert!(server.url("latest.json").ends_with("/latest.json"));

    let ok = send(
        &server,
        "POST /latest.json?target=x HTTP/1.1\r\nHost: h\r\nX-Probe: Yes\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
    )
    .await;
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    assert!(ok.ends_with("{}"), "{ok}");

    let missing = send(
        &server,
        "GET /nope HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");

    let reqs = server.requests();
    assert_eq!(reqs.len(), 2, "{reqs:?}");
    let r = &reqs[0];
    assert_eq!(r.method, "POST");
    assert_eq!(r.path, "/latest.json");
    assert_eq!(r.query.as_deref(), Some("target=x"));
    assert_eq!(r.body_len, 5);
    assert!(
        r.headers
            .contains(&("x-probe".to_owned(), "Yes".to_owned())),
        "{r:?}"
    );
    assert_eq!(reqs[1].path, "/nope");
    assert_eq!(reqs[1].query, None);
    assert_eq!(reqs[1].body_len, 0);
}
