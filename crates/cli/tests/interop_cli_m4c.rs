//! `sendrook import <PATH>...` over files and folders and `sendrook export --as
//! postman|har|openapi3`, black-box through the binary.
//!
//! Clause map:
//! - `folder_imports_every_source_one_line_each` → AC-13.a
//! - `several_paths_import_each` → AC-13.b
//! - `dry_run_lists_source_and_count_writes_nothing` → AC-13.c
//! - `bad_source_on_stderr_others_imported_exit_1` → AC-13.d
//! - `no_path_is_a_usage_error` → AC-13.e
//! - `export_har_openapi3_postman_match_the_engine` → AC-13.f
//! - `unknown_export_id_lists_har_and_openapi3` → AC-13.g
//! - `help_names_the_new_formats_in_en_and_vi` → AC-13.h
//! - `welcome_import_hint_lists_every_format` → AC-17.d

mod interop_cli_m4c_support;

use std::fs;

use interop_cli_m4c_support::*;
use sendrook_model::ExportFormat;

#[test]
fn folder_imports_every_source_one_line_each() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let out = import(std::slice::from_ref(&drop), ws.path(), &[]);
    assert_exit(&out, 0);
    let roots = roots(ws.path());
    for name in ["Auth", "checkout", "Petstore"] {
        assert!(roots.iter().any(|r| r == name), "{name}: {roots:?}");
    }
    // (source name, a word of its format, its request count)
    let sources = [
        ("auth", "bruno", 2),
        ("checkout.har", "har", 3),
        ("swagger.json", "swagger", 3),
    ];
    let text = stdout(&out);
    for (source, format, requests) in sources {
        let summary = |line: &&str| {
            // The path and name are left out so their letters and digits do not count.
            let rest = line.replace(s(&drop), "").replace(source, "");
            let numbers: Vec<&str> = rest.split(|c: char| !c.is_ascii_digit()).collect();
            line.contains(source)
                && rest.to_lowercase().contains(format)
                && numbers.contains(&requests.to_string().as_str())
        };
        let lines = text.lines().filter(summary).count();
        assert_eq!(
            lines, 1,
            "one line with {source}, {format}, {requests}: {text}"
        );
    }
    // Warnings are printed: one source with a warning (the Swagger form-data file field)
    // prints more than one source without any (`CV API`).
    let printed = |out: &std::process::Output| {
        let all = format!("{}{}", stdout(out), stderr(out));
        all.lines().filter(|l| !l.trim().is_empty()).count()
    };
    let swagger = import(&[drop.join("swagger.json")], empty_workspace().path(), &[]);
    let cv_api = drop.with_file_name("cv-api.postman_collection.json");
    fs::write(&cv_api, CV_API_POSTMAN).unwrap();
    let clean = import(&[cv_api], empty_workspace().path(), &[]);
    assert_exit(&clean, 0);
    assert!(
        printed(&swagger) > printed(&clean),
        "no warning printed:\n{}{}",
        stdout(&swagger),
        stderr(&swagger)
    );
}

#[test]
fn several_paths_import_each() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let paths = [drop.join("swagger.json"), drop.join("checkout.har")];
    assert_exit(&import(&paths, ws.path(), &[]), 0);
    let roots = roots(ws.path());
    for name in ["Petstore", "checkout"] {
        assert!(roots.iter().any(|r| r == name), "{name}: {roots:?}");
    }
}

#[test]
fn dry_run_lists_source_and_count_writes_nothing() {
    let (_tmp, drop) = dropped();
    let ws = empty_workspace();
    let before = files(ws.path());
    let swagger = drop.join("swagger.json");
    let out = import(std::slice::from_ref(&swagger), ws.path(), &["--dry-run"]);
    assert_exit(&out, 0);
    let text = stdout(&out);
    let line = text
        .lines()
        .find(|l| l.contains("swagger.json"))
        .unwrap_or_else(|| panic!("no swagger.json line: {text}"));
    // Petstore has 3 operations; the source path is left out so its digits do not count.
    let rest = line.replace(s(&swagger), "");
    let numbers: Vec<&str> = rest.split(|c: char| !c.is_ascii_digit()).collect();
    assert!(numbers.contains(&"3"), "request count missing: {line}");
    assert_eq!(files(ws.path()), before, "dry run wrote files");
}

