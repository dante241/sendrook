//! Spec texts shared by tests of this and other crates (feature `fixture`).

use std::fmt::Write as _;

/// Engine demo spec `specs/users.openapi.yaml`: 1 error (line 25), 2 warnings (lines 12, 28).
pub const USERS_SPEC: &str = r#"openapi: 3.1.0
info:
  title: Users API
  version: 1.4.0
  description: Users of the demo service.
servers:
  - url: https://api.example.test
paths:
  /users:
    get:
      operationId: listUsers
      summary: list users
      responses:
        '200':
          $ref: '#/components/responses/UserList'
  /users/{id}:
    parameters:
      - name: id
        in: path
        required: true
        schema:
          type: string
    delete:
      operationId: deleteUser
      responses: {}
components:
  responses:
    UserList:
      content:
        application/json:
          schema:
            type: array
"#;

/// `specs/pets.yaml`, lint clean.
pub const PETS_V1: &str = r#"openapi: 3.0.3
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

/// `PETS_V1` at version 2.0.0: server `/v2`, `GET /pets` renamed with `offset`, no
/// `POST /pets`, `GET /pets/{id}` with a header, plus `DELETE /pets/{id}`.
pub const PETS_V2: &str = r#"openapi: 3.0.3
info:
  title: Pets API
  version: 2.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v2
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List all pets
      parameters:
        - name: limit
          in: query
          required: true
          schema:
            type: integer
        - name: offset
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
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
        - name: X-Api-Version
          in: header
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
    delete:
      tags: [pets]
      operationId: deletePet
      summary: Delete pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '204':
          description: Deleted
"#;

/// `PETS_V2` with the path parameter `id` renamed `petId`.
pub const PETS_V3: &str = r#"openapi: 3.0.3
info:
  title: Pets API
  version: 2.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v2
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List all pets
      parameters:
        - name: limit
          in: query
          required: true
          schema:
            type: integer
        - name: offset
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
  /pets/{petId}:
    get:
      tags: [pets]
      operationId: getPet
      summary: Get pet
      parameters:
        - name: petId
          in: path
          required: true
          schema:
            type: string
        - name: X-Api-Version
          in: header
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
    delete:
      tags: [pets]
      operationId: deletePet
      summary: Delete pet
      parameters:
        - name: petId
          in: path
          required: true
          schema:
            type: string
      responses:
        '204':
          description: Deleted
"#;

/// A Swagger 2.0 document (`specs/old.json`).
pub const PETS_SWAGGER2: &str =
    r#"{"swagger": "2.0", "info": {"title": "Old", "version": "1"}, "paths": {}}"#;

/// Text of [`MOCK_USERS`], as a macro so the variants below extend it with `concat!`.
macro_rules! mock_users {
    () => {
        r#"openapi: 3.1.0
info:
  title: Users API
  version: 1.4.0
servers:
  - url: https://api.example.test/v1
paths:
  /users:
    get:
      operationId: listUsers
      summary: List users
      parameters:
        - name: page
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              schema:
                type: array
                items:
                  type: object
                  properties:
                    id:
                      type: integer
              example: [{id: 1, name: Ada}]
    post:
      operationId: createUser
      summary: Create user
      responses:
        '201':
          description: Created
          content:
            application/json:
              examples:
                ada:
                  value: {id: 7, name: Ada}
                bob:
                  value: {id: 8, name: Bob}
        '400':
          description: Bad request
          content:
            application/json:
              example: {code: bad}
  /users/me:
    get:
      operationId: getMe
      summary: Current user
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: me
  /users/{id}:
    parameters:
      - name: id
        in: path
        required: true
        schema:
          type: string
    get:
      operationId: getUser
      summary: Get user
      parameters:
        - name: X-Tenant
          in: header
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
          content:
            application/json:
              schema:
                type: object
                properties:
                  id:
                    type: integer
                  name:
                    type: string
    delete:
      operationId: deleteUser
      summary: Delete user
      responses:
        '204':
          description: Deleted
"#
    };
}

/// Mock server spec `specs/users.yaml`: 5 operations, base path `/v1`.
pub const MOCK_USERS: &str = mock_users!();

/// `MOCK_USERS` plus `GET /pets`: 6 operations.
pub const MOCK_USERS_V2: &str = concat!(
    mock_users!(),
    r#"  /pets:
    get:
      operationId: listPets
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
"#
);

/// `MOCK_USERS` plus an unclosed flow sequence (`spec.syntax`).
pub const MOCK_USERS_BROKEN: &str = concat!(mock_users!(), "  /broken: [\n");

/// An OpenAPI 3.0 spec with `paths` paths of two operations each (about 1 MB at 1 600).
pub fn big_spec(paths: usize) -> String {
    let mut s = String::from(
        "openapi: 3.0.3\ninfo:\n  title: Big API\n  version: 1.0.0\n  description: A large generated spec.\n\
         servers:\n  - url: https://big.example.test\ntags:\n  - name: items\n    description: Item operations\n\
         paths:\n",
    );
    for i in 0..paths {
        let _ = write!(
            s,
            "  /items{i}:\n\
             \x20   get:\n\
             \x20     tags:\n\
             \x20       - items\n\
             \x20     summary: List items {i}\n\
             \x20     description: Lists every item of group {i}, newest first, with paging and filters.\n\
             \x20     operationId: listItems{i}\n\
             \x20     parameters:\n\
             \x20       - name: limit\n\
             \x20         in: query\n\
             \x20         description: Most items returned.\n\
             \x20         schema:\n\
             \x20           type: integer\n\
             \x20     responses:\n\
             \x20       '200':\n\
             \x20         description: OK\n\
             \x20         content:\n\
             \x20           application/json:\n\
             \x20             schema:\n\
             \x20               type: array\n\
             \x20               items:\n\
             \x20                 $ref: '#/components/schemas/Item'\n\
             \x20   post:\n\
             \x20     tags:\n\
             \x20       - items\n\
             \x20     summary: Create item {i}\n\
             \x20     description: Creates one item in group {i} and returns it with its new id.\n\
             \x20     operationId: createItem{i}\n\
             \x20     requestBody:\n\
             \x20       content:\n\
             \x20         application/json:\n\
             \x20           schema:\n\
             \x20             $ref: '#/components/schemas/Item'\n\
             \x20     responses:\n\
             \x20       '201':\n\
             \x20         description: Created\n"
        );
    }
    s.push_str(
        "components:\n  schemas:\n    Item:\n      type: object\n      properties:\n\
         \x20       id:\n          type: integer\n        name:\n          type: string\n",
    );
    s
}
