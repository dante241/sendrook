//! Each row against a real response: names, comparisons, reasons.

use sendrook_model::AssertOp::{Contains, Eq, Gt, Lt, Matches, Ne};
use sendrook_model::TestSource;

use crate::assertions::support::*;
#[tokio::test]
async fn ac02_c_duplicated_header_matches_the_first_value() {
    let rows = vec![header("x-trace", Eq, "abc"), header("X-Trace", Eq, "xyz")];
    let tests = results("/dup", rows).await;
    assert_eq!(tests.len(), 2, "{tests:?}");
    assert!(tests[0].passed, "{:?}", tests[0]);
    assert!(!tests[1].passed, "{:?}", tests[1]);
    assert_eq!(code(&tests[1]), "assert.mismatch");
    assert_eq!(reason_arg(&tests[1], "actual"), Some("abc"));
}

#[tokio::test]
async fn ac02_a_status_mismatch_fails_with_reason() {
    let t = only(results("/status/404", vec![status(Eq, "200")]).await);
    assert_eq!(t.name, "Status == 200");
    assert!(!t.passed);
    assert_eq!(t.source, TestSource::Assertion);
    assert_eq!(t.error.as_deref(), Some("expected 200, got 404"));
    assert_eq!(code(&t), "assert.mismatch");
    assert_eq!(
        reason_args(&t),
        map(&[("actual", "404"), ("op", "=="), ("expected", "200")])
    );
}

#[tokio::test]
async fn ac02_b_status_ops_pass_on_200() {
    let rows = vec![
        status(Ne, "500"),
        status(Lt, "300"),
        status(Contains, "20"),
        status(Matches, "^2..$"),
    ];
    let tests = results("/status/200", rows).await;
    assert_eq!(
        verdicts(&tests),
        pass(&[
            "Status != 500",
            "Status < 300",
            "Status contains 20",
            "Status matches ^2..$"
        ])
    );
}

#[tokio::test]
async fn ac02_c_header_case_insensitive_and_numeric() {
    let rows = vec![
        header("content-type", Contains, "json"),
        header("X-Count", Gt, "3"),
    ];
    let tests = results("/json", rows).await;
    assert_eq!(
        verdicts(&tests),
        pass(&["Header content-type contains json", "Header X-Count > 3"])
    );
}

#[tokio::test]
async fn ac02_d_missing_header_fails_for_every_op() {
    let rows = [Eq, Ne, Gt, Lt, Contains, Matches]
        .into_iter()
        .map(|op| header("X-None", op, "1"))
        .collect();
    let tests = results("/json", rows).await;
    assert_eq!(tests.len(), 6, "{tests:?}");
    for t in &tests {
        assert!(!t.passed, "{t:?}");
        assert_eq!(code(t), "assert.header_missing", "{t:?}");
        assert_eq!(reason_arg(t, "name"), Some("X-None"), "{t:?}");
    }
}

#[tokio::test]
async fn ac02_e_non_numeric_header_with_gt_fails() {
    let t = only(results("/json", vec![header("X-Trace", Gt, "3")]).await);
    assert!(!t.passed);
    assert_eq!(code(&t), "assert.not_a_number");
    assert_eq!(reason_arg(&t, "value"), Some("abc"));
}

#[tokio::test]
async fn ac02_f_response_time_in_ms() {
    let fast = only(results("/json", vec![time(Lt, "1000")]).await);
    assert!(fast.passed, "{fast:?}");
    let slow = only(results("/slow", vec![time(Lt, "1000")]).await);
    assert!(!slow.passed);
    assert_eq!(code(&slow), "assert.mismatch");
    let ms: f64 = reason_arg(&slow, "actual").unwrap().parse().unwrap();
    assert!(ms >= 1000.0, "{ms}");
}

#[tokio::test]
async fn ac03_a_to_d_json_path_comparisons_pass() {
    let rows = vec![
        json("$.json.roles", Contains, "\"admin\""),
        json("$.json.id", Eq, "7"),
        json("$.price", Eq, "12.50"),
        json("$.items[*].id", Contains, "3"),
        json("$.json.name", Eq, "Ann"),
        json("$.json.name", Matches, "^A"),
        json("$.json", Contains, "\"roles\""),
        json("$.json.name", Contains, "\"nn\""),
    ];
    let tests = results("/json", rows).await;
    assert_eq!(
        verdicts(&tests),
        pass(&[
            "$.json.roles contains \"admin\"",
            "$.json.id == 7",
            "$.price == 12.50",
            "$.items[*].id contains 3",
            "$.json.name == Ann",
            "$.json.name matches ^A",
            "$.json contains \"roles\"",
            "$.json.name contains \"nn\"",
        ])
    );
}

#[tokio::test]
async fn ac03_e_no_node_fails_no_match() {
    let t = only(results("/json", vec![json("$.nope", Eq, "1")]).await);
    assert!(!t.passed);
    assert_eq!(code(&t), "assert.no_match");
    assert_eq!(reason_arg(&t, "path"), Some("$.nope"));
}

#[tokio::test]
async fn ac03_f_bad_regex_fails_the_row_not_the_send() {
    // `results` expects a completed exchange.
    let t = only(results("/json", vec![json("$.json.name", Matches, "(")]).await);
    assert!(!t.passed);
    assert_eq!(code(&t), "assert.invalid_regex");
    assert_eq!(reason_arg(&t, "pattern"), Some("("));
}

#[tokio::test]
async fn ac03_g_big_or_non_json_body() {
    let big = only(results("/big", vec![json("$.a", Eq, "1")]).await);
    assert!(!big.passed);
    assert_eq!(code(&big), "assert.body_too_large");
    let text = only(results("/text", vec![json("$.x", Eq, "1")]).await);
    assert!(!text.passed);
    assert_eq!(code(&text), "assert.not_json");
}

#[tokio::test]
async fn ac03_h_gt_lt_on_non_numbers_fail() {
    let rows = vec![json("$.json.name", Gt, "3"), json("$.json.id", Lt, "\"x\"")];
    let tests = results("/json", rows).await;
    assert_eq!(tests.len(), 2, "{tests:?}");
    for t in &tests {
        assert!(!t.passed, "{t:?}");
        assert_eq!(code(t), "assert.not_a_number", "{t:?}");
    }
}

#[tokio::test]
async fn ac08_c_passed_row_and_script_failure_have_no_reason() {
    let fail = r#"pm.test("bad", () => pm.expect(1).to.equal(2));"#;
    let tests = send_check("/status/200", vec![status(Eq, "200")], post(fail)).await;
    let script = tests.iter().find(|t| t.name == "bad").expect("script test");
    assert!(!script.passed);
    assert_eq!(script.reason, None);
    let row = tests.iter().find(|t| t.name == "Status == 200").unwrap();
    assert!(row.passed);
    assert_eq!((&row.error, &row.reason), (&None, &None));
}

#[tokio::test]
async fn ac08_d_names_are_built_from_the_row_as_written() {
    let rows = vec![
        time(Lt, "1000"),
        json("$.json.roles", Contains, "\"admin\""),
        header("X-Trace", Eq, "abc"),
    ];
    let tests = results("/json", rows).await;
    let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Response time < 1000 ms",
            "$.json.roles contains \"admin\"",
            "Header X-Trace == abc"
        ]
    );
}