#[test]
fn bad_source_on_stderr_others_imported_exit_1() {
    let (tmp, drop) = dropped();
    let bad = tmp.path().join("bad.json");
    fs::write(&bad, "{\n  \"info\": {\n    \"name\": ,\n").unwrap();
    let ws = empty_workspace();
    let out = import(&[drop.join("swagger.json"), bad], ws.path(), &[]);
    assert_exit(&out, 1);
    let err = stderr(&out);
    assert!(err.contains("bad.json"), "{err}");
    assert!(err.contains("import.json"), "{err}");
    assert!(roots(ws.path()).iter().any(|r| r == "Petstore"));
}

#[test]
fn no_path_is_a_usage_error() {
    let ws = empty_workspace();
    assert_exit(&run(&["import", "--workspace", s(ws.path())]), 2);
}

#[test]
fn export_har_openapi3_postman_match_the_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("cv-api.postman_collection.json");
    fs::write(&file, CV_API_POSTMAN).unwrap();
    let ws = empty_workspace();
    assert_exit(&import(&[file], ws.path(), &[]), 0);
    let (engine, id, dir) = opened(ws.path(), "CV API");
    let engine_text = |f| block_on(engine.export_items(id, f)).unwrap().text;

    let out_file = tmp.path().join("out.har");
    let out = run(&["export", s(&dir), "--as", "har", "-o", s(&out_file)]);
    assert_exit(&out, 0);
    let har = fs::read_to_string(&out_file).unwrap();
    assert_eq!(har, engine_text(ExportFormat::Har));

    let out = run(&["export", s(&dir), "--as", "openapi3"]);
    assert_exit(&out, 0);
    let text = stdout(&out);
    assert!(text.starts_with("openapi: 3.0.3"), "{text}");
    assert_eq!(
        text.trim_end(),
        engine_text(ExportFormat::Openapi3).trim_end()
    );

    let out = run(&["export", s(&dir), "--as", "postman"]);
    assert_exit(&out, 0);
    let postman = engine_text(ExportFormat::Postman);
    assert_eq!(stdout(&out).trim_end(), postman.trim_end());
}

#[test]
fn unknown_export_id_lists_har_and_openapi3() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("cv-api.postman_collection.json");
    fs::write(&file, CV_API_POSTMAN).unwrap();
    let ws = empty_workspace();
    assert_exit(&import(&[file], ws.path(), &[]), 0);
    let (_engine, _id, dir) = opened(ws.path(), "CV API");
    let out = run(&["export", s(&dir), "--as", "xyz"]);
    assert_exit(&out, 2);
    let err = stderr(&out);
    for id in ["har", "openapi3"] {
        assert!(err.contains(id), "{id} not listed: {err}");
    }
}

#[test]
fn help_names_the_new_formats_in_en_and_vi() {
    let formats = ["Bruno", "HAR", "Swagger 2.0", "OpenAPI 3"];
    for command in ["import", "export"] {
        for lang in ["en", "vi"] {
            let out = run(&[command, "--lang", lang, "--help"]);
            assert_exit(&out, 0);
            let help = stdout(&out);
            for format in formats {
                assert!(
                    help.contains(format),
                    "{command} ({lang}) lacks {format}: {help}"
                );
            }
        }
    }
}

#[test]
fn welcome_import_hint_lists_every_format() {
    let key = "workspace-welcome-import-hint";
    let list = "Postman, Insomnia, OpenAPI, Swagger, Bruno, HAR, cURL";
    assert_eq!(fluent("en", "workspace.ftl", key), list);
    let vi = fluent("vi", "workspace.ftl", key);
    for name in list.split(", ") {
        assert!(vi.contains(name), "vi lacks {name}: {vi}");
    }
}
