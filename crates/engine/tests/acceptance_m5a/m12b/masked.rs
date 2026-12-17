//! The masked read, the trust gate and the masked send of the engine on workspaces W
//! and U over server S.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-14.a | `ac14_a_request_masked_hides_typed_credentials_and_body_leaks` |
//! | AC-15.a | `ac15_a_trusted_gate_passes_only_a_trusted_workspace` |
//! | AC-17.a | `ac17_a_send_json_masked_returns_the_masked_answer` |
//! | AC-17.e | `ac17_e_server_gets_real_values_the_masked_send_hides_them` |

use sendrook_engine::CancellationToken;
use sendrook_model::{EnvironmentSelection, SendContext, TrustDecision};
use sendrook_test_support::ai::EchoServer;
use serde_json::{Value, json};

use super::support::{
    CAP, HEADER_KEY, JWT, Machine, PEM_BODY, QUERY_KEY, SECRET, assert_no_secret, fail, must, shop,
};

fn dev(id: sendrook_model::Id) -> SendContext {
    SendContext {
        environment: EnvironmentSelection::Id(id),
        ..SendContext::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_request_masked_hides_typed_credentials_and_body_leaks() {
    let s = EchoServer::start().await;
    let m = Machine::new();
    let w = shop(&m, "w", &s.url(), 9, true).await;
    let masked = must(w.engine.request_masked(w.post_json).await);
    assert!(!masked.unsaved);
    let r = serde_json::to_value(&masked.request).unwrap();
    let rows = |field: &str| r[field].as_array().cloned().unwrap_or_default();
    let param = (rows("params").into_iter())
        .find(|p| p["key"] == "api_key")
        .expect("param api_key");
    assert_eq!(param["value"], json!("***"));
    let header = (rows("headers").into_iter())
        .find(|h| h["key"] == "X-Api-Key")
        .expect("header X-Api-Key");
    assert_eq!(header["value"], json!("***"));
    assert!(
        r["auth"].to_string().contains("{{token}}"),
        "auth: {}",
        r["auth"]
    );
    let body = r["body"].to_string();
    assert!(!body.contains(JWT), "{body}");
    assert!(!body.contains(PEM_BODY), "{body}");
    assert!(body.contains("***"), "{body}");
    assert_no_secret(&serde_json::to_string(&masked).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_trusted_gate_passes_only_a_trusted_workspace() {
    let s = EchoServer::start().await;
    let m = Machine::new();
    let w = shop(&m, "w", &s.url(), 9, true).await;
    let u = shop(&m, "u", &s.url(), 9, false).await;
    let (code, _) = fail(u.engine.trusted_gate().await);
    assert_eq!(code, "workspace.trust_required");
    must(u.engine.set_workspace_trust(TrustDecision::Deny).await);
    let (code, _) = fail(u.engine.trusted_gate().await);
    assert_eq!(code, "workspace.trust_required");
    must(w.engine.trusted_gate().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_send_json_masked_returns_the_masked_answer() {
    let s = EchoServer::start().await;
    let m = Machine::new();
    let w = shop(&m, "w", &s.url(), 9, true).await;
    let sent = must(
        w.engine
            .send_json_masked(w.post_json, dev(w.dev), CancellationToken::new(), CAP)
            .await,
    );
    assert_eq!(sent.status, 200);
    assert!(!sent.truncated);
    assert!(!sent.binary);
    assert!(!sent.cancelled);
    assert_eq!(sent.content_type.as_deref(), Some("application/json"));
    assert!(sent.url.contains("api_key=***"), "{}", sent.url);
    let v = serde_json::to_value(&sent).unwrap();
    for h in v["headers"].as_array().unwrap() {
        let keys: Vec<&String> = h.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["name", "value"], "{h}");
    }
    let body = sent.body.as_deref().expect("a text body");
    assert!(!body.contains(JWT), "{body}");
    assert!(body.contains("***"), "{body}");
    assert_no_secret(&serde_json::to_string(&sent).unwrap());
    assert_eq!(s.hits(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_server_gets_real_values_the_masked_send_hides_them() {
    let s = EchoServer::start().await;
    let m = Machine::new();
    let w = shop(&m, "w", &s.url(), 9, true).await;
    let plain: Value = must(
        w.engine
            .send_json(w.echo, dev(w.dev), CancellationToken::new())
            .await,
    );
    let reflected = plain["response"]["body"]["text"].as_str().unwrap();
    for v in [SECRET, HEADER_KEY, QUERY_KEY] {
        assert!(reflected.contains(v), "{v} not reflected:\n{reflected}");
    }
    let sent = must(
        w.engine
            .send_json_masked(w.echo, dev(w.dev), CancellationToken::new(), CAP)
            .await,
    );
    assert_eq!(sent.status, 200);
    let text = serde_json::to_string(&sent).unwrap();
    assert_no_secret(&text);
    assert!(text.contains("***"), "{text}");
    assert_eq!(s.hits(), 2);
}
