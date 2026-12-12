//! The data row and iteration of a send reach templates and scripts (AC-06.a–f).

use sendrook_engine::CancellationToken;
use sendrook_model::{IterationInfo, SendContext, Variables};

use super::support::*;

/// Appended to `Create order`'s post-response script: what the script sees of the row.
const PROBE: &str = concat!(
    "\nconsole.log(\"var\", pm.variables.get(\"customer\"));",
    "\nconst copy = pm.iterationData.toObject(); copy.customer = \"changed\";",
    "\nconsole.log(\"data\", String(pm.iterationData.get(\"customer\")));",
    "\nconsole.log(\"undef\", String(pm.iterationData.get(\"customer\") === undefined));",
);

async fn probed() -> Shop {
    shop_with(|ws, ids| {
        edit_req(ws, ids.create_order, |r| {
            r.scripts.post_response.push_str(PROBE)
        })
    })
    .await
}

fn ctx(data: Variables, iteration: Option<IterationInfo>) -> SendContext {
    SendContext {
        data,
        iteration,
        ..SendContext::default()
    }
}

async fn order(s: &Shop, ctx: SendContext) -> (Done, Hit) {
    let r = s
        .engine
        .execute(s.ids.create_order, ctx, CancellationToken::new())
        .await
        .unwrap();
    (
        done(r),
        hits_on(&s.server, "/echo").pop().expect("no /echo"),
    )
}

fn body(hit: &Hit) -> serde_json::Value {
    serde_json::from_slice(&hit.body).unwrap()
}

fn header(hit: &Hit, name: &str) -> String {
    hit.header(name).unwrap_or_default()
}

const IT_2_OF_5: Option<IterationInfo> = Some(IterationInfo { index: 2, count: 5 });

#[tokio::test]
async fn ac06_a_data_beats_overrides() {
    let s = shop().await;
    let mut c = ctx(row(&[("customer", "acme"), ("tier", "gold")]), IT_2_OF_5);
    c.overrides = row(&[("customer", "over")]);
    let (_, hit) = order(&s, c).await;
    assert_eq!(body(&hit)["json"]["customer"], "acme");
}

#[tokio::test]
async fn ac06_b_data_beats_environment_in_templates_and_scripts() {
    let s = probed().await;
    let (d, hit) = order(&s, ctx(row(&[("customer", "acme")]), IT_2_OF_5)).await;
    assert_eq!(body(&hit)["json"]["customer"], "acme");
    assert!(
        log_texts(&d.script_logs).contains(&"var acme".to_string()),
        "{:?}",
        d.script_logs
    );
}

#[tokio::test]
async fn ac06_c_iteration_info_reaches_scripts() {
    let s = shop().await;
    let (_, hit) = order(&s, ctx(row(&[("customer", "acme")]), IT_2_OF_5)).await;
    assert_eq!(header(&hit, "x-it"), "2");
    assert_eq!(header(&hit, "x-count"), "5");
}

#[tokio::test]
async fn ac06_d_iteration_data_reads_the_row() {
    let s = probed().await;
    let data = row(&[("customer", "acme"), ("tier", "gold")]);
    let (d, hit) = order(&s, ctx(data, IT_2_OF_5)).await;
    assert_eq!(header(&hit, "x-keys"), "customer+tier");
    assert_eq!(verdicts(&d.tests), pass(&["echo customer"]));
    assert!(
        log_texts(&d.script_logs).contains(&"data acme".to_string()),
        "{:?}",
        d.script_logs
    );
}

#[tokio::test]
async fn ac06_e_local_beats_data() {
    let s = shop().await;
    let (_, hit) = order(&s, ctx(row(&[("it", "x")]), IT_2_OF_5)).await;
    assert_eq!(header(&hit, "x-it"), "2");
}

#[tokio::test]
async fn ac06_f_single_send_has_iteration_zero_of_one() {
    let s = probed().await;
    let (d, hit) = order(&s, SendContext::default()).await;
    assert_eq!(header(&hit, "x-it"), "0");
    assert_eq!(header(&hit, "x-count"), "1");
    assert_eq!(header(&hit, "x-keys"), "");
    assert_eq!(body(&hit)["json"]["customer"], "anon");
    assert!(
        log_texts(&d.script_logs).contains(&"undef true".to_string()),
        "{:?}",
        d.script_logs
    );
}
