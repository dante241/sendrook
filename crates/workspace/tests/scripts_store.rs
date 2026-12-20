//! Script storage in workspace files.
//! Clause map: AC-01.a `literal_block_per_line`; AC-01.b `empty_blocks_not_written`;
//! AC-01.c `round_trip_exact`; AC-01.d `container_scripts`; AC-01.e `format_version_lazy`;
//! AC-01.f `newer_format_read_only`; AC-02.a–d `legacy_events_migrate_in_memory`;
//! AC-02.e `open_writes_nothing_then_save_is_typed`; AC-02.f `scripts_string_is_parse`,
//! `scripts_string_is_a_warning_other_items_open`.
//! Assertion storage: AC-01.a `ac01_a_assertions_yaml_round_trip`; AC-01.b
//! `ac01_b_assertionless_request_bytes_unchanged`; AC-01.c `ac01_c_format_version_6_never_lowered`,
//! `ac01_c_scripts_without_assertions_stay_5`, `ac01_c_empty_assertions_keep_version`.

use crate::common;
mod scripts_store_support;

use std::fs;

use common::snapshot;
use scripts_store_support::*;
use sendrook_model::{AssertOp, AssertTarget, CURRENT_FORMAT_VERSION, Scripts};
use sendrook_workspace::{WorkspaceError, open, read_request_file, save};
use serde_json::json;
#[test]
fn ac01_c_scripts_without_assertions_stay_5() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    fold(&mut o).scripts = pre("x();");
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(open(dir.path()).unwrap().workspace.format_version, 5);
}

#[test]
fn ac01_c_empty_assertions_keep_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let old = open(dir.path()).unwrap().workspace.format_version;
    assert_eq!(old, 1, "fixture version");
    echo(&mut o).assertions = vec![];
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let mut back = open(dir.path()).unwrap();
    assert_eq!(back.workspace.format_version, 1);

    fold(&mut back).scripts = pre("x();");
    echo(&mut back).assertions = vec![];
    save(&back.workspace, dir.path(), &mut back.file_index).unwrap();
    assert_eq!(open(dir.path()).unwrap().workspace.format_version, 5);
}

#[test]
fn ac01_a_assertions_yaml_round_trip() {
    use AssertOp::*;
    use AssertTarget::*;
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let p = |s: &str| s.to_string();
    let mut off = row(Header { name: p("X-Trace") }, Ne, "abc");
    off.enabled = false;
    echo(&mut o).assertions = vec![
        row(Status, Eq, "200"),
        off,
        row(ResponseTime, Lt, "1000"),
        row(
            JsonPath {
                path: p("$.json.name"),
            },
            Contains,
            "A",
        ),
        row(
            Schema {
                path: p("schemas/user.json"),
            },
            Matches,
            "",
        ),
        row(
            OpenApi {
                path: p("openapi.yaml"),
            },
            Gt,
            "",
        ),
    ];
    let rows = echo(&mut o).assertions.clone();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let file = files(dir.path(), &mut o).2;
    let t = text(&file);
    for key in [
        "assertions:",
        "kind: status",
        "op: eq",
        "kind: header",
        "name: X-Trace",
        "op: ne",
        "enabled: false",
        "kind: response_time",
        "op: lt",
        "kind: json_path",
        "op: contains",
        "kind: schema",
        "op: matches",
        "kind: openapi",
        "op: gt",
    ] {
        assert!(t.contains(key), "{key:?} missing:\n{t}");
    }
    // `expected` is always a string: `200` is quoted (either YAML quote style).
    assert!(
        t.contains("expected: '200'") || t.contains("expected: \"200\""),
        "expected not a quoted string:\n{t}"
    );
    assert_eq!(
        t.matches("enabled").count(),
        1,
        "enabled written when true:\n{t}"
    );
    assert_eq!(read_request_file(&file).unwrap().assertions, rows);
    let mut back = open(dir.path()).unwrap();
    assert_eq!(echo(&mut back).assertions, rows);
}

#[test]
fn ac01_b_assertionless_request_bytes_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let plain_id = plain(&mut o).id;
    let plain_file = dir.path().join(o.file_index.path(plain_id).unwrap());
    let before = fs::read(&plain_file).unwrap();
    echo(&mut o).assertions = vec![row(AssertTarget::Status, AssertOp::Eq, "200")];
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(
        fs::read(&plain_file).unwrap(),
        before,
        "request without assertions changed"
    );
    assert!(!text(&plain_file).contains("assertions"));
}

