#![cfg(feature = "acceptance")]
//! Interop acceptance suite for the CLI, black-box through the `sendrook` binary:
//! `sendrook import <PATH>... --workspace <DIR> [--dry-run]` over files and folders
//! (every item of every readable source) and `sendrook export <PATH> --as har|openapi3`
//! (AC-13). Expected export text comes from an in-process engine on the same workspace;
//! the `drop/` fixture is written into a temp directory.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance m4c::`.

#[path = "../../../import/tests/acceptance_m4c/drop.rs"]
mod drop;
mod support;

use std::fs;
use std::path::PathBuf;

use sendrook_model::ExportFormat;

use drop::write_drop;
use support::*;

fn dropped() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = write_drop(tmp.path());
    (tmp, dir)
}

fn import(paths: &[PathBuf], ws: &std::path::Path, extra: &[&str]) -> std::process::Output {
    let mut args: Vec<&str> = vec!["import"];
    args.extend(paths.iter().map(|p| s(p)));
    args.extend(["--workspace", s(ws)]);
    args.extend_from_slice(extra);
    run(&args)
}

#[test]
fn ac13_a_import_folder_creates_three_collections_one_line_per_source() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let out = import(std::slice::from_ref(&drop), ws.path(), &[]);
    assert_ok(&out);
    let roots = roots(ws.path());
    for name in ["Auth", "checkout", "Petstore"] {
        assert!(roots.contains(&name.to_string()), "{name}: {roots:?}");
    }
    let text = stdout(&out);
    let lines: Vec<&str> = text.lines().collect();
    for source in ["auth", "checkout.har", "swagger.json"] {
        assert_eq!(
            lines.iter().filter(|l| l.contains(source)).count(),
            1,
            "one line for {source}: {text}"
        );
    }
}

#[test]
fn ac13_b_several_paths_import_each() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let out = import(
        &[drop.join("swagger.json"), drop.join("checkout.har")],
        ws.path(),
        &[],
    );
    assert_ok(&out);
    let roots = roots(ws.path());
    assert!(roots.contains(&"Petstore".to_string()), "{roots:?}");
    assert!(roots.contains(&"checkout".to_string()), "{roots:?}");
}

#[test]
fn ac13_c_dry_run_lists_sources_and_counts_writes_nothing() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let before = files(ws.path());
    let out = import(&[drop.join("swagger.json")], ws.path(), &["--dry-run"]);
    assert_ok(&out);
    let text = stdout(&out);
    let line = text
        .lines()
        .find(|l| l.contains("swagger.json"))
        .unwrap_or_else(|| panic!("no swagger.json line: {text}"));
    assert!(line.contains('3'), "request count missing: {line}");
    assert_eq!(files(ws.path()), before, "dry run wrote files");
}

#[test]
fn ac13_d_bad_source_reported_others_imported_exit_1() {
    let (tmp, drop) = dropped();
    let bad = tmp.path().join("bad.json");
    fs::write(&bad, "{\n  \"info\": {\n    \"name\": ,\n").unwrap();
    let ws = empty_workspace();
    let out = import(&[drop.join("swagger.json"), bad], ws.path(), &[]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    assert!(
        err.contains("bad.json") && err.contains("import.json"),
        "{err}"
    );
    assert!(roots(ws.path()).contains(&"Petstore".to_string()));
}

#[test]
fn ac13_e_no_path_is_a_usage_error() {
    let ws = empty_workspace();
    let out = run(&["import", "--workspace", s(ws.path())]);
    assert_eq!(code(&out), Some(2), "{}", stderr(&out));
}

#[test]
fn ac13_f_export_har_and_openapi3_equal_engine_text() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    assert_ok(&import(&[drop.join("swagger.json")], ws.path(), &[]));
    let (engine, id) = opened(ws.path(), "Petstore");
    let dir = container_path(&engine, id);

    let har = block_on(engine.export_items(id, ExportFormat::Har)).unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let out_file = out_dir.path().join("out.har");
    let out = run(&["export", s(&dir), "--as", "har", "-o", s(&out_file)]);
    assert_ok(&out);
    assert_eq!(fs::read_to_string(&out_file).unwrap(), har.text);

    let out = run(&["export", s(&dir), "--as", "openapi3"]);
    assert_ok(&out);
    assert!(
        stdout(&out).starts_with("openapi: 3.0.3"),
        "{}",
        stdout(&out)
    );
    let openapi = block_on(engine.export_items(id, ExportFormat::Openapi3)).unwrap();
    assert_eq!(stdout(&out).trim_end(), openapi.text.trim_end());

    let postman = block_on(engine.export_items(id, ExportFormat::Postman)).unwrap();
    let out = run(&["export", s(&dir), "--as", "postman"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim_end(), postman.text.trim_end());
}

#[test]
fn ac13_g_unknown_export_id_lists_har_and_openapi3() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    assert_ok(&import(&[drop.join("swagger.json")], ws.path(), &[]));
    let (engine, id) = opened(ws.path(), "Petstore");
    let out = run(&["export", s(&container_path(&engine, id)), "--as", "xyz"]);
    assert_eq!(code(&out), Some(2), "{}", stderr(&out));
    let err = stderr(&out);
    for id in ["postman", "har", "openapi3"] {
        assert!(err.contains(id), "{id} not listed: {err}");
    }
}

#[test]
fn ac13_h_help_names_the_new_formats_in_en_and_vi() {
    let import_formats: &[&str] = &["Bruno", "HAR", "Swagger 2.0", "OpenAPI 3"];
    let export_formats: &[&str] = &["HAR", "OpenAPI 3"];
    for (command, formats) in [("import", import_formats), ("export", export_formats)] {
        for lang in ["en", "vi"] {
            let out = run(&[command, "--lang", lang, "--help"]);
            assert_ok(&out);
            let help = stdout(&out);
            for format in formats {
                assert!(
                    help.contains(format),
                    "{command} --help ({lang}) lacks {format}: {help}"
                );
            }
        }
    }
}
