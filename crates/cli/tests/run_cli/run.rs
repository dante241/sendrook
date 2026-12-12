//! Targets, flags and the human output of `sendrook run`.

use std::fs;
use std::time::Duration;

use crate::support::*;

#[test]
fn ac16_a_collection_prints_request_lines_tests_and_summary() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = request_lines(&out);
    assert_eq!(lines.len(), 4, "{lines:?}");
    for (name, method) in [
        ("Get customer", "GET"),
        ("Create order", "POST"),
        ("Stats", "GET"),
        ("Binary", "GET"),
    ] {
        let line = line_of(&out, name).unwrap_or_else(|| panic!("no {name} line: {lines:?}"));
        assert!(
            line.contains(method) && line.contains("200"),
            "{name}: {line}"
        );
    }
    let text = stdout(&out);
    assert!(has_line(&text, "[test] pass status 200"), "{text}");
    assert!(has_line(&text, "[test] pass echo customer"), "{text}");
    let all: Vec<&str> = text.lines().collect();
    let get = all.iter().position(|l| l.contains("Get customer")).unwrap();
    let test = all
        .iter()
        .position(|l| *l == "[test] pass status 200")
        .unwrap();
    assert_eq!(test, get + 1, "the test line follows its request:\n{text}");
    let summary = last_line(&out);
    assert!(
        !summary.starts_with("[test] ") && !lines.contains(&summary),
        "{text}"
    );
}

#[test]
fn ac16_a_warnings_go_to_stderr() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP)]);
    assert!(
        stderr_has(&out, "[template.undefined] "),
        "{}",
        stderr(&out)
    );
    assert!(
        !stdout(&out).contains("template.undefined"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn ac16_b_workspace_root_runs_in_order_up_to_the_error() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.root.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    assert!(line_of(&out, "Get customer").is_some(), "{}", stdout(&out));
    assert!(line_of(&out, "Needs prompt").is_some(), "{}", stdout(&out));
    for name in ["Never", "Slow", "After"] {
        assert!(line_of(&out, name).is_none(), "{name}: {}", stdout(&out));
    }
}

#[test]
fn ac16_c_folder_and_file_targets() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(CUSTOMERS)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(request_lines(&out).len(), 1, "{}", stdout(&out));
    let out = fx.run(&[&fx.path(GET_CUSTOMER)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = request_lines(&out);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Get customer"), "{lines:?}");
}

#[test]
fn ac16_d_folder_flag_repeats() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP), "--folder", "Admin"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = request_lines(&out);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(line_of(&out, "Stats").is_some() && line_of(&out, "Binary").is_some());
    let out = fx.run(&[&fx.path(SHOP), "--folder", "Admin", "--folder", "Customers"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(request_lines(&out).len(), 3, "{}", stdout(&out));
}

#[test]
fn ac16_e_iterations_and_delay() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(SHOP),
        "--iterations",
        "2",
        "--delay-request",
        "100",
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(request_lines(&out).len(), 8, "{}", stdout(&out));
    let hits = fx.server.hits();
    assert_eq!(hits.len(), 8);
    for pair in hits.windows(2) {
        let gap = pair[1].at.duration_since(pair[0].at);
        assert!(gap >= Duration::from_millis(100), "gap {gap:?}");
    }
}

#[test]
fn ac16_f_broken_prints_failures_and_errors() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(BROKEN)]);
    assert!(
        has_line(
            &stdout(&out),
            "[test] fail found: expected response to have status code 200 but got 404"
        ),
        "{}",
        stdout(&out)
    );
    assert!(
        stderr_has(&out, "error[template.prompt_required]"),
        "{}",
        stderr(&out)
    );
    assert!(stderr_has(&out, "error[script.error]"), "{}", stderr(&out));
}

#[test]
fn ac16_g_setup_errors_exit_2_before_any_send() {
    let fx = Shop::new();
    let empty_dir = tempfile::tempdir().unwrap();
    let bad_data = fx.tmp.path().join("bad.json");
    fs::write(&bad_data, "[{\"customer\": ").unwrap();
    let empty = empty_dir.path().to_string_lossy().into_owned();
    let shop = fx.path(SHOP);
    let bad_data = bad_data.to_string_lossy().into_owned();
    let cases = [
        (vec![&*empty, "--env", "Staging"], "error[run.not_a_target]"),
        (
            vec![&*shop, "--env", "Staging", "--folder", "Nope"],
            "error[run.folder_not_found]",
        ),
        (
            vec![&*shop, "--env", "Staging", "--data", &*bad_data],
            "error[run.data_invalid]",
        ),
        (vec![&*shop, "--env", "Nope"], "error[env.not_found]"),
    ];
    for (args, error) in cases {
        let out = fx.run_raw(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr_has(&out, error), "{args:?}: {}", stderr(&out));
    }
    assert_eq!(fx.server.count(), 0, "the server got a request");
}