#[test]
fn ac01_c_format_version_6_never_lowered() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let old = open(dir.path()).unwrap().workspace.format_version;
    assert!(old < 5, "fixture already at {old}");
    echo(&mut o).assertions = vec![row(AssertTarget::Status, AssertOp::Eq, "200")];
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let mut back = open(dir.path()).unwrap();
    assert_eq!(back.workspace.format_version, 6);
    assert!(text(&dir.path().join("sendrook.yaml")).contains("format_version: 6"));

    echo(&mut back).assertions.clear();
    save(&back.workspace, dir.path(), &mut back.file_index).unwrap();
    assert_eq!(open(dir.path()).unwrap().workspace.format_version, 6);
}

#[test]
fn literal_block_per_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    echo(&mut o).scripts = post(&ECHO_POST.join("\n"));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let t = text(&files(dir.path(), &mut o).2);
    assert!(t.contains("scripts:\n"), "{t}");
    assert!(t.contains("post_response: |"), "{t}");
    for line in ECHO_POST {
        assert!(
            t.contains(&format!("\n    {line}\n")),
            "{line:?} not a 4-space line:\n{t}"
        );
    }
    assert!(!t.contains("\\n"), "escaped newline in file:\n{t}");
}

#[test]
fn empty_blocks_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    echo(&mut o).scripts = pre("a();\nb();");
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let (_, folder, req) = files(dir.path(), &mut o);
    let t = text(&req);
    assert!(t.contains("pre_request: |"), "{t}");
    assert!(!t.contains("post_response"), "{t}");
    assert!(
        !text(&folder).contains("scripts"),
        "Scripts::default() written"
    );
}

#[test]
fn single_line_script_is_not_a_block() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    echo(&mut o).scripts = pre("one();");
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let t = text(&files(dir.path(), &mut o).2);
    assert!(
        t.contains("pre_request:") && !t.contains("pre_request: |"),
        "{t}"
    );
    let mut back = open(dir.path()).unwrap();
    assert_eq!(echo(&mut back).scripts, pre("one();"));
}

#[test]
fn round_trip_exact() {
    let code = "const q = \"quoted\";\n\tconst p = 'a\\\\b' + \"\\\"\";\n\nend();\n\n";
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    echo(&mut o).scripts = Scripts {
        pre_request: code.into(),
        post_response: format!("{code}\n"),
        ..Scripts::default()
    };
    let want = echo(&mut o).scripts.clone();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(echo(&mut open(dir.path()).unwrap()).scripts, want);
    let req = files(dir.path(), &mut o).2;
    assert_eq!(read_request_file(&req).unwrap().scripts, want);
}

#[test]
fn container_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    coll(&mut o).scripts = pre("c1();\nc2();");
    fold(&mut o).scripts = post("f1();\nf2();");
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let (c, f, _) = files(dir.path(), &mut o);
    assert!(text(&c).contains("pre_request: |"), "{}", text(&c));
    assert!(text(&f).contains("post_response: |"), "{}", text(&f));
    let mut back = open(dir.path()).unwrap();
    assert_eq!(coll(&mut back).scripts, pre("c1();\nc2();"));
    assert_eq!(fold(&mut back).scripts, post("f1();\nf2();"));
}

#[test]
fn format_version_lazy() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let old = open(dir.path()).unwrap().workspace.format_version;
    assert!(old < 5, "scriptless workspace already at {old}");
    let plain_id = plain(&mut o).id;
    let plain_file = dir.path().join(o.file_index.path(plain_id).unwrap());
    let plain_before = fs::read(&plain_file).unwrap();
    assert!(!text(&plain_file).contains("scripts"));

    fold(&mut o).scripts = pre("x();\ny();");
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(open(dir.path()).unwrap().workspace.format_version, 5);
    assert_eq!(
        fs::read(&plain_file).unwrap(),
        plain_before,
        "scriptless request changed"
    );
}

#[test]
fn newer_format_read_only() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    let manifest = dir.path().join("sendrook.yaml");
    let t = text(&manifest);
    let newer = CURRENT_FORMAT_VERSION + 1;
    let bumped = t.replace("format_version: 1", &format!("format_version: {newer}"));
    assert_ne!(t, bumped, "{t}");
    fs::write(&manifest, bumped).unwrap();
    let mut o = open(dir.path()).unwrap();
    assert!(o.read_only);
    assert!(
        o.warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new")
    );
    let err = save(&o.workspace, dir.path(), &mut o.file_index).unwrap_err();
    assert!(
        matches!(err, WorkspaceError::FormatTooNew { found, .. } if found == newer),
        "{err:?}"
    );
}

/// The fixture with legacy `scripts:` event arrays appended to its three files; returns
/// the workspace as created (its index locates the files).
fn legacy(dir: &std::path::Path) -> sendrook_workspace::Opened {
    let mut o = demo(dir);
    let (c, f, r) = files(dir, &mut o);
    append(&c, LEGACY_COLLECTION);
    append(&f, LEGACY_FOLDER);
    append(&r, LEGACY_REQUEST);
    o
}

