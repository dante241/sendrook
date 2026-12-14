use std::fs;
use std::path::{Path, PathBuf};

use prost_reflect::DescriptorPool;
use serde_json::{Value, json};

use crate::{proto, skeleton};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/proto");

/// Pool of the fixture `greeter.proto` plus `extra` (written as `protos/extra.proto`).
fn pool(extra: Option<&str>) -> DescriptorPool {
    let root = tempfile::tempdir().unwrap();
    let protos = root.path().join("protos");
    fs::create_dir_all(protos.join("common")).unwrap();
    for name in ["greeter.proto", "common/meta.proto"] {
        fs::copy(Path::new(FIXTURE).join(name), protos.join(name)).unwrap();
    }
    let mut files = vec![PathBuf::from("protos/greeter.proto")];
    if let Some(text) = extra {
        fs::write(protos.join("extra.proto"), text).unwrap();
        files.push(PathBuf::from("protos/extra.proto"));
    }
    proto::compile(root.path(), &files, &[], None).unwrap()
}

#[test]
fn ac10_a_say_hello_skeleton_is_exact_pretty_json() {
    let text = skeleton::of(&pool(None), "helloworld.Greeter/SayHello").unwrap();
    assert_eq!(
        text,
        "{\n  \"name\": \"\",\n  \"times\": 0,\n  \"meta\": {\n    \"trace\": \"\",\n    \"tags\": [\n      \"\"\n    ],\n    \"level\": \"LEVEL_UNSPECIFIED\"\n  }\n}"
    );
}

#[test]
fn ac10_b_scalar_enum_timestamp_and_oneof_rules() {
    let extra = "syntax = \"proto3\";\npackage kinds;\n\
        import \"google/protobuf/timestamp.proto\";\n\
        enum Color { RED = 0; GREEN = 1; }\n\
        message All {\n\
          bool flag = 1;\n\
          int32 small = 2;\n\
          uint32 unsigned = 3;\n\
          int64 big = 4;\n\
          bytes blob = 5;\n\
          Color color = 6;\n\
          google.protobuf.Timestamp at = 7;\n\
          oneof choice { string first = 8; int32 second = 9; }\n\
        }\n\
        service Kinds { rpc Get (All) returns (All); }\n";
    let text = skeleton::of(&pool(Some(extra)), "kinds.Kinds/Get").unwrap();
    let got: Value = serde_json::from_str(&text).unwrap();
    let want = json!({
        "flag": false,
        "small": 0,
        "unsigned": 0,
        "big": "0",
        "blob": "",
        "color": "RED",
        "at": "1970-01-01T00:00:00Z",
        "first": "",
    });
    assert_eq!(got, want);
}

#[test]
fn ac10_c_self_referencing_message_stops_at_depth_three() {
    let extra = "syntax = \"proto3\";\npackage tree;\n\
        message Node { string name = 1; Node child = 2; }\n\
        service Trees { rpc Walk (Node) returns (Node); }\n";
    let text = skeleton::of(&pool(Some(extra)), "tree.Trees/Walk").unwrap();
    let got: Value = serde_json::from_str(&text).unwrap();
    let want = json!({
        "name": "",
        "child": {
            "name": "",
            "child": {
                "name": "",
                "child": {},
            },
        },
    });
    assert_eq!(got, want);
}

#[test]
fn ac10_d_unknown_method_is_method_not_found() {
    let pool = pool(None);
    for path in ["helloworld.Greeter/Missing", "helloworld.Nobody/SayHello"] {
        let err = skeleton::of(&pool, path).unwrap_err();
        assert_eq!(err.code(), "grpc.method_not_found", "path {path}");
    }
}
