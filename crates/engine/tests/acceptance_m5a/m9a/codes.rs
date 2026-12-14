//! AC-01.a–e: the spec DTOs on the JSON wire; the new error and warning codes are
//! registered.

use std::fmt::Debug;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};
use sendrook_model::{
    ApiDesignOpen, Diagnostic, DocBody, DocOperation, DocParam, DocResponse, DocServer, DocTag, Id,
    SpecChanged, SpecDoc, SpecEntry, SpecLink, SpecLint, SpecSeverity, SpecText, SyncAdd,
    SyncConflict, SyncGroup, SyncMove, SyncOrphan, SyncPlan, SyncReport, SyncUndone, SyncUpdate,
    WorkspaceTree,
};
use serde_json::{Value, json};

use super::support::*;

fn same<T: PartialEq + Debug>(back: &T, v: &T) {
    assert_eq!(back, v);
}

/// `$v` (a reference) as JSON, checked to read back equal.
macro_rules! round_trip {
    ($v:expr) => {{
        let v = $v;
        let json: Value = serde_json::to_value(v).unwrap();
        let back = serde_json::from_value(json.clone()).unwrap();
        same(&back, v);
        json
    }};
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
    Diagnostic {
        code: "spec.sync_duplicate_link".into(),
        args: args(&[("operation", "GET /pets/{id}")]),
        message: "m".into(),
    }
}

#[test]
fn ac01_a_severity_and_group_are_snake_case_strings() {
    for (s, want) in [
        (SpecSeverity::Error, "error"),
        (SpecSeverity::Warning, "warning"),
        (SpecSeverity::Hint, "hint"),
    ] {
        assert_eq!(round_trip!(&s), json!(want));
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
    for (g, want) in groups {
        assert_eq!(round_trip!(&g), json!(want));
    }
}

#[test]
fn ac01_b_users_spec_line_25_problem_on_the_wire() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    let problem = lint
        .problems
        .iter()
        .find(|p| p.line == 25)
        .unwrap_or_else(|| panic!("no problem at line 25: {lint:?}"));
    let json = round_trip!(problem);
    assert_eq!(json["severity"], json!("error"));
    assert_eq!(json["path"], json!(["paths", "/users/{id}", "delete"]));
    assert_eq!(json["line"], json!(25));
    assert_eq!(json["column"], json!(7));
}

#[test]
fn ac01_c_spec_file_types_round_trip_with_nulls() {
    let lint = SpecLint {
        version: None,
        paths: 0,
        operations: 0,
        errors: 1,
        warnings: 0,
        hints: 0,
        problems: vec![],
    };
    assert_eq!(round_trip!(&lint)["version"], Value::Null);
    let link = SpecLink {
        collection: Id::new(),
        name: "Pets API".into(),
        stale: true,
    };
    round_trip!(&link);
    round_trip!(&SpecEntry {
        path: PETS.into(),
        name: "pets.yaml".into(),
        version: Some("3.0.3".into()),
        errors: 0,
        warnings: 0,
        revision: "0123456789abcdef".into(),
        collections: vec![link],
    });
    round_trip!(&SpecText {
        path: PETS.into(),
        text: PETS_V1.into(),
        revision: "0123456789abcdef".into(),
    });
    let gone = SpecChanged {
        path: PETS.into(),
        revision: None,
    };
    assert_eq!(round_trip!(&gone)["revision"], Value::Null);
    round_trip!(&ApiDesignOpen {
        spec: Some(PETS.into()),
    });
    assert_eq!(
        round_trip!(&ApiDesignOpen { spec: None })["spec"],
        Value::Null
    );
}

#[test]
fn ac01_d_doc_types_round_trip_body_none_is_null() {
    let op = |body: Option<DocBody>| DocOperation {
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
        body,
        responses: vec![DocResponse {
            status: "200".into(),
            description: "OK".into(),
            media: "application/json".into(),
            example: "[]".into(),
        }],
    };
    let doc = SpecDoc {
        title: "Pets API".into(),
        version: "1.0.0".into(),
        description: String::new(),
        servers: vec![DocServer {
            url: "https://pets.example.test/v1".into(),
            description: String::new(),
        }],
        tags: vec![DocTag {
            name: "pets".into(),
            description: "Pet operations".into(),
            operations: vec![
                op(None),
                op(Some(DocBody {
                    media: "application/json".into(),
                    example: "{}".into(),
                })),
            ],
        }],
    };
    let json = round_trip!(&doc);
    assert_eq!(json["tags"][0]["operations"][0]["body"], Value::Null);
}

