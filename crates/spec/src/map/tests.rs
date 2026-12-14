use crate::fixture::USERS_SPEC;

use super::*;

fn at(line: u32, column: u32, end_column: u32) -> Position {
    Position {
        line,
        column,
        end_line: line,
        end_column,
    }
}

#[test]
fn map_member_is_its_key_one_based() {
    let map = LineMap::new(USERS_SPEC);
    // `  version: 1.4.0` on line 4.
    assert_eq!(map.position("/info/version"), at(4, 3, 10));
    assert_eq!(map.position("/openapi"), at(1, 1, 8));
    // `      responses: {}` on line 25, below the escaped path key `/users/{id}`.
    assert_eq!(
        map.position("/paths/~1users~1{id}/delete/responses"),
        at(25, 7, 16)
    );
    assert_eq!(map.position("/paths/~1users~1{id}"), at(16, 3, 14));
}

#[test]
fn sequence_element_is_the_start_of_its_node() {
    let map = LineMap::new(USERS_SPEC);
    // `      - name: id` on line 18: the element node starts at `name`.
    let p = map.position("/paths/~1users~1{id}/parameters/0");
    assert_eq!((p.line, p.column), (18, 9));
    assert_eq!(
        map.position("/paths/~1users~1{id}/parameters/0/in"),
        at(19, 9, 11)
    );
}

#[test]
fn alias_points_into_the_anchored_node() {
    let text = "base: &a\n  type: string\ncopy: *a\n";
    let map = LineMap::new(text);
    assert_eq!(map.position("/copy/type"), at(2, 3, 7));
    assert_eq!(map.position("/copy"), at(3, 1, 5));
}

#[test]
fn merged_member_is_the_merge_key() {
    let text = "defaults: &d\n  in: query\nparam:\n  name: x\n  <<: *d\n";
    let map = LineMap::new(text);
    assert_eq!(map.position("/param/in"), at(5, 3, 5));
    assert_eq!(map.position("/param/name"), at(4, 3, 7));
}

#[test]
fn flow_yaml_columns_count_chars() {
    let text = "a: {b: \"ééé\", version: 1}\ntags: [one, two]\n";
    let map = LineMap::new(text);
    // `version` starts at char 15 (byte 18).
    assert_eq!(map.position("/a/version"), at(1, 15, 22));
    let p = map.position("/tags/1");
    assert_eq!((p.line, p.column), (2, 13));
}

#[test]
fn json_text_columns() {
    let text = "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"T\", \"version\": 1},\n  \"paths\": {}\n}\n";
    let map = LineMap::new(text);
    // AC-11: "`{"version": 1}` ở dòng 3 → `3:26` cho khoá `version` khi đúng vị trí đó
    // trong test": the key token `"version"` starts at column 26 of line 3.
    assert_eq!(map.position("/info/version"), at(3, 26, 35));
    assert_eq!(map.position("/paths"), at(4, 3, 10));
}

#[test]
fn absent_pointer_is_its_nearest_ancestor() {
    let map = LineMap::new(USERS_SPEC);
    assert_eq!(map.position("/info/nope/deeper"), map.position("/info"));
    assert_eq!(map.position("/info"), at(2, 1, 5));
    assert_eq!(
        map.position("/paths/~1users/get/responses/404"),
        at(13, 7, 16)
    );
}
