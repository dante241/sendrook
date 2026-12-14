use crate::SpecError;
use crate::fixture::{PETS_SWAGGER2, PETS_V1, USERS_SPEC};
use crate::schema::Dialect;

use super::*;

fn err(text: &str) -> SpecError {
    parse(text).expect_err(text)
}

#[test]
fn empty_comment_only_and_non_openapi_text_is_not_openapi() {
    for text in ["", "# only a comment\n", "title: x\n", "- a\n- b\n"] {
        assert_eq!(err(text), SpecError::NotOpenapi, "{text:?}");
    }
}

#[test]
fn syntax_error_reports_parser_line() {
    let e = err("openapi: 3.0.3\npaths: [");
    assert!(
        matches!(e, SpecError::Syntax { line: 2, column } if column >= 1),
        "{e:?}"
    );
}

#[test]
fn openapi_3_0_and_3_1_dialects() {
    let (pets, dialect) = parse(PETS_V1).unwrap();
    assert_eq!(dialect, Dialect::V30);
    assert_eq!(pets["info"]["title"], "Pets API");
    let (users, dialect) = parse(USERS_SPEC).unwrap();
    assert_eq!(dialect, Dialect::V31);
    assert_eq!(users["openapi"], "3.1.0");
}

#[test]
fn other_versions_are_unsupported() {
    assert_eq!(
        err("openapi: 3.2.0\ninfo:\n  title: x\n  version: '1'\npaths: {}\n"),
        SpecError::VersionUnsupported {
            version: "3.2.0".into()
        }
    );
    assert_eq!(
        err(PETS_SWAGGER2),
        SpecError::VersionUnsupported {
            version: "2.0".into()
        }
    );
}