#[test]
fn ac01_e_sync_types_round_trip() {
    let request = Id::new();
    let plan = SyncPlan {
        id: Id::new(),
        spec: PETS.into(),
        spec_revision: "0123456789abcdef".into(),
        collection: None,
        collection_name: "Pets API".into(),
        added: vec![SyncAdd {
            key: "add:GET /pets".into(),
            operation: "GET /pets".into(),
            name: "List pets".into(),
            folder: Some("pets".into()),
        }],
        updated: vec![
            SyncUpdate {
                key: format!("upd:{request}"),
                request: Some(request),
                name: "List pets".into(),
                groups: vec![SyncGroup::Params],
            },
            SyncUpdate {
                key: "upd:collection".into(),
                request: None,
                name: "Pets API".into(),
                groups: vec![SyncGroup::BaseUrl],
            },
        ],
        conflicts: vec![SyncConflict {
            key: format!("con:{request}:name"),
            request: Some(request),
            name: "All pets".into(),
            group: SyncGroup::Name,
            ours: "All pets".into(),
            theirs: "List all pets".into(),
        }],
        moved: vec![SyncMove {
            key: format!("mov:{request}"),
            request,
            name: "Get pet".into(),
            from: "GET /pets/{id}".into(),
            to: "GET /pets/{petId}".into(),
        }],
        orphaned: vec![SyncOrphan {
            key: format!("del:{request}"),
            request,
            name: "Create pet".into(),
            operation: "POST /pets".into(),
        }],
        unchanged: 1,
        relink: true,
        warnings: vec![warning()],
    };
    let json = round_trip!(&plan);
    assert_eq!(json["collection"], Value::Null);
    assert_eq!(json["updated"][1]["request"], Value::Null);
    round_trip!(&SyncReport {
        collection: Id::new(),
        created: vec![request],
        updated: vec![],
        deleted: vec![],
        undo: 7,
        delete_undo: None,
        tree: tree(),
        warnings: vec![],
    });
    round_trip!(&SyncUndone {
        tree: tree(),
        warnings: vec![warning()],
    });
}

#[test]
fn codes_spec_errors_and_warnings_are_registered() {
    let errors = [
        "spec.not_found",
        "spec.path_invalid",
        "spec.exists",
        "spec.changed_on_disk",
        "spec.too_large",
        "spec.not_utf8",
        "spec.syntax",
        "spec.not_openapi",
        "spec.version_unsupported",
        "spec.sync_expired",
        "spec.sync_unknown_item",
        "spec.nothing_selected",
        "vars.stale_revision",
        "engine.no_workspace",
        "engine.undo_expired",
    ];
    for code in errors {
        assert!(ERROR_CODES.contains(&code), "{code} not in ERROR_CODES");
    }
    let warnings = [
        "spec.schema_required",
        "spec.schema_unknown_field",
        "spec.schema_type",
        "spec.schema_enum",
        "spec.schema_empty",
        "spec.schema_pattern",
        "spec.schema_format",
        "spec.schema_invalid",
        "spec.operation_no_responses",
        "spec.ref_missing",
        "spec.ref_cycle",
        "spec.ref_external",
        "spec.operation_id_duplicate",
        "spec.path_param_undeclared",
        "spec.path_param_unused",
        "spec.path_param_not_required",
        "spec.path_param_empty",
        "spec.path_ambiguous",
        "spec.operation_no_success",
        "spec.response_no_description",
        "spec.summary_lowercase",
        "spec.operation_id_missing",
        "spec.tag_undefined",
        "spec.no_servers",
        "spec.component_unused",
        "spec.path_trailing_slash",
        "spec.info_no_description",
        "spec.sync_duplicate_link",
        "spec.sync_undo_stale",
    ];
    for code in warnings {
        assert!(WARNING_CODES.contains(&code), "{code} not in WARNING_CODES");
    }
}
