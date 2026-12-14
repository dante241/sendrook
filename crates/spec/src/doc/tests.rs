//! Contract: `pub fn doc(text: &str) -> Result<SpecDoc, SpecError>`; `doc(PETS_V1)` as
//! AC-13 (`GET /pets` `line 13`, example `"[\n  {\n    \"id\": 1,\n    \"name\": \"Rex\"\n  }\n]"`).
//! Model: `DocOperation { key, method, path, summary, description, operation_id,
//! deprecated, line, params, body, responses }`, example = pretty JSON (2 spaces).

use sendrook_model::{DocBody, DocOperation, DocParam, DocResponse, DocServer, SpecDoc};

use crate::SpecError;
use crate::fixture::{PETS_SWAGGER2, PETS_V1};

use super::*;

fn pets() -> SpecDoc {
    doc(PETS_V1).expect("PETS_V1 docs")
}

fn op<'a>(d: &'a SpecDoc, method: &str, path: &str) -> &'a DocOperation {
    d.tags
        .iter()
        .flat_map(|t| &t.operations)
        .find(|o| o.method.eq_ignore_ascii_case(method) && o.path == path)
        .unwrap_or_else(|| panic!("{method} {path} in {d:?}"))
}

/// AC-13.a: `doc(PETS_V1)` `title`, `version`, `description` (raw markdown), `servers`:
/// `title: "Pets API", version: "1.0.0", description: "Pets of the **demo** store."`,
/// `servers [{url: "https://pets.example.test/v1"}]`.
#[test]
fn ac13_a_info_and_servers() {
    let d = pets();
    assert_eq!(d.title, "Pets API");
    assert_eq!(d.version, "1.0.0");
    assert_eq!(d.description, "Pets of the **demo** store.");
    assert_eq!(
        d.servers,
        vec![DocServer {
            url: "https://pets.example.test/v1".into(),
            description: String::new(),
        }]
    );
}

/// AC-13.b: `tags` = one group `pets` (description `Pet operations`) with 3 operations in
/// spec order (`GET /pets`, `POST /pets`, `GET /pets/{id}`).
#[test]
fn ac13_b_one_pets_tag_with_three_operations_in_spec_order() {
    let d = pets();
    assert_eq!(d.tags.len(), 1, "{:?}", d.tags);
    assert_eq!(d.tags[0].name, "pets");
    assert_eq!(d.tags[0].description, "Pet operations");
    let ops: Vec<(String, &str)> = d.tags[0]
        .operations
        .iter()
        .map(|o| (o.method.to_ascii_uppercase(), o.path.as_str()))
        .collect();
    assert_eq!(
        ops,
        vec![
            ("GET".to_owned(), "/pets"),
            ("POST".to_owned(), "/pets"),
            ("GET".to_owned(), "/pets/{id}"),
        ]
    );
}

/// AC-13.c: `GET /pets` `summary "List pets"`, `operation_id "listPets"`, `line 13`,
/// `params [{name: "limit", location: "query", required: false, schema: "integer"}]`,
/// `responses [{status: "200", description: "OK", media: "application/json",
/// example: "[\n  {\n    \"id\": 1,\n    \"name\": \"Rex\"\n  }\n]"}]`.
#[test]
fn ac13_c_list_pets_summary_line_params_and_pretty_response_example() {
    let d = pets();
    let o = op(&d, "get", "/pets");
    assert_eq!(o.summary, "List pets");
    assert_eq!(o.operation_id, "listPets");
    assert_eq!(o.line, 13);
    assert_eq!(
        o.params,
        vec![DocParam {
            name: "limit".into(),
            location: "query".into(),
            required: false,
            schema: "integer".into(),
            description: String::new(),
        }]
    );
    assert_eq!(
        o.responses,
        vec![DocResponse {
            status: "200".into(),
            description: "OK".into(),
            media: "application/json".into(),
            example: "[\n  {\n    \"id\": 1,\n    \"name\": \"Rex\"\n  }\n]".into(),
        }]
    );
}

