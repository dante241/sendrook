//! JSON Schema rows (AC-06.a–e) and OpenAPI rows (AC-07.a–i). Specs and schemas are the
//! files `support::write_specs` put into the workspace.

use std::time::Duration;

use super::support::*;

#[tokio::test]
async fn ac06_a_valid_body_passes_with_the_schema_name() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![schema("schemas/json.json")])
        .await;
    passes(&all[0]);
    assert_eq!(all[0].name, "Schema schemas/json.json is valid");
}

#[tokio::test]
async fn ac06_b_invalid_body_lists_at_most_five_pointer_errors() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.bad_order, vec![schema("schemas/order.json")])
        .await;
    fails_with(&all[0], "assert.schema_invalid");
    let errors = reason_arg(&all[0], "errors");
    let lines: Vec<&str> = errors.lines().collect();
    assert!((1..=5).contains(&lines.len()), "{errors}");
    assert!(lines.iter().all(|l| l.contains(": ")), "{errors}");
}

#[tokio::test]
async fn ac06_c_schema_outside_root_fails_path_outside() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![schema("../outside.json")])
        .await;
    fails_with(&all[0], "workspace.path_outside");
}

#[tokio::test]
async fn ac06_d_missing_or_broken_file_fails_assert_file() {
    let fx = fixture().await;
    let rows = vec![schema("schemas/nope.json"), schema("schemas/broken.json")];
    let all = fx.checks(fx.ids.get_json, rows).await;
    assert_eq!(all.len(), 2);
    for t in &all {
        fails_with(t, "assert.file");
        assert!(
            t.reason.as_ref().unwrap().args.contains_key("path"),
            "{t:?}"
        );
    }
}

#[tokio::test]
async fn ac06_e_remote_ref_is_never_fetched() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![schema("schemas/remote.json")])
        .await;
    assert!(!all[0].passed, "{:?}", all[0]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.server.count_path("/schema.json"), 0);
}

/// `OpenAPI <spec>` on `Status` pointed at `path`.
async fn spec_check(fx: &Fx, path: &str, spec: &str) -> sendrook_model::TestResult {
    fx.check_at(path, openapi(spec)).await
}

#[tokio::test]
async fn ac07_a_order_matches_the_30_spec_with_nullable() {
    let fx = fixture().await;
    let t = spec_check(&fx, "/orders/A1", "specs/orders.yaml").await;
    passes(&t);
    assert_eq!(t.name, "OpenAPI specs/orders.yaml is valid");
}

#[tokio::test]
async fn ac07_b_404_picks_the_4xx_response() {
    let fx = fixture().await;
    passes(&spec_check(&fx, "/orders/missing", "specs/orders.yaml").await);
}

#[tokio::test]
async fn ac07_c_bad_order_fails_through_the_ref() {
    let fx = fixture().await;
    let t = spec_check(&fx, "/orders/5/bad", "specs/orders.yaml").await;
    fails_with(&t, "assert.schema_invalid");
}

#[tokio::test]
async fn ac07_d_31_spec_gives_the_same_results() {
    let fx = fixture().await;
    let spec = "specs/orders31.yaml";
    passes(&spec_check(&fx, "/orders/A1", spec).await);
    passes(&spec_check(&fx, "/orders/missing", spec).await);
    fails_with(
        &spec_check(&fx, "/orders/5/bad", spec).await,
        "assert.schema_invalid",
    );
}

#[tokio::test]
async fn ac07_e_swagger_2_is_unsupported() {
    let fx = fixture().await;
    let t = spec_check(&fx, "/orders/A1", "specs/swagger.json").await;
    fails_with(&t, "assert.spec_unsupported");
}

#[tokio::test]
async fn ac07_f_no_operation_names_method_path_status() {
    let fx = fixture().await;
    let t = spec_check(&fx, "/json", "specs/orders.yaml").await;
    fails_with(&t, "assert.no_operation");
    assert_eq!(reason_arg(&t, "method"), "GET");
    assert_eq!(reason_arg(&t, "path"), "/json");
    assert_eq!(reason_arg(&t, "status"), "200");
}

#[tokio::test]
async fn ac07_g_edited_spec_is_used_on_the_next_send() {
    let fx = fixture().await;
    passes(&spec_check(&fx, "/orders/A1", "specs/orders.yaml").await);
    let root_url = format!("{}/", fx.server.base);
    write_file(
        &fx.root.join("specs/orders.yaml"),
        orders_spec("3.0.3", &root_url, "application/json", "id, total, extra").as_bytes(),
    );
    fails_with(
        &spec_check(&fx, "/orders/A1", "specs/orders.yaml").await,
        "assert.schema_invalid",
    );
}

#[tokio::test]
async fn ac07_h_literal_path_wins_and_server_path_is_stripped() {
    let fx = fixture().await;
    passes(&spec_check(&fx, "/orders/summary", "specs/orders.yaml").await);
    passes(&spec_check(&fx, "/v1/orders/A1", "specs/orders-v1.yaml").await);
}

#[tokio::test]
async fn ac07_i_media_type_falls_back_to_json_plus_json_and_any() {
    let fx = fixture().await;
    for spec in [
        "specs/orders.yaml",
        "specs/hal-plus.yaml",
        "specs/hal-any.yaml",
    ] {
        let t = spec_check(&fx, "/orders/A1/hal", spec).await;
        fails_with(&t, "assert.schema_invalid");
    }
}
