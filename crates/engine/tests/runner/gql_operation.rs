//! The operation type of a GraphQL document.

use sendrook_engine::{EngineError, OperationType, operation_type};

fn not_found(query: &str, name: Option<&str>) -> EngineError {
    let e = operation_type(query, name).expect_err("operation must not be found");
    assert_eq!(e.code(), "graphql.operation_not_found");
    e
}

fn name_arg(e: &EngineError) -> String {
    e.args()
        .get("name")
        .cloned()
        .unwrap_or_else(|| panic!("no name in {} {:?}", e.code(), e.args()))
}

#[test]
fn ac04_a_single_subscription_without_name() {
    let t = operation_type("subscription OnPrice { price { value } }", None).unwrap();
    assert_eq!(t, OperationType::Subscription);
}

#[test]
fn ac04_b_named_operation_is_selected() {
    let doc = "query Q { a }\nsubscription S { b }\nmutation M { c }";
    assert_eq!(
        operation_type(doc, Some("S")).unwrap(),
        OperationType::Subscription
    );
    assert_eq!(
        operation_type(doc, Some("Q")).unwrap(),
        OperationType::Query
    );
    assert_eq!(
        operation_type(doc, Some("M")).unwrap(),
        OperationType::Mutation
    );
}

#[test]
fn ac04_c_shorthand_is_query() {
    assert_eq!(operation_type("{ a }", None).unwrap(), OperationType::Query);
}

#[test]
fn ac04_c_comment_is_skipped() {
    let doc = "# subscription X { a }\nquery Q { a }";
    assert_eq!(operation_type(doc, None).unwrap(), OperationType::Query);
}

#[test]
fn ac04_d_string_argument_is_skipped() {
    let doc = r#"query Q { a(s: "subscription S { b }") }"#;
    assert_eq!(operation_type(doc, None).unwrap(), OperationType::Query);
}

#[test]
fn ac04_d_block_string_argument_is_skipped() {
    let doc = r#"query Q { a(s: """subscription S { b }""") }"#;
    assert_eq!(operation_type(doc, None).unwrap(), OperationType::Query);
}

#[test]
fn ac04_e_fragment_is_not_an_operation() {
    let doc = "fragment F on Price { value }\nsubscription S { price { ...F } }";
    assert_eq!(
        operation_type(doc, None).unwrap(),
        OperationType::Subscription
    );
}

#[test]
fn ac04_f_unknown_name_is_not_found() {
    let e = not_found("query Q { a }\nsubscription S { b }", Some("Nope"));
    assert_eq!(name_arg(&e), "Nope");
}

#[test]
fn ac04_f_two_operations_without_name_is_not_found() {
    let e = not_found("query Q { a }\nsubscription S { b }", None);
    assert_eq!(name_arg(&e), "");
}

#[test]
fn ac04_h_empty_document_is_not_found() {
    let e = not_found("", None);
    assert_eq!(name_arg(&e), "");
}

#[test]
fn ac04_h_fragment_only_is_not_found() {
    let e = not_found("fragment F on P { a }", None);
    assert_eq!(name_arg(&e), "");
}