#[test]
fn legacy_events_migrate_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let mut created = legacy(dir.path());
    let req = files(dir.path(), &mut created).2;
    let mut o = open(dir.path()).unwrap();
    let want_req = Scripts {
        pre_request: "pm.variables.set(\"a\", \"1\");\npm.variables.set(\"b\", \"2\");".into(),
        post_response: "pm.test(\"legacy\", () => {});".into(),
        ..Scripts::default()
    };
    assert_eq!(echo(&mut o).scripts, want_req);
    assert!(!echo(&mut o).extra.contains_key("scripts"));
    assert_eq!(read_request_file(&req).unwrap().scripts, want_req);
    assert_eq!(coll(&mut o).scripts, post("one();\ntwo();"));
    assert!(!coll(&mut o).extra.contains_key("scripts"));
    let kept = json!({"listen": "beforeQuery", "script": {"exec": ["kept();"]}});
    let f = fold(&mut o);
    assert_eq!(f.scripts.pre_request, "first();\nsecond();");
    assert_eq!(f.scripts.post_response, "");
    assert_eq!(f.scripts.postman_events, vec![kept]);
    assert!(!f.extra.contains_key("scripts"));
    let warned: Vec<_> = o
        .warnings
        .iter()
        .filter(|w| w.code == "workspace.script_kept")
        .collect();
    assert_eq!(warned.len(), 1, "{:?}", o.warnings);
    assert_eq!(
        warned[0].args.get("listen").map(String::as_str),
        Some("beforeQuery")
    );
    assert!(
        warned[0]
            .args
            .get("location")
            .is_some_and(|l| !l.is_empty()),
        "{warned:?}"
    );
}

#[test]
fn open_writes_nothing_then_save_is_typed() {
    let dir = tempfile::tempdir().unwrap();
    let mut created = legacy(dir.path());
    let (_, folder, req) = files(dir.path(), &mut created);
    let before = snapshot(dir.path());
    let mtime = |p: &std::path::Path| fs::metadata(p).unwrap().modified().unwrap();
    let times = (mtime(&folder), mtime(&req));
    let mut o = open(dir.path()).unwrap();
    assert_eq!(snapshot(dir.path()), before, "open wrote files");
    assert_eq!((mtime(&folder), mtime(&req)), times);

    let want = (echo(&mut o).scripts.clone(), fold(&mut o).scripts.clone());
    let legacy_bytes = (fs::read(&folder).unwrap(), fs::read(&req).unwrap());
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(
        (fs::read(&folder).unwrap(), fs::read(&req).unwrap()),
        legacy_bytes,
        "a save rewrote unchanged items"
    );

    echo(&mut o).description = "touched".into();
    fold(&mut o).description = "touched".into();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let t = text(&req);
    assert!(
        t.contains("pre_request: |") && !t.contains("prerequest"),
        "{t}"
    );
    assert!(!text(&folder).contains("prerequest"), "{}", text(&folder));
    let mut back = open(dir.path()).unwrap();
    assert_eq!(
        (
            echo(&mut back).scripts.clone(),
            fold(&mut back).scripts.clone()
        ),
        want
    );
}

#[test]
fn scripts_string_is_a_warning_other_items_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let (_, _, req) = files(dir.path(), &mut o);
    let plain_id = plain(&mut o).id;
    append(&req, "scripts: not a map\n");
    let bytes = fs::read(&req).unwrap();

    let mut back = open(dir.path()).unwrap();
    let warned: Vec<_> = back
        .warnings
        .iter()
        .filter(|w| w.code == "workspace.parse")
        .collect();
    assert_eq!(warned.len(), 1, "{:?}", back.warnings);
    assert_eq!(warned[0].args.get("path"), Some(&req.display().to_string()));
    assert!(fold(&mut back).items.is_empty(), "broken request loaded");
    assert_eq!(plain(&mut back).id, plain_id);

    save(&back.workspace, dir.path(), &mut back.file_index).unwrap();
    assert_eq!(fs::read(&req).unwrap(), bytes, "file rewritten");
}

#[test]
fn scripts_string_is_parse() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let req = files(dir.path(), &mut o).2;
    append(&req, "scripts: not a map\n");
    let bytes = fs::read(&req).unwrap();
    let path_of = |args: &std::collections::BTreeMap<String, String>| args.get("path").cloned();
    let named = match open(dir.path()) {
        Err(e) => (e.code() == "workspace.parse")
            .then(|| path_of(&e.args()))
            .flatten(),
        Ok(o) => o
            .warnings
            .iter()
            .find(|w| w.code == "workspace.parse")
            .and_then(|w| path_of(&w.args)),
    };
    assert_eq!(named, Some(req.display().to_string()));
    assert_eq!(
        read_request_file(&req).unwrap_err().code(),
        "workspace.parse"
    );
    assert_eq!(fs::read(&req).unwrap(), bytes, "file rewritten");
}
