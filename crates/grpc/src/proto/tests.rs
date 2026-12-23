use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{GrpcMethodInfo, GrpcMethodKind, GrpcServiceInfo};
use tempfile::TempDir;

use crate::error::GrpcError;
use crate::{json, proto, services};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/proto");

/// Workspace root with the fixture protos under `protos/` plus `extra` files (relative path, text).
fn workspace(extra: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().unwrap();
    let protos = root.path().join("protos");
    fs::create_dir_all(protos.join("common")).unwrap();
    for name in ["greeter.proto", "broken.proto", "common/meta.proto"] {
        fs::copy(Path::new(FIXTURE).join(name), protos.join(name)).unwrap();
    }
    for (path, text) in extra {
        fs::write(root.path().join(path), text).unwrap();
    }
    root
}

fn files(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

fn greeter_method(name: &str, kind: GrpcMethodKind) -> GrpcMethodInfo {
    GrpcMethodInfo {
        name: name.to_owned(),
        path: format!("helloworld.Greeter/{name}"),
        kind,
        input: "helloworld.HelloRequest".to_owned(),
        output: "helloworld.HelloReply".to_owned(),
    }
}

#[test]
fn ac06_a_greeter_proto_compiles_with_imports_into_four_methods() {
    let greeter = GrpcServiceInfo {
        name: "helloworld.Greeter".to_owned(),
        methods: vec![
            greeter_method("SayHello", GrpcMethodKind::Unary),
            greeter_method("SayHelloStream", GrpcMethodKind::Server),
            greeter_method("Collect", GrpcMethodKind::Client),
            greeter_method("Chat", GrpcMethodKind::Bidi),
        ],
    };
    let reflection = "syntax = \"proto3\";\npackage grpc.reflection.v1;\n\
        import \"google/protobuf/empty.proto\";\n\
        service ServerReflection { rpc Info (google.protobuf.Empty) returns (google.protobuf.Empty); }\n";
    let echo = "syntax = \"proto3\";\npackage a.b;\nimport \"google/protobuf/empty.proto\";\n\
        service Echo { rpc Echo (google.protobuf.Empty) returns (google.protobuf.Empty); }\n";
    let root = workspace(&[
        ("protos/reflection.proto", reflection),
        ("protos/echo.proto", echo),
    ]);
    let echo_service = GrpcServiceInfo {
        name: "a.b.Echo".to_owned(),
        methods: vec![GrpcMethodInfo {
            name: "Echo".to_owned(),
            path: "a.b.Echo/Echo".to_owned(),
            kind: GrpcMethodKind::Unary,
            input: "google.protobuf.Empty".to_owned(),
            output: "google.protobuf.Empty".to_owned(),
        }],
    };
    let cases: [(&[&str], Vec<GrpcServiceInfo>); 2] = [
        (&["protos/greeter.proto"], vec![greeter.clone()]),
        (
            &[
                "protos/reflection.proto",
                "protos/greeter.proto",
                "protos/echo.proto",
            ],
            vec![echo_service, greeter],
        ),
    ];
    for (paths, want) in cases {
        let pool = proto::compile(root.path(), &files(paths), &[], None).unwrap();
        assert_eq!(services::services(&pool), want, "files {paths:?}");
    }
}

#[test]
fn ac06_c_missing_or_no_file_is_proto_not_found() {
    let root = workspace(&[]);
    let cases: [(&[&str], &str); 2] = [
        (&["protos/missing.proto"], "protos/missing.proto"),
        (&[], ""),
    ];
    for (paths, want) in cases {
        let err = proto::compile(root.path(), &files(paths), &[], None).unwrap_err();
        assert_eq!(err.code(), "grpc.proto_not_found", "files {paths:?}");
        match err {
            GrpcError::ProtoNotFound { file } => assert_eq!(file, want, "files {paths:?}"),
            other => panic!("files {paths:?}: unexpected {other:?}"),
        }
    }
}

#[test]
fn ac06_d_broken_proto_is_proto_invalid_with_line() {
    let root = workspace(&[]);
    let err = proto::compile(root.path(), &files(&["protos/broken.proto"]), &[], None).unwrap_err();
    assert_eq!(err.code(), "grpc.proto_invalid");
    match err {
        GrpcError::ProtoInvalid {
            file, line, column, ..
        } => {
            assert_eq!(file, "protos/broken.proto");
            assert_eq!(line, 7);
            assert!(column > 0, "column {column}");
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn ac07_f_bad_message_json_is_message_invalid() {
    let root = workspace(&[]);
    let pool = proto::compile(root.path(), &files(&["protos/greeter.proto"]), &[], None).unwrap();
    let input = pool.get_message_by_name("helloworld.HelloRequest").unwrap();
    assert!(json::to_message(input.clone(), "{\"name\": \"x\"}").is_ok());
    let cases: [(&str, Option<u32>); 2] = [("{\"name\": ", Some(1)), ("{\"nam\": \"x\"}", None)];
    for (text, want_line) in cases {
        let err = json::to_message(input.clone(), text).unwrap_err();
        assert_eq!(err.code(), "grpc.message_invalid", "text {text:?}");
        match err {
            GrpcError::MessageInvalid { line, column, .. } => {
                if let Some(want) = want_line {
                    assert_eq!(line, want, "text {text:?}");
                    assert!(column > 0, "text {text:?}: column {column}");
                }
            }
            other => panic!("text {text:?}: unexpected {other:?}"),
        }
    }
}

#[test]
fn ac06_a_imports_resolve_through_import_paths() {
    let root = tempfile::tempdir().unwrap();
    let protos = root.path().join("protos");
    fs::create_dir_all(&protos).unwrap();
    fs::copy(
        Path::new(FIXTURE).join("greeter.proto"),
        protos.join("greeter.proto"),
    )
    .unwrap();
    let vendor = tempfile::tempdir().unwrap();
    fs::create_dir_all(vendor.path().join("common")).unwrap();
    fs::copy(
        Path::new(FIXTURE).join("common/meta.proto"),
        vendor.path().join("common/meta.proto"),
    )
    .unwrap();
    let greeter = files(&["protos/greeter.proto"]);

    assert!(proto::compile(root.path(), &greeter, &[], None).is_err());
    let pool = proto::compile(root.path(), &greeter, &[vendor.path().to_path_buf()], None).unwrap();
    let names: Vec<String> = services::services(&pool)
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, ["helloworld.Greeter"]);
    assert!(pool.get_message_by_name("common.Meta").is_some());
}

#[test]
fn ac06_e_edited_proto_on_disk_is_recompiled() {
    let root = workspace(&[]);
    let greeter = files(&["protos/greeter.proto"]);
    let method_paths = |pool: &prost_reflect::DescriptorPool| -> Vec<String> {
        services::services(pool)
            .into_iter()
            .flat_map(|s| s.methods)
            .map(|m| m.path)
            .collect()
    };
    let before = proto::compile(root.path(), &greeter, &[], None).unwrap();
    assert!(!method_paths(&before).contains(&"helloworld.Greeter/Ping".to_owned()));

    let path = root.path().join("protos/greeter.proto");
    let text = fs::read_to_string(&path).unwrap();
    let anchor = "rpc SayHello (HelloRequest) returns (HelloReply);";
    assert!(text.contains(anchor));
    let edited = text.replace(
        anchor,
        &format!("{anchor}\n  rpc Ping (HelloRequest) returns (HelloReply);"),
    );
    fs::write(&path, edited).unwrap();

    let after = proto::compile(root.path(), &greeter, &[], None).unwrap();
    assert!(method_paths(&after).contains(&"helloworld.Greeter/Ping".to_owned()));
}

#[test]
fn ac07_f_to_json_is_canonical_proto3_json() {
    let root = workspace(&[]);
    let pool = proto::compile(root.path(), &files(&["protos/greeter.proto"]), &[], None).unwrap();
    let reply = pool.get_message_by_name("helloworld.HelloReply").unwrap();
    let canonical = r#"{"message":"Hello Sendrook","at":"2026-12-14T00:00:00Z","count":"1"}"#;
    let want: serde_json::Value = serde_json::from_str(canonical).unwrap();
    let inputs = [
        canonical,
        "{\n  \"count\": 1,\n  \"message\": \"Hello Sendrook\",\n  \"at\": \"2026-12-14T00:00:00Z\"\n}",
    ];
    for text in inputs {
        let message = json::to_message(reply.clone(), text).unwrap();
        let out = json::to_json(&message);
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, want, "input {text:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_confined_compile_refuses_an_import_linked_outside_the_root() {
    // `..` and absolute import names never parse; a symlink is the way out.
    let outer = tempfile::tempdir().unwrap();
    fs::write(
        outer.path().join("x.proto"),
        "syntax = \"proto3\";\npackage x;\n",
    )
    .unwrap();
    let root = outer.path().join("ws");
    fs::create_dir_all(root.join("protos")).unwrap();
    let root = dunce::canonicalize(root).unwrap();
    std::os::unix::fs::symlink(outer.path().join("x.proto"), root.join("protos/x.proto")).unwrap();
    let text = "syntax = \"proto3\";\npackage a;\nimport \"x.proto\";\n";
    fs::write(root.join("protos/a.proto"), text).unwrap();
    let files = files(&["protos/a.proto"]);
    let err = proto::compile(&root, &files, &[], Some(&root)).unwrap_err();
    assert!(matches!(err, GrpcError::PathOutside { .. }), "{err:?}");
    assert_eq!(err.code(), "workspace.path_outside");
    // Unconfined, the same import compiles.
    assert!(proto::compile(&root, &files, &[], None).is_ok());
}
