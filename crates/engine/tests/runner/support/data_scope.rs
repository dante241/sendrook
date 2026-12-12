//! `team-api` plus request `Create order`, which shows the data row and the iteration on
//! the wire: body `customer`, headers `x-it`, `x-count` and `x-keys`.

#![allow(dead_code, unused_imports)]

#[path = "../../acceptance_m5a/support.rs"]
mod team;
pub use team::*;

use sendrook_model::{IterationInfo, Request, SendContext, Variables};

/// Pre-request: local `it` = `pm.info.iteration` (the `x-it` header reads `{{it}}`), header
/// `x-count` = `pm.info.iterationCount`, `x-keys` = data keys joined by `+`; logs what
/// `pm.variables` and `pm.iterationData` read and whether `toObject()` is a copy.
pub const CREATE_ORDER_PRE: &str = concat!(
    "pm.variables.set(\"it\", String(pm.info.iteration));\n",
    "pm.request.headers.add({key: \"x-count\", value: String(pm.info.iterationCount)});\n",
    "pm.request.headers.add({key: \"x-keys\", value: Object.keys(pm.iterationData.toObject()).join(\"+\")});\n",
    "console.log(\"variables\", pm.variables.get(\"customer\"));\n",
    "console.log(\"data\", typeof pm.iterationData.get(\"customer\"), pm.iterationData.has(\"customer\"));\n",
    "const copy = pm.iterationData.toObject(); copy.customer = \"changed\";\n",
    "console.log(\"copy\", pm.iterationData.get(\"customer\"), pm.iterationData.toObject().customer);",
);

/// Post-response: the body echoes the data row's `customer`, and the script sees the same
/// iteration as the pre-request did.
pub const CREATE_ORDER_POST: &str = concat!(
    "const res = pm.response.json();\n",
    "pm.test(\"echo customer\", () => { pm.expect(pm.iterationData.has(\"customer\")).to.equal(true); pm.expect(res.json.customer).to.equal(pm.iterationData.get(\"customer\")); });\n",
    "pm.test(\"same iteration\", () => { pm.expect(String(pm.info.iteration)).to.equal(res.headers[\"x-it\"]); pm.expect(String(pm.info.iterationCount)).to.equal(res.headers[\"x-count\"]); });\n",
    "console.log(\"post variables\", pm.variables.get(\"customer\"));",
);

/// `POST {{baseUrl}}/echo`, body `{"customer": "{{customer}}"}`, header `x-it: {{it}}`.
pub fn create_order() -> Request {
    scripted(
        json_body(
            with_headers(
                request("Create order", "POST", &at("/echo")),
                &[("x-it", "{{it}}")],
            ),
            r#"{"customer":"{{customer}}"}"#,
        ),
        both(CREATE_ORDER_PRE, CREATE_ORDER_POST),
    )
}

/// Trusted `team-api` whose `Development` environment has `customer = anon`, plus
/// collection `Lab` holding `Create order`; returns its id.
pub async fn order_lab() -> (Team, sendrook_model::Id) {
    let order = create_order();
    let id = order.id;
    let t = team_with(TeamOptions::default(), |ws, ids| {
        let dev = ws
            .environments
            .iter_mut()
            .find(|e| e.id == ids.dev)
            .unwrap();
        dev.variables.push(var("customer", "anon"));
        add_lab(ws, vec![order]);
    })
    .await;
    t.trust().await;
    (t, id)
}

pub fn vars(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// A send of a run: data row `data`, iteration `index` of `count`.
pub fn row_ctx(data: &[(&str, &str)], index: u32, count: u32) -> SendContext {
    SendContext {
        data: vars(data),
        iteration: Some(IterationInfo { index, count }),
        ..SendContext::default()
    }
}

/// Header `name` of the last request the server got on `/echo` (`""` when absent).
pub fn echo_header(t: &Team, name: &str) -> String {
    hits_on(&t.server, "/echo")
        .pop()
        .expect("no /echo request")
        .header(name)
        .unwrap_or_default()
}

/// `customer` of the JSON body the server got on `/echo`.
pub fn echoed_customer(t: &Team) -> String {
    echoed(&t.server)["customer"]
        .as_str()
        .expect("no customer in body")
        .to_owned()
}
