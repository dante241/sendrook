//! AC-04: Swagger 2.0 through `parse(ImportFormat::Swagger2, bytes)`, compared with the
//! OpenAPI 3 importer on equivalent documents.

use sendrook_import::{ImportFormat, Imported, openapi, parse};
use sendrook_model::{Auth, AuthPlacement, Body};

use crate::common::renumber;
use crate::helpers::{arg, err_of, with_code};
use crate::m4c::drop::SWAGGER_JSON;
use crate::m4c::support::*;

fn swagger(text: &str) -> Imported {
    parse(ImportFormat::Swagger2, text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

fn openapi3(text: &str) -> Imported {
    openapi::parse(text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

/// Swagger 2.0 pet API: `GET /pet/{petId}`, `POST /pet` with a `$ref` body, API key auth.
const PETS_V2: &str = r##"{
  "swagger": "2.0",
  "info": {"title": "Pets", "version": "1"},
  "host": "api.pets.test",
  "basePath": "/v1",
  "schemes": ["https"],
  "consumes": ["application/json"],
  "paths": {
    "/pet/{petId}": {"get": {"summary": "Get pet", "parameters": [
      {"name": "petId", "in": "path", "required": true, "type": "integer"}
    ], "responses": {"200": {"description": "OK"}}}},
    "/pet": {"post": {"summary": "Add pet", "parameters": [
      {"name": "body", "in": "body", "required": true, "schema": {"$ref": "#/definitions/Pet"}}
    ], "responses": {"200": {"description": "OK"}}}}
  },
  "definitions": {"Pet": {"type": "object", "properties": {"name": {"type": "string"}}, "example": {"name": "Rex"}}},
  "securityDefinitions": {"api_key": {"type": "apiKey", "in": "header", "name": "X-Api-Key"}},
  "security": [{"api_key": []}]
}"##;

/// The OpenAPI 3.0 document equivalent to [`PETS_V2`].
const PETS_V3: &str = r##"{
  "openapi": "3.0.3",
  "info": {"title": "Pets", "version": "1"},
  "servers": [{"url": "https://api.pets.test/v1"}],
  "paths": {
    "/pet/{petId}": {"get": {"summary": "Get pet", "parameters": [
      {"name": "petId", "in": "path", "required": true, "schema": {"type": "integer"}}
    ], "responses": {"200": {"description": "OK"}}}},
    "/pet": {"post": {"summary": "Add pet", "requestBody": {"required": true, "content": {
      "application/json": {"schema": {"$ref": "#/components/schemas/Pet"}}
    }}, "responses": {"200": {"description": "OK"}}}}
  },
  "components": {
    "schemas": {"Pet": {"type": "object", "properties": {"name": {"type": "string"}}, "example": {"name": "Rex"}}},
    "securitySchemes": {"api_key": {"type": "apiKey", "in": "header", "name": "X-Api-Key"}}
  },
  "security": [{"api_key": []}]
}"##;

/// [`PETS_V2`] as YAML.
const PETS_V2_YAML: &str = r##"swagger: "2.0"
info:
  title: Pets
  version: "1"
host: api.pets.test
basePath: /v1
schemes: [https]
consumes: [application/json]
paths:
  /pet/{petId}:
    get:
      summary: Get pet
      parameters:
        - {name: petId, in: path, required: true, type: integer}
      responses:
        "200": {description: OK}
  /pet:
    post:
      summary: Add pet
      parameters:
        - name: body
          in: body
          required: true
          schema: {$ref: "#/definitions/Pet"}
      responses:
        "200": {description: OK}
definitions:
  Pet:
    type: object
    properties:
      name: {type: string}
    example: {name: Rex}
securityDefinitions:
  api_key: {type: apiKey, in: header, name: X-Api-Key}
security:
  - api_key: []
"##;

/// The auth a request sends: its own, or the collection's when it inherits.
fn effective_auth<'a>(imported: &'a Imported, r: &'a sendrook_model::Request) -> &'a Auth {
    match &r.auth {
        Auth::Inherit => &imported.collections[0].auth,
        own => own,
    }
}

/// `(a, b)` string pairs.
type Pairs = Vec<(String, String)>;

/// `(method, url)` of every request in tree order, plus the collection variables.
fn routes(imported: &Imported) -> (Pairs, Pairs) {
    let reqs = requests(imported)
        .iter()
        .map(|r| (r.method.clone(), r.url.clone()))
        .collect();
    let vars = imported.collections[0]
        .variables
        .iter()
        .map(|v| (v.key.clone(), v.value.clone()))
        .collect();
    (reqs, vars)
}

#[test]
fn ac04_a_petstore_three_requests_server_as_openapi_importer() {
    let imported = swagger(SWAGGER_JSON);
    assert_eq!(imported.collections.len(), 1);
    assert_eq!(imported.collections[0].name, "Petstore");
    assert_eq!(requests(&imported).len(), 3);
    by_route(&imported, "GET", "/pet/:petId");
    by_route(&imported, "POST", "/pet");
    by_route(&imported, "POST", "/pet/:petId/uploadImage");
    assert_eq!(routes(&swagger(PETS_V2)), routes(&openapi3(PETS_V3)));
    let (reqs, vars) = routes(&imported);
    let shown = format!("{reqs:?} {vars:?}");
    assert!(shown.contains("https://api.pets.test/v1"), "{shown}");
}

#[test]
fn ac04_b_body_from_ref_definition_example() {
    let imported = swagger(SWAGGER_JSON);
    let (_, text) = raw(&by_route(&imported, "POST", "/pet").body);
    let value: serde_json::Value =
        serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(value["name"], "Rex", "{text}");
}

#[test]
fn ac04_c_form_data_file_is_a_multipart_file_part_with_warning() {
    let imported = swagger(SWAGGER_JSON);
    let got = parts(&by_route(&imported, "POST", "/pet/:petId/uploadImage").body);
    let names: Vec<&str> = got.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(names, ["file", "note"], "{got:?}");
    assert!(got[0].1.is_some(), "file part: {got:?}");
    assert!(got[1].2.is_some(), "text part: {got:?}");
    let warned = with_code(&imported.warnings, "import.swagger_form_file");
    assert_eq!(warned.len(), 1, "{:?}", imported.warnings);
    assert!(!arg(warned[0], "location").is_empty());
}

#[test]
fn ac04_d_api_key_security_definition_is_header_api_key() {
    let imported = swagger(SWAGGER_JSON);
    let r = by_route(&imported, "GET", "/pet/:petId");
    let auth = effective_auth(&imported, r);
    assert!(
        matches!(auth, Auth::ApiKey(k) if k.key == "X-Api-Key" && k.add_to == AuthPlacement::Header),
        "{auth:?}"
    );
}

#[test]
fn ac04_e_form_data_without_file_is_form_urlencoded() {
    let doc = r#"{"swagger":"2.0","info":{"title":"F","version":"1"},"host":"f.test",
      "consumes":["application/x-www-form-urlencoded"],
      "paths":{"/login":{"post":{"parameters":[
        {"name":"user","in":"formData","type":"string","default":"ann"}
      ],"responses":{"200":{"description":"OK"}}}}}}"#;
    let imported = swagger(doc);
    match &by_route(&imported, "POST", "/login").body {
        Body::FormUrlencoded { fields, .. } => {
            assert_eq!(fields.len(), 1, "{fields:?}");
            assert_eq!(fields[0].key, "user");
        }
        other => panic!("not form-urlencoded: {other:?}"),
    }
}

#[test]
fn ac04_f_same_result_as_the_equivalent_openapi_3_document() {
    let v2 = renumber(swagger(PETS_V2));
    let v3 = renumber(openapi3(PETS_V3));
    assert_eq!(v2.collections, v3.collections);
    assert_eq!(v2.environments, v3.environments);
    assert_eq!(v2.examples, v3.examples);
    let codes = |i: &Imported| {
        let mut c: Vec<String> = i.warnings.iter().map(|w| w.code.clone()).collect();
        c.sort();
        c
    };
    assert_eq!(codes(&v2), codes(&v3));
}

#[test]
fn ac04_g_swagger_1_2_is_unsupported_version() {
    let (code, args) = err_of(parse(
        ImportFormat::Swagger2,
        br#"{"swagger":"1.2","info":{"title":"Old"}}"#,
    ));
    assert_eq!(code, "import.unsupported_version");
    assert_eq!(args.get("format").map(String::as_str), Some("swagger"));
    assert_eq!(args.get("version").map(String::as_str), Some("1.2"));
}

#[test]
fn ac04_h_no_host_is_not_an_error_server_as_openapi_without_servers() {
    let v2 = PETS_V2.replace(r#""host": "api.pets.test","#, "");
    let v3 = PETS_V3.replace(r#""servers": [{"url": "https://api.pets.test/v1"}],"#, "");
    let without = swagger(&v2);
    assert_eq!(requests(&without).len(), 2);
    let (v2_routes, _) = routes(&without);
    let (v3_routes, _) = routes(&openapi3(&v3));
    let paths = |r: &[(String, String)]| -> Vec<bool> {
        r.iter()
            .map(|(_, url)| url.contains("api.pets.test"))
            .collect()
    };
    assert_eq!(paths(&v2_routes), paths(&v3_routes));
    assert_eq!(v2_routes.len(), v3_routes.len());
}

#[test]
fn ac04_i_yaml_swagger_same_as_json() {
    let json = renumber(swagger(PETS_V2));
    let yaml = renumber(swagger(PETS_V2_YAML));
    assert_eq!(json.collections, yaml.collections);
    assert_eq!(json.examples, yaml.examples);
}
