//! AC-11.a–g: 1-based positions of `sendrook_spec::map::LineMap` (map keys, sequence
//! elements, aliases, merge keys, flow style, JSON, missing pointers) and syntax errors.

use sendrook_model::SpecSeverity;
use sendrook_spec::map::{LineMap, Position};

fn at(text: &str, pointer: &str) -> (u32, u32) {
    let p: Position = LineMap::new(text).position(pointer);
    (p.line, p.column)
}

#[test]
fn ac11_a_member_is_its_key_element_is_its_node_start() {
    let text = "a:\n  b: 1\n  c:\n    - x: 1\n    - y\n";
    let p = LineMap::new(text).position("/a/b");
    assert_eq!((p.line, p.column, p.end_line, p.end_column), (2, 3, 2, 4));
    assert_eq!(at(text, "/a/c"), (3, 3));
    assert_eq!(at(text, "/a/c/0"), (4, 7));
    assert_eq!(at(text, "/a/c/1"), (5, 7));
}

#[test]
fn ac11_b_alias_maps_to_the_anchor() {
    let text = "base: &a\n  k: 1\nuse: *a\n";
    assert_eq!(at(text, "/use/k").0, 2);
    assert_eq!(at(text, "/use"), (3, 1));
}

#[test]
fn ac11_c_merged_member_maps_to_the_merge_key() {
    let text = "base: &a\n  k: 1\nchild:\n  <<: *a\n  own: 2\n";
    assert_eq!(at(text, "/child/k").0, 4);
    assert_eq!(at(text, "/child/own"), (5, 3));
}

#[test]
fn ac11_d_flow_style_and_json_columns() {
    let flow = "info: {title: T, version: '1'}\n";
    assert_eq!(at(flow, "/info/version"), (1, 18));
    let json =
        "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"T\", \"version\": \"1\"}\n}\n";
    assert_eq!(at(json, "/info/version"), (3, 26));
    assert_eq!(at(json, "/openapi"), (2, 3));
}

#[test]
fn ac11_e_missing_pointer_falls_back_to_the_nearest_ancestor() {
    let text = "a:\n  b: 1\n";
    assert_eq!(at(text, "/a/zzz/q"), at(text, "/a"));
    assert_eq!(at(text, "/a"), (1, 1));
}

#[test]
fn ac11_f_syntax_error_is_one_problem_at_the_parser_position() {
    let lint = sendrook_spec::lint("openapi: 3.0.3\npaths: [\n");
    assert_eq!(lint.problems.len(), 1, "{lint:?}");
    let p = &lint.problems[0];
    assert_eq!(
        (p.code.as_str(), p.severity, p.line),
        ("spec.syntax", SpecSeverity::Error, 2)
    );
    assert_eq!(p.args.get("line").map(String::as_str), Some("2"));
    assert!(p.args.contains_key("column"), "{p:?}");
}

#[test]
fn ac11_g_tab_indent_is_syntax_comments_only_is_not_openapi() {
    let lint = sendrook_spec::lint("openapi: 3.0.3\ninfo:\n\ttitle: x\n");
    let codes: Vec<&str> = lint.problems.iter().map(|p| p.code.as_str()).collect();
    assert_eq!(codes, ["spec.syntax"]);
    let lint = sendrook_spec::lint("# only\n# comments\n");
    let codes: Vec<&str> = lint.problems.iter().map(|p| p.code.as_str()).collect();
    assert_eq!(codes, ["spec.not_openapi"]);
}