/// AC-13.d: `POST /pets` `body {media: "application/json", example: "{\n  \"name\": \"Rex\"\n}"}`;
/// `GET /pets/{id}` parameter `id` `path` required.
#[test]
fn ac13_d_create_pet_body_and_get_pet_required_path_id() {
    let d = pets();
    assert_eq!(
        op(&d, "post", "/pets").body,
        Some(DocBody {
            media: "application/json".into(),
            example: "{\n  \"name\": \"Rex\"\n}".into(),
        })
    );
    let params = &op(&d, "get", "/pets/{id}").params;
    assert_eq!(params.len(), 1, "{params:?}");
    assert_eq!(params[0].name, "id");
    assert_eq!(params[0].location, "path");
    assert!(params[0].required);
}

/// AC-13.e: an operation without a tag → last group `name ""`. PLAN: groups by first tag
/// in the order of the spec's `tags`, then unknown tags in encounter order, untagged last;
/// `schema` = type label (`integer`, `string`, `array<Pet>`, `object`, `$ref` → component name).
#[test]
fn ac13_e_untagged_operation_goes_to_last_group_with_empty_name() {
    let text = r##"openapi: 3.0.3
info:
  title: Groups
  version: '1'
tags:
  - name: b
    description: Bee
  - name: a
paths:
  /x:
    get:
      responses:
        '200':
          description: OK
  /y:
    get:
      tags: [zed]
      responses:
        '200':
          description: OK
    post:
      tags: [a, b]
      responses:
        '200':
          description: OK
  /z:
    get:
      tags: [b]
      parameters:
        - name: ids
          in: query
          schema:
            type: array
            items:
              $ref: '#/components/schemas/Pet'
        - name: pet
          in: header
          schema:
            $ref: '#/components/schemas/Pet'
        - name: o
          in: query
          schema:
            type: object
        - name: s
          in: query
          schema:
            type: string
      responses:
        '200':
          description: OK
components:
  schemas:
    Pet:
      type: object
"##;
    let d = doc(text).expect("docs");
    let names: Vec<&str> = d.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["b", "a", "zed", ""]);
    assert_eq!(d.tags[0].description, "Bee");
    let last = d.tags.last().unwrap();
    assert_eq!(last.operations.len(), 1);
    assert_eq!(last.operations[0].path, "/x");
    // `post` with tags `[a, b]` is grouped under its first tag only.
    assert_eq!(d.tags[1].operations.len(), 1);
    assert_eq!(d.tags[1].operations[0].path, "/y");
    let schemas: Vec<(&str, &str)> = op(&d, "get", "/z")
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.schema.as_str()))
        .collect();
    assert_eq!(
        schemas,
        vec![
            ("ids", "array<Pet>"),
            ("pet", "Pet"),
            ("o", "object"),
            ("s", "string"),
        ]
    );
}

/// AC-13.f: broken syntax → `Err` `spec.syntax {line, column}`; `PETS_SWAGGER2` → `Err`
/// `spec.version_unsupported {version: "2.0"}`; `openapi: 3.2.0` → `Err`
/// `spec.version_unsupported {version: "3.2.0"}`. (`Engine::spec_doc` is the engine's part.)
#[test]
fn ac13_f_syntax_and_unsupported_versions_are_errors() {
    let e = doc("openapi: 3.0.3\npaths: [").expect_err("syntax");
    assert_eq!(e.code(), "spec.syntax");
    assert!(
        matches!(e, SpecError::Syntax { line: 2, column } if column >= 1),
        "{e:?}"
    );
    assert_eq!(
        doc(PETS_SWAGGER2).expect_err("swagger 2"),
        SpecError::VersionUnsupported {
            version: "2.0".into()
        }
    );
    let e = doc(&PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1)).expect_err("3.2");
    assert_eq!(e.code(), "spec.version_unsupported");
    assert_eq!(
        e,
        SpecError::VersionUnsupported {
            version: "3.2.0".into()
        }
    );
}
