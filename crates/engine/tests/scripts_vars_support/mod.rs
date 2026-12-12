//! Helpers of the script variable-write and `pm.sendRequest` tests, on top of the shared
//! `team-api` fixture (`scripts_support`).

#![allow(dead_code, unused_imports)]

#[path = "../scripts_support/mod.rs"]
mod scripts;
pub use scripts::*;

use std::collections::BTreeMap;
use std::time::Duration;

use sendrook_engine::Engine;
use sendrook_model::{Request, SendContext};
use tokio::sync::broadcast::error::TryRecvError;

/// Bytes of every `environments/*` file of the workspace.
pub fn env_files(t: &Team) -> BTreeMap<String, Vec<u8>> {
    t.files()
        .into_iter()
        .filter(|(k, _)| k.starts_with("environments/"))
        .collect()
}

/// `POST {{baseUrl}}/echo?<query>` with body `{}` and no scripts.
pub fn echo_query(name: &str, query: &str) -> Request {
    json_body(request(name, "POST", &at(&format!("/echo?{query}"))), "{}")
}

/// `GET {{baseUrl}}/plain` running `scripts`.
pub fn plain(name: &str, scripts: sendrook_model::Scripts) -> Request {
    scripted(request(name, "GET", &at("/plain")), scripts)
}

/// Query value `key` of the last request the server got on `/echo`.
pub fn last_echo_query(t: &Team, key: &str) -> Option<String> {
    query_of(
        &hits_on(&t.server, "/echo").pop().expect("no /echo request"),
        key,
    )
}

/// Header `name` of the last request the server got on `/echo`.
pub fn last_echo_header(t: &Team, name: &str) -> Option<String> {
    hits_on(&t.server, "/echo")
        .pop()
        .expect("no /echo request")
        .header(name)
}

/// Sends `id` through another engine (completed exchange expected).
pub async fn send_with(engine: &Engine, id: sendrook_model::Id) -> Done {
    done(
        engine
            .execute(
                id,
                SendContext::default(),
                sendrook_engine::CancellationToken::new(),
            )
            .await
            .unwrap(),
    )
}

/// Workspace events received so far whose `vars_revision` is above `above`.
pub async fn vars_events_above(
    rx: &mut tokio::sync::broadcast::Receiver<sendrook_model::WorkspaceEvent>,
    above: u64,
) -> usize {
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut count = 0;
    loop {
        match rx.try_recv() {
            Ok(e) if e.vars_revision > above => count += 1,
            Ok(_) | Err(TryRecvError::Lagged(_)) => {}
            Err(_) => return count,
        }
    }
}
