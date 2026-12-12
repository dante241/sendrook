//! `Engine::send_json`, the `sendrook.send/1` document (AC-20.g, AC-20.i).

use sendrook_engine::CancellationToken;
use sendrook_model::{EnvironmentSelection, SendContext, UntrustedScripts};

use super::support::*;

#[tokio::test]
async fn ac20_g_send_json_cancelled_before_the_call() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let doc = s
        .engine
        .send_json(s.ids.get_customer, SendContext::default(), cancel)
        .await
        .unwrap();
    assert_eq!(doc["cancelled"], true);
    assert!(doc["response"].is_null());
    assert!(doc["sent"].is_null());
    assert!(doc["error"].is_null());
}

#[tokio::test]
async fn ac20_i_send_json_masks_the_secret() {
    let s = shop().await;
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(s.ids.secure),
        untrusted_scripts: UntrustedScripts::Run,
        ..SendContext::default()
    };
    let doc = s
        .engine
        .send_json(s.ids.get_customer, ctx, CancellationToken::new())
        .await
        .unwrap();
    let token = doc["sent"]["headers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("x-token"))
        })
        .expect("no x-token")["value"]
        .clone();
    assert_eq!(token, "***");
    assert_eq!(doc["script_logs"][0]["text"], "token ***");
    assert!(!serde_json::to_string(&doc).unwrap().contains(SECRET));
}
