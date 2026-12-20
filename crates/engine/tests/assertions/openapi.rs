//! `OpenApi <path>` rows: operation selection (method, path, status, media type) and
//! validation of the body against the chosen response schema.

use sendrook_model::TestResult;

use crate::assertions::spec_support::*;
use crate::assertions::support::*;

/// One send of `GET <path>` with `OpenApi specs/orders.yaml` over `spec` as that file.
async fn orders(spec: &str, path: &str) -> TestResult {
    let files = [("specs/orders.yaml", spec)];
    spec_check(&files, path, openapi_row("specs/orders.yaml")).await
}

fn assert_pass(t: &TestResult) {
    assert_eq!(t.name, "OpenAPI specs/orders.yaml is valid");
    assert!(t.passed, "{t:?}");
}

#[tokio::test]
async fn ac07_a_openapi_30_nullable_body_passes() {
    assert_pass(&orders(ORDERS_30, "/orders/A1").await);
}

#[tokio::test]
async fn ac07_b_404_selects_the_4xx_response() {
    assert_pass(&orders(ORDERS_30, "/orders/missing").await);
}

#[tokio::test]
async fn ac07_c_wrong_body_fails_through_component_ref() {
    let t = orders(ORDERS_30, "/orders/5/bad").await;
    assert!(!t.passed, "{t:?}");
    let lines = error_lines(&t);
    assert!(lines.iter().any(|l| l.starts_with("/total: ")), "{lines:?}");
}

#[tokio::test]
async fn ac07_d_openapi_31_gives_the_same_results() {
    let spec = orders_31();
    assert_pass(&orders(&spec, "/orders/A1").await);
    assert_pass(&orders(&spec, "/orders/missing").await);
    let bad = orders(&spec, "/orders/5/bad").await;
    assert!(!bad.passed, "{bad:?}");
    error_lines(&bad);
}

#[tokio::test]
async fn ac07_e_swagger_20_is_unsupported() {
    let files = [("specs/swagger.json", SWAGGER)];
    let t = spec_check(&files, "/json", openapi_row("specs/swagger.json")).await;
    assert_eq!(t.name, "OpenAPI specs/swagger.json is valid");
    assert!(!t.passed, "{t:?}");
    assert_eq!(code(&t), "assert.spec_unsupported");
}

#[tokio::test]
async fn ac07_f_no_matching_operation_fails_with_no_operation() {
    let t = orders(ORDERS_30, "/json").await;
    assert!(!t.passed, "{t:?}");
    assert_eq!(code(&t), "assert.no_operation");
    assert_eq!(reason_arg(&t, "method"), Some("GET"));
    assert!(
        reason_arg(&t, "path").is_some_and(|p| p.ends_with("/json")),
        "{t:?}"
    );
    assert_eq!(reason_arg(&t, "status"), Some("200"));
}

#[tokio::test]
async fn ac07_g_edited_spec_is_used_on_the_next_send() {
    let files = [("specs/orders.yaml", ORDERS_30)];
    let row = openapi_row("specs/orders.yaml");
    let (t, id, server) = spec_lab(&files, "/orders/A1", row).await;
    assert!(only(t.ok(id).await.tests).passed);
    let edited = ORDERS_30.replace("required: [id, total]", "required: [id, total, extra]");
    put_file(&t, &server.base, "specs/orders.yaml", &edited);
    let second = only(t.ok(id).await.tests);
    assert!(!second.passed, "{second:?}");
    assert_eq!(code(&second), "assert.schema_invalid");
}

#[tokio::test]
async fn ac07_h_concrete_path_wins_over_template_declared_first() {
    assert_pass(&orders(ORDERS_30, "/orders/summary").await);
}

#[tokio::test]
async fn ac07_h_server_url_path_is_stripped_before_matching() {
    let spec = orders_v1();
    let files = [("specs/orders-v1.yaml", spec.as_str())];
    let t = spec_check(&files, "/v1/orders/A1", openapi_row("specs/orders-v1.yaml")).await;
    assert_eq!(t.name, "OpenAPI specs/orders-v1.yaml is valid");
    assert!(t.passed, "{t:?}");
}

#[tokio::test]
async fn ac07_i_media_type_falls_back_json_then_suffix_then_any() {
    for media in ["application/json", "application/*+json", "*/*"] {
        let t = orders(&hal_spec(media), "/orders/A1/hal").await;
        assert!(!t.passed, "{media}: {t:?}");
        assert_eq!(code(&t), "assert.schema_invalid", "{media}: {t:?}");
    }
}
