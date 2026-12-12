//! Data of the script pipeline tests: the shared `team-api` fixture (fixture server,
//! workspace with collection/folder/request scripts, engine over temp dirs) plus a few
//! builders and accessors used by `scripts_pipeline`, `scripts_errors` and `scripts_chain`.

#![allow(dead_code, unused_imports)]

#[path = "../acceptance_m5a/support.rs"]
mod team;
pub use team::*;

use sendrook_engine::CancellationToken;
use sendrook_model::{Id, Item, Request, ResponseView, SendContext, SentRequest, Workspace};
use sendrook_script::Limits;

/// Sends `id` the way the GUI does (`send_for_tab`, tab `tab-1`).
pub async fn view(t: &Team, id: Id) -> ResponseView {
    t.engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view")
}

/// Value of wire header `name` (case-insensitive) of a sent request.
pub fn sent_header(sent: &SentRequest, name: &str) -> Option<String> {
    sent.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
}

/// `(method, url, headers)` of a wire request.
pub fn wire(sent: &SentRequest) -> (String, String, Vec<(String, String)>) {
    (
        sent.method.clone(),
        sent.url.clone(),
        sent.headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect(),
    )
}

/// Collection `Order` → folder `F` → request `R`; every script logs where it runs and the
/// folder's pre-request sets local `v`, which the request's pre-request logs.
pub fn order_collection(ws: &mut Workspace) -> Id {
    let r = scripted(
        request("R", "GET", &at("/plain")),
        both(
            "console.log(\"pre request\"); console.log(\"v\", pm.variables.get(\"v\"));",
            "console.log(\"post request\");",
        ),
    );
    let id = r.id;
    let mut f = folder("F", vec![Item::Request(r)]);
    f.scripts = both(
        "console.log(\"pre folder\"); pm.variables.set(\"v\", \"from folder\");",
        "console.log(\"post folder\");",
    );
    let mut c = collection("Order", vec![Item::Folder(f)]);
    c.scripts = both(
        "console.log(\"pre collection\");",
        "console.log(\"post collection\");",
    );
    ws.collections.push(c);
    id
}

/// Trusted `team-api` plus collection `Order`; returns `R`'s id.
pub async fn order_team() -> (Team, Id) {
    let mut id = None;
    let t = team_with(TeamOptions::default(), |ws, _| {
        id = Some(order_collection(ws));
    })
    .await;
    t.trust().await;
    (t, id.unwrap())
}

/// Trusted `team-api` with `limits`, plus collection `Lab` holding `requests`.
pub async fn lab_with(limits: Limits, requests: Vec<Request>) -> Team {
    let t = team_with(
        TeamOptions {
            limits,
            ..TeamOptions::default()
        },
        |ws, _| add_lab(ws, requests),
    )
    .await;
    t.trust().await;
    t
}

/// Limits under which no script runtime can even start.
pub fn starved() -> Limits {
    Limits {
        memory_bytes: 1024,
        ..Limits::default()
    }
}

/// Id of the request named `name`, read back from the workspace folder.
pub fn saved_request(t: &Team, name: &str) -> Id {
    fn find(items: &[Item], name: &str) -> Option<Id> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r.id),
            Item::Folder(f) => find(&f.items, name),
            _ => None,
        })
    }
    sendrook_workspace::open(t.root())
        .unwrap()
        .workspace
        .collections
        .iter()
        .find_map(|c| find(&c.items, name))
        .unwrap_or_else(|| panic!("no request {name}"))
}
