//! The public `$ref` resolver, operation listing and `generate` of
//! `sendrook_import::openapi`, black-box on `PETS_V1` (copied verbatim below: this crate
//! cannot reach `sendrook_spec::fixture`).
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m9a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-09.f | `resolver::ac09_f_*` (AC-09.a–e: `sendrook-engine` `m9a::refs`) |
//! | AC-10.a–h | `resolver::ac10_*` |

#[path = "../../common/mod.rs"]
mod common;
mod resolver;

/// `specs/pets.yaml` of the shared fixtures, lint clean.
const PETS_V1: &str = r#"openapi: 3.0.3
info:
  title: Pets API
  version: 1.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v1
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List pets
      parameters:
        - name: limit
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
    post:
      tags: [pets]
      operationId: createPet
      summary: Create pet
      requestBody:
        content:
          application/json:
            example: {name: Rex}
      responses:
        '201':
          description: Created
  /pets/{id}:
    get:
      tags: [pets]
      operationId: getPet
      summary: Get pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
"#;