#[test]
fn ac16_h_bad_flags_exit_2_without_sending() {
    let fx = Shop::new();
    for flags in [["--iterations", "0"], ["--reporter", "xml"]] {
        let mut args = vec![fx.path(SHOP)];
        args.extend(flags.map(String::from));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = fx.run(&args);
        assert_eq!(out.status.code(), Some(2), "{flags:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains(flags[0]),
            "{flags:?}: {}",
            stderr(&out)
        );
    }
    assert_eq!(fx.server.count(), 0, "the server got a request");
}

#[test]
fn ac16_i_summary_follows_the_language() {
    let fx = Shop::new();
    let en = fx.run(&[&fx.path(CUSTOMERS)]);
    let vi = fx.run(&["--lang", "vi", &fx.path(CUSTOMERS)]);
    assert_eq!(vi.status.code(), Some(0), "stderr: {}", stderr(&vi));
    assert_ne!(last_line(&en), last_line(&vi));
}

#[test]
fn ac15_e_untrusted_run_skips_scripts() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let out = fx.run(&[&clone.join(SHOP).to_string_lossy()]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        stderr(&out).contains("script.skipped_untrusted"),
        "{}",
        stderr(&out)
    );
    let order = fx.server.on("/echo");
    assert_eq!(order.len(), 1);
    assert_eq!(order[0].json()["seen"], "0", "{}", order[0].json());
}

#[test]
fn ac15_f_trust_runs_scripts_without_writing_settings() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let before = fx.settings();
    let report = fx.tmp.path().join("trust.json");
    let out = fx.run(&[
        &clone.join(SHOP).to_string_lossy(),
        "--trust",
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let tests: Vec<String> = json_items(&doc)
        .iter()
        .flat_map(|i| i["tests"].as_array().unwrap().clone())
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(tests.iter().any(|t| t == "status 200"), "{tests:?}");
    assert_eq!(fx.settings(), before, "settings.json changed");
}

#[test]
fn ac07_e_run_writes_no_workspace_file() {
    let fx = Shop::new();
    let staging = fx.root.join("environments/staging.env.yaml");
    let collection = fx.root.join(SHOP).join("_collection.yaml");
    let local = fx.root.join(".sendrook/local.yaml");
    let staging_before = fs::read(&staging).unwrap();
    let collection_before = fs::read(&collection).unwrap();
    let out = fx.run(&[&fx.path(SHOP), "--data", &fx.customers_csv()]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(fs::read(&staging).unwrap(), staging_before);
    assert_eq!(fs::read(&collection).unwrap(), collection_before);
    let local = fs::read_to_string(&local).unwrap_or_default();
    assert!(!local.contains("last"), "{local}");
}

#[test]
fn ac21_c_run_help_describes_every_flag() {
    let fx = Shop::new();
    let en = fx.sendrook().args(["run", "--help"]).output().unwrap();
    assert_eq!(en.status.code(), Some(0), "stderr: {}", stderr(&en));
    let help = squash(&stdout(&en));
    for id in [
        "cli-run-iterations",
        "cli-run-data",
        "cli-run-delay-request",
        "cli-run-bail",
        "cli-run-folder",
        "cli-run-trust",
        "cli-run-reporter",
        "cli-run-reporter-junit-export",
        "cli-run-reporter-json-export",
        "cli-format",
    ] {
        let text = squash(&ftl_message("en", id));
        assert!(help.contains(&text), "{id} {text:?}: {help}");
    }
    let vi = fx
        .sendrook()
        .args(["--lang", "vi", "run", "--help"])
        .output()
        .unwrap();
    assert_eq!(vi.status.code(), Some(0), "stderr: {}", stderr(&vi));
    assert_ne!(stdout(&vi), stdout(&en));
    let vi_help = squash(&stdout(&vi));
    let text = squash(&ftl_message("vi", "cli-run-iterations"));
    assert!(vi_help.contains(&text), "{text:?}: {vi_help}");
}
