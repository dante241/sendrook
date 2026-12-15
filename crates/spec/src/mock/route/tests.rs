//! Contract: `sendrook_spec::mock::route::{MEDIA_FALLBACKS, server_path(&str) -> &str,
//! segments(&str) -> Vec<String>, is_param(&str) -> bool, matches(&[String], &[String])
//! -> bool, literal_count(&[String]) -> usize, request_template(&str) -> String}`;
//! inputs and outputs as the examples of AC-02 and AC-02.b.

use super::*;

// AC-02: `server_path("https://api.example.test/v1")` → `"/v1"`.
#[test]
fn ac02_a_server_path_keeps_the_path_of_an_absolute_url() {
    assert_eq!(server_path("https://api.example.test/v1"), "/v1");
}

// AC-02: `matches(segments("/users/{id}"), segments("/users/42"))` → true.
#[test]
fn ac02_a_param_segment_matches_any_value() {
    assert_eq!(segments("/users/{id}"), ["users", "{id}"]);
    assert!(is_param("{id}"));
    assert!(!is_param("users"));
    assert!(matches(&segments("/users/{id}"), &segments("/users/42")));
    // AC-02: … with `/users/42/x` → false.
    assert_eq!(segments("/users/42/x"), ["users", "42", "x"]);
    assert!(!matches(&segments("/users/{id}"), &segments("/users/42/x")));
}

// AC-02: `literal_count(segments("/users/me"))` 2 > `/users/{id}` 1.
#[test]
fn ac02_a_literal_count_ranks_literal_templates_first() {
    assert_eq!(literal_count(&segments("/users/me")), 2);
    assert_eq!(literal_count(&segments("/users/{id}")), 1);
}

// Model › Thuần: `pub const MEDIA_FALLBACKS: [&str; 3] = ["application/json",
// "application/*+json", "*/*"]` (literal key).
#[test]
fn ac02_a_media_fallbacks_keep_their_order() {
    assert_eq!(
        MEDIA_FALLBACKS,
        ["application/json", "application/*+json", "*/*"]
    );
}

// AC-02.b: `{{baseUrl}}/users/:id?x=1#f` → `/users/{id}`.
#[test]
fn ac02_b_request_template_drops_base_variable_query_and_fragment() {
    assert_eq!(
        request_template("{{baseUrl}}/users/:id?x=1#f"),
        "/users/{id}"
    );
}

// AC-02.b: `https://h.test/v1/users/{{userId}}` → `/v1/users/{userId}`.
#[test]
fn ac02_b_request_template_drops_authority_and_turns_variable_into_param() {
    assert_eq!(
        request_template("https://h.test/v1/users/{{userId}}"),
        "/v1/users/{userId}"
    );
}

// AC-02.b: `{{host}}/a/{{b}}c` → `/a/{{b}}c` (only a whole `{{x}}` segment is a param).
#[test]
fn ac02_b_request_template_keeps_a_partial_variable_segment() {
    assert_eq!(request_template("{{host}}/a/{{b}}c"), "/a/{{b}}c");
}

// AC-02.b: `""` → `/`.
#[test]
fn ac02_b_request_template_of_empty_url_is_root() {
    assert_eq!(request_template(""), "/");
}
