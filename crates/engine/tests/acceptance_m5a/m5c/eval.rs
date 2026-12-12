//! Status / Header / ResponseTime rows (AC-02.a–f), JSONPath rows (AC-03.a–h), passing
//! results and script results (AC-08.c) and assertion names (AC-08.d).

use sendrook_model::AssertOp::*;
use sendrook_model::{SendContext, TestSource};

use super::support::*;

#[tokio::test]
async fn ac02_a_status_mismatch_has_error_and_reason() {
    let fx = fixture().await;
    let t = fx.check_at("/status/404", status(Eq, "200")).await;
    fails_with(&t, "assert.mismatch");
    assert_eq!(t.error.as_deref(), Some("expected 200, got 404"));
    assert_eq!(t.source, TestSource::Assertion);
    assert_eq!(reason_arg(&t, "actual"), "404");
    assert_eq!(reason_arg(&t, "op"), "==");
    assert_eq!(reason_arg(&t, "expected"), "200");
}

#[tokio::test]
async fn ac02_b_status_compares_as_an_integer_and_as_text() {
    let fx = fixture().await;
    let rows = vec![
        status(Ne, "500"),
        status(Lt, "300"),
        status(Contains, "20"),
        status(Matches, "^2..$"),
    ];
    let all = fx.checks_at("/status/200", rows).await;
    assert_eq!(all.len(), 4);
    all.iter().for_each(passes);
}

#[tokio::test]
async fn ac02_c_header_name_ignores_case() {
    let fx = fixture().await;
    let rows = vec![
        header("CONTENT-type", Contains, "json"),
        header("x-count", Gt, "3"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 2);
    all.iter().for_each(passes);
}

#[tokio::test]
async fn ac02_d_missing_header_fails_with_every_operator() {
    let fx = fixture().await;
    let rows = [Eq, Ne, Gt, Lt, Contains, Matches]
        .into_iter()
        .map(|op| header("X-None", op, "1"))
        .collect();
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 6);
    for t in &all {
        fails_with(t, "assert.header_missing");
        assert_eq!(reason_arg(t, "name"), "X-None");
    }
}

#[tokio::test]
async fn ac02_e_comparing_a_text_header_as_a_number_fails() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![header("X-Trace", Gt, "3")])
        .await;
    fails_with(&all[0], "assert.not_a_number");
    assert_eq!(reason_arg(&all[0], "value"), "abc");
}

#[tokio::test]
async fn ac02_f_response_time_in_milliseconds() {
    let fx = fixture().await;
    let quick = fx.checks(fx.ids.get_json, vec![time(Lt, "1000")]).await;
    passes(&quick[0]);
    let slow = fx.checks(fx.ids.slow, vec![time(Lt, "1000")]).await;
    fails_with(&slow[0], "assert.mismatch");
    let ms: f64 = reason_arg(&slow[0], "actual").parse().expect("ms number");
    assert!(ms >= 1000.0, "{ms}");
}

#[tokio::test]
async fn ac03_a_json_literals_and_numbers() {
    let fx = fixture().await;
    let rows = vec![
        json("$.json.roles", Contains, "\"admin\""),
        json("$.json.id", Eq, "7"),
        json("$.price", Eq, "12.50"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 3);
    all.iter().for_each(passes);
}

#[tokio::test]
async fn ac03_b_many_nodes_become_an_array() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![json("$.items[*].id", Contains, "3")])
        .await;
    passes(&all[0]);
}

#[tokio::test]
async fn ac03_c_non_json_expected_is_text() {
    let fx = fixture().await;
    let rows = vec![
        json("$.json.name", Eq, "Ann"),
        json("$.json.name", Matches, "^A"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 2);
    all.iter().for_each(passes);
}

#[tokio::test]
async fn ac03_d_object_contains_key_and_text_contains_substring() {
    let fx = fixture().await;
    let rows = vec![
        json("$.json", Contains, "\"roles\""),
        json("$.json.name", Contains, "nn"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 2);
    all.iter().for_each(passes);
}

#[tokio::test]
async fn ac03_e_no_node_fails_no_match() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![json("$.nope", Eq, "1")])
        .await;
    fails_with(&all[0], "assert.no_match");
    assert_eq!(reason_arg(&all[0], "path"), "$.nope");
}

#[tokio::test]
async fn ac03_f_broken_regex_fails_the_row_not_the_send() {
    let fx = fixture().await;
    fx.set(fx.ids.get_json, vec![json("$.json.name", Matches, "(")])
        .await;
    let r = fx
        .engine
        .execute(
            fx.ids.get_json,
            SendContext::default(),
            sendrook_engine::CancellationToken::new(),
        )
        .await
        .expect("the send completes");
    let all = asserted(&done(r).tests);
    fails_with(&all[0], "assert.invalid_regex");
    assert_eq!(reason_arg(&all[0], "pattern"), "(");
}

#[tokio::test]
async fn ac03_g_big_body_and_non_json_body() {
    let fx = fixture().await;
    let big = fx.checks(fx.ids.big, vec![json("$.a", Eq, "1")]).await;
    fails_with(&big[0], "assert.body_too_large");
    let text = fx.checks(fx.ids.text, vec![json("$.x", Eq, "1")]).await;
    fails_with(&text[0], "assert.not_json");
}

#[tokio::test]
async fn ac03_h_greater_or_less_on_a_non_number_fails() {
    let fx = fixture().await;
    let rows = vec![json("$.json.name", Gt, "3"), json("$.json.roles", Lt, "3")];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 2);
    for t in &all {
        fails_with(t, "assert.not_a_number");
    }
}

#[tokio::test]
async fn ac08_c_pass_has_no_reason_and_script_tests_never_do() {
    let fx = fixture().await;
    let all = fx.checks(fx.ids.get_json, vec![status(Eq, "200")]).await;
    passes(&all[0]);
    assert_eq!(all[0].reason, None);
    assert_eq!(all[0].error, None);

    fx.set_url(fx.ids.scripted, "/status/404").await;
    let tests = fx.send(fx.ids.scripted).await.tests;
    let s = tests.iter().find(|t| t.name == "s").expect("script test s");
    assert!(!s.passed);
    assert_eq!(s.source, TestSource::Script);
    assert_eq!(s.reason, None);
}

#[tokio::test]
async fn ac08_d_names_come_from_the_row_as_written() {
    let fx = fixture().await;
    let rows = vec![
        status(Eq, "200"),
        time(Lt, "1000"),
        json("$.json.roles", Contains, "\"admin\""),
        header("X-Trace", Eq, "abc"),
        json("$.price", Ne, "{{expected_status}}"),
        schema("schemas/json.json"),
        openapi("specs/orders.yaml"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(
        names(&all),
        [
            "Status == 200",
            "Response time < 1000 ms",
            "$.json.roles contains \"admin\"",
            "Header X-Trace == abc",
            "$.price != {{expected_status}}",
            "Schema schemas/json.json is valid",
            "OpenAPI specs/orders.yaml is valid",
        ]
    );
}
