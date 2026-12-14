//! AC-04.a–h: `sendrook_engine::operation_type`, and `open_session` of a GraphQL query.

use sendrook_engine::{OperationType, operation_type};

use super::support::*;

fn op(query: &str, name: Option<&str>) -> OperationType {
    match operation_type(query, name) {
        Ok(t) => t,
        Err(e) => panic!("{query:?} {name:?}: {} {:?}", e.code(), e.args()),
    }
}

fn not_found(query: &str, name: Option<&str>) -> String {
    let (code, args) = err_of(operation_type(query, name));
    assert_eq!(code, "graphql.operation_not_found", "{query:?} {name:?}");
    args.get("name").cloned().expect("name arg")
}

const THREE: &str = "query Q { a }\nsubscription S { b }\nmutation M { c }";

#[test]
fn ac04_a_single_subscription() {
    assert_eq!(
        op("subscription OnPrice { price { value } }", None),
        OperationType::Subscription
    );
}

#[test]
fn ac04_b_selected_by_name() {
    assert_eq!(op(THREE, Some("S")), OperationType::Subscription);
    assert_eq!(op(THREE, Some("Q")), OperationType::Query);
    assert_eq!(op(THREE, Some("M")), OperationType::Mutation);
}

#[test]
fn ac04_c_shorthand_and_comments() {
    assert_eq!(op("{ a }", None), OperationType::Query);
    assert_eq!(
        op("# subscription X { a }\nquery Q { a }", None),
        OperationType::Query
    );
}

#[test]
fn ac04_d_strings_and_block_strings_skipped() {
    assert_eq!(
        op(r#"query Q { a(s: "subscription S { b }") }"#, None),
        OperationType::Query
    );
    assert_eq!(
        op(r#"query Q { a(s: """subscription S { b }""") }"#, None),
        OperationType::Query
    );
}

#[test]
fn ac04_e_fragment_is_not_an_operation() {
    assert_eq!(
        op(
            "fragment F on Price { value }\nsubscription S { price { ...F } }",
            None
        ),
        OperationType::Subscription
    );
}

#[test]
fn ac04_f_unknown_name_or_ambiguous_document() {
    assert_eq!(not_found(THREE, Some("Nope")), "Nope");
    assert_eq!(not_found("query Q { a }\nsubscription S { b }", None), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_open_session_of_a_query_is_kind_unsupported() {
    let fx = dialects().await;
    fx.set_query(fx.ids.prices, "query Q { a }", Some("Q"), "")
        .await;
    let r = open_live(
        &fx.engine,
        "t",
        fx.ids.prices,
        sendrook_model::SendContext::default(),
    )
    .await;
    let (code, args) = err_of(r);
    assert_eq!(code, "send.kind_unsupported");
    assert_eq!(arg(&args, "kind"), Some("graphql"));
    assert!(fx.gql.handshakes().is_empty());
}

#[test]
fn ac04_h_empty_or_fragment_only_document() {
    assert_eq!(not_found("", None), "");
    assert_eq!(not_found("fragment F on P { a }", None), "");
}
