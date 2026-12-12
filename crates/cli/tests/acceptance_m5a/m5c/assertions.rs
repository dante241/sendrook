//! Assertion results through `sendrook run` / `sendrook send` (AC-11.a–e), the CLI side of
//! report write errors (AC-15.d) and `sendrook run <target_path>` from the workspace root
//! (AC-15.e).

use std::fs;

use super::support::*;

const FAIL_LINE: &str = "[test] fail Status == 200: expected 200, got 404";

#[test]
fn ac11_a_run_with_a_failed_row_prints_it_and_exits_1() {
    let fx = Fx::new();
    let out = fx.cli("run", &[&fx.path(MISSING)]);
    assert_eq!(out.status.code(), Some(1), "{}", output(&out));
    assert!(has_line(&output(&out), FAIL_LINE), "{}", output(&out));

    let out = fx.cli("run", &[&fx.path(GET_JSON)]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "all rows pass: {}",
        output(&out)
    );
}

#[test]
fn ac11_b_junit_names_the_row_and_marks_an_assertion_error() {
    let fx = Fx::new();
    let xml = fx.tmp.path().join("j.xml");
    let out = fx.cli(
        "run",
        &[
            &fx.path(MISSING),
            "--reporter",
            "junit",
            "--reporter-junit-export",
            &xml.to_string_lossy(),
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", output(&out));
    let text = fs::read_to_string(&xml).unwrap();
    let at = text
        .find(r#"<testcase name="Status == 200""#)
        .unwrap_or_else(|| panic!("no testcase for the row:\n{text}"));
    let case = &text[at..at + text[at..].find("</testcase>").unwrap_or(text.len() - at)];
    let failure = &case[case
        .find("<failure")
        .unwrap_or_else(|| panic!("no failure: {case}"))..];
    let failure = &failure[..failure.find('>').unwrap()];
    assert!(failure.contains(r#"type="AssertionError""#), "{case}");
}

#[test]
fn ac11_c_run_json_tests_carry_source_and_reason() {
    let fx = Fx::new();
    let out = fx.cli("run", &[&fx.path(MISSING), "--format", "json"]);
    let tests = run_tests(&json_out(&out));
    assert_eq!(tests.len(), 1, "{tests:?}");
    assert_eq!(tests[0]["source"], "assertion");
    assert_eq!(tests[0]["reason"]["code"], "assert.mismatch");
    assert_eq!(tests[0]["name"], "Status == 200");
}

#[test]
fn ac11_d_send_prints_the_failure_and_exits_0() {
    let fx = Fx::new();
    let out = fx.cli("send", &[&fx.path(MISSING)]);
    assert_eq!(out.status.code(), Some(0), "{}", output(&out));
    assert!(has_line(&output(&out), FAIL_LINE), "{}", output(&out));

    let out = fx.cli("send", &[&fx.path(MISSING), "--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", output(&out));
    let doc = json_out(&out);
    let tests = doc["tests"].as_array().expect("tests");
    assert_eq!(tests.len(), 1, "{doc}");
    assert_eq!(tests[0]["passed"], false);
}

#[test]
fn ac11_e_untrusted_copy_runs_rows_and_skips_scripts() {
    let fx = Fx::new();
    let clone = fx.untrusted_copy();
    let out = fx.cli(
        "run",
        &[&clone.join(SCRIPTED).to_string_lossy(), "--format", "json"],
    );
    let tests = run_tests(&json_out(&out));
    let names: Vec<&str> = tests.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["Status == 200"], "{tests:?}");
    assert_eq!(tests[0]["passed"], true);
}

#[test]
fn ac15_d_cli_report_write_error_stays_cli_io_exit_2() {
    let fx = Fx::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("r.json");
    let out = fx.cli(
        "run",
        &[
            &fx.path(GET_JSON),
            "--reporter-json-export",
            &target.to_string_lossy(),
        ],
    );
    assert_eq!(out.status.code(), Some(2), "{}", output(&out));
    assert!(stderr(&out).contains("error[cli.io]"), "{}", stderr(&out));
}

#[test]
fn ac15_e_run_target_paths_from_the_workspace_root() {
    let fx = Fx::new();
    for (path, code) in [
        (".", 1),
        ("collections/shop", 1),
        ("collections/shop/orders", 0),
        (GET_JSON, 0),
    ] {
        let out = fx
            .sendrook(&fx.root)
            .args(["run", path, "--env", "Staging"])
            .output()
            .unwrap();
        assert!(
            !output(&out).contains("run.not_a_target"),
            "{path}: {}",
            output(&out)
        );
        assert_eq!(out.status.code(), Some(code), "{path}: {}", output(&out));
    }
}
