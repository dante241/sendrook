//! OpenAPI spec design DTOs: JSON shape and round-trip, one test per clause
//! (AC-01.a–e).

use std::collections::BTreeMap;

use sendrook_model::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// JSON of `v`, after checking it reads back equal.
fn rt<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(v: &T) -> Value {
    let j = serde_json::to_value(v).unwrap();
    assert_eq!(&serde_json::from_value::<T>(j.clone()).unwrap(), v, "{j}");
    j
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// The `USERS_SPEC` problem at line 25 (AC-06: `DELETE /users/{id}` has no responses).
fn delete_problem() -> SpecProblem {
    SpecProblem {
        rule: "operation-responses".into(),
        code: "spec.operation_no_responses".into(),
        severity: SpecSeverity::Error,
        path: vec!["paths".into(), "/users/{id}".into(), "delete".into()],
        line: 25,
        column: 7,
        end_line: 25,
        end_column: 16,
        args: args(&[("operation", "DELETE /users/{id}")]),
        message: "Operation must define at least one response".into(),
    }
}

fn tree() -> WorkspaceTree {
    WorkspaceTree {
        root: "/tmp/ws".into(),
        name: "ws".into(),
        read_only: false,
        nodes: vec![],
    }
}

fn warning() -> Diagnostic {
    Diagnostic::new("spec.sync_duplicate_link", "GET /pets/{id} is linked twice")
        .arg("operation", "GET /pets/{id}")
}

// ---- AC-01.a: enum strings ----

#[test]
fn ac01_a_severity_and_sync_group_strings() {
    for (s, j) in [
        (SpecSeverity::Error, "error"),
        (SpecSeverity::Warning, "warning"),
        (SpecSeverity::Hint, "hint"),
    ] {
        assert_eq!(rt(&s), json!(j));
    }
    let groups = [
        (SyncGroup::Name, "name"),
        (SyncGroup::Url, "url"),
        (SyncGroup::Params, "params"),
        (SyncGroup::Headers, "headers"),
        (SyncGroup::Body, "body"),
        (SyncGroup::Auth, "auth"),
        (SyncGroup::Description, "description"),
        (SyncGroup::BaseUrl, "base_url"),
    ];
    for (g, j) in groups {
        assert_eq!(rt(&g), json!(j));
    }
    // Declaration order is the canonical group order.
    let mut sorted: Vec<SyncGroup> = groups.iter().rev().map(|(g, _)| *g).collect();
    sorted.sort();
    assert_eq!(sorted, groups.map(|(g, _)| g));
}

// ---- AC-01.b: SpecProblem of USERS_SPEC line 25 ----

#[test]
fn ac01_b_problem_serializes_severity_path_and_position() {
    let j = rt(&delete_problem());
    assert_eq!(j["severity"], json!("error"));
    assert_eq!(j["path"], json!(["paths", "/users/{id}", "delete"]));
    assert_eq!(j["line"], json!(25));
    assert_eq!(j["column"], json!(7));
    assert_eq!(j["args"], json!({"operation": "DELETE /users/{id}"}));
}

// ---- AC-01.c: lint, list and text DTOs ----

#[test]
fn ac01_c_lint_entry_link_text_changed_open_round_trip() {
    let lint = SpecLint {
        version: Some("3.1.0".into()),
        paths: 2,
        operations: 2,
        errors: 1,
        warnings: 2,
        hints: 0,
        problems: vec![delete_problem()],
    };
    assert_eq!(rt(&lint)["version"], json!("3.1.0"));
    let empty = SpecLint {
        version: None,
        problems: vec![],
        ..lint
    };
    let j = rt(&empty);
    assert_eq!(j["version"], Value::Null);
    assert!(j.as_object().unwrap().contains_key("version"), "{j}");
    assert_eq!(j["problems"], json!([]));

    let link = SpecLink {
        collection: Id::new(),
        name: "Pets API".into(),
        stale: true,
    };
    rt(&link);
    let entry = SpecEntry {
        path: "specs/users.openapi.yaml".into(),
        name: "users.openapi.yaml".into(),
        version: None,
        errors: 1,
        warnings: 2,
        revision: "0123456789abcdef".into(),
        collections: vec![link],
    };
    let j = rt(&entry);
    assert_eq!(j["version"], Value::Null);
    assert!(j.as_object().unwrap().contains_key("version"), "{j}");

    rt(&SpecText {
        path: "specs/pets.yaml".into(),
        text: "openapi: 3.0.3\n".into(),
        revision: "0123456789abcdef".into(),
    });
    let changed = SpecChanged {
        path: "specs/pets.yaml".into(),
        revision: None,
    };
    let j = rt(&changed);
    assert_eq!(j["revision"], Value::Null);
    assert!(j.as_object().unwrap().contains_key("revision"), "{j}");
    rt(&SpecChanged {
        revision: Some("0123456789abcdef".into()),
        ..changed
    });
    rt(&ApiDesignOpen {
        spec: Some("specs/pets.yaml".into()),
    });
    assert_eq!(rt(&ApiDesignOpen { spec: None })["spec"], Value::Null);
}

// ---- AC-01.d: docs preview DTOs ----

#[test]
fn ac01_d_doc_types_round_trip_and_missing_body_is_null() {
    let list = DocOperation {
        key: "GET /pets".into(),
        method: "GET".into(),
        path: "/pets".into(),
        summary: "List pets".into(),
        description: String::new(),
        operation_id: "listPets".into(),
        deprecated: false,
        line: 13,
        params: vec![DocParam {
            name: "limit".into(),
            location: "query".into(),
            required: false,
            schema: "integer".into(),
            description: String::new(),
        }],
        body: None,
        responses: vec![DocResponse {
            status: "200".into(),
            description: "OK".into(),
            media: "application/json".into(),
            example: "[]".into(),
        }],
    };
    let create = DocOperation {
        key: "POST /pets".into(),
        method: "POST".into(),
        operation_id: "createPet".into(),
        line: 30,
        params: vec![],
        body: Some(DocBody {
            media: "application/json".into(),
            example: "{\n  \"name\": \"Rex\"\n}".into(),
        }),
        ..list.clone()
    };
    let doc = SpecDoc {
        title: "Pets API".into(),
        version: "1.0.0".into(),
        description: "Pets of the **demo** store.".into(),
        servers: vec![DocServer {
            url: "https://pets.example.test/v1".into(),
            description: String::new(),
        }],
        tags: vec![DocTag {
            name: "pets".into(),
            description: "Pet operations".into(),
            operations: vec![list, create],
        }],
    };
    let j = rt(&doc);
    let ops = &j["tags"][0]["operations"];
    assert_eq!(ops[0]["body"], Value::Null);
    assert!(ops[0].as_object().unwrap().contains_key("body"), "{ops}");
    assert_eq!(ops[1]["body"]["media"], json!("application/json"));
}

// ---- AC-01.e: sync DTOs ----

#[test]
fn ac01_e_sync_plan_report_undone_round_trip() {
    let req = Id::new();
    let plan = SyncPlan {
        id: Id::new(),
        spec: "specs/pets.yaml".into(),
        spec_revision: "0123456789abcdef".into(),
        collection: Some(Id::new()),
        collection_name: "Pets API".into(),
        added: vec![SyncAdd {
            key: "add:DELETE /pets/{id}".into(),
            operation: "DELETE /pets/{id}".into(),
            name: "Delete pet".into(),
            folder: Some("pets".into()),
        }],
        updated: vec![
            SyncUpdate {
                key: format!("upd:{req}"),
                request: Some(req),
                name: "Get pet".into(),
                groups: vec![SyncGroup::Headers],
            },
            SyncUpdate {
                key: "upd:collection".into(),
                request: None,
                name: "Pets API".into(),
                groups: vec![SyncGroup::BaseUrl],
            },
        ],
        conflicts: vec![SyncConflict {
            key: format!("con:{req}:name"),
            request: Some(req),
            name: "All pets".into(),
            group: SyncGroup::Name,
            ours: "All pets".into(),
            theirs: "List all pets".into(),
        }],
        moved: vec![SyncMove {
            key: format!("mov:{req}"),
            request: req,
            name: "Get pet".into(),
            from: "GET /pets/{id}".into(),
            to: "GET /pets/{petId}".into(),
        }],
        orphaned: vec![SyncOrphan {
            key: format!("del:{req}"),
            request: req,
            name: "Create pet".into(),
            operation: "POST /pets".into(),
        }],
        unchanged: 1,
        relink: false,
        warnings: vec![warning()],
    };
    let j = rt(&plan);
    assert_eq!(j["updated"][1]["request"], Value::Null);
    assert_eq!(j["conflicts"][0]["group"], json!("name"));
    let fresh = SyncPlan {
        collection: None,
        added: vec![],
        ..plan
    };
    let j = rt(&fresh);
    assert_eq!(j["collection"], Value::Null);
    assert_eq!(j["added"], json!([]));

    let report = SyncReport {
        collection: Id::new(),
        created: vec![Id::new()],
        updated: vec![req],
        deleted: vec![],
        undo: 7,
        delete_undo: Some(8),
        tree: tree(),
        warnings: vec![warning()],
    };
    rt(&report);
    let j = rt(&SyncReport {
        delete_undo: None,
        ..report
    });
    assert_eq!(j["delete_undo"], Value::Null);
    rt(&SyncUndone {
        tree: tree(),
        warnings: vec![warning()],
    });
}
