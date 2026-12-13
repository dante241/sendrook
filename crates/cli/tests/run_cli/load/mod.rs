//! `sendrook load`, black-box through the binary, on the `load-api` fixture of `support.rs`.

mod support;

use std::fs;

use self::support::*;
use crate::support::{file_names, is_report_name, json_out, stderr, stdout};

const SHORT: [&str; 4] = ["--duration", "1s", "--rps", "5"];

/// Lines of `text` that start with `<n>s ` (the per-second progress lines).
fn ticks(text: &str) -> Vec<String> {
    let tick = |l: &str| {
        l.split_once("s ")
            .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
    };
    text.lines()
        .filter(|l| tick(l))
        .map(str::to_string)
        .collect()
}

/// `text` with every run of digits (and decimal points between them) replaced by `#`.
fn masked(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let number = c.is_ascii_digit() || (c == '.' && out.ends_with('#'));
        if !number {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

#[test]
fn ac16_a_one_tick_line_per_second_in_order() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &["--vus", "2", "--rps", "5", "--duration", "2s"]);
    exits(&out, 0);
    let text = stdout(&out);
    let one = line_index(&text, "1s ").unwrap_or_else(|| panic!("no 1s line:\n{text}"));
    let two = line_index(&text, "2s ").unwrap_or_else(|| panic!("no 2s line:\n{text}"));
    assert!(one < two, "{text}");
    for line in ticks(&text) {
        for word in ["req", "err", "p95", "VU"] {
            assert!(line.contains(word), "{word} missing in {line:?}");
        }
    }
}

#[test]
fn ac16_b_summary_block_after_the_ticks() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &SHORT);
    exits(&out, 0);
    let text = stdout(&out);
    let last = ticks(&text)
        .pop()
        .unwrap_or_else(|| panic!("no tick:\n{text}"));
    let after = text.split_once(&last).unwrap().1.to_lowercase();
    for word in [
        "requests", "req/s", "errors", "p50", "p95", "p99", "dropped",
    ] {
        assert!(after.contains(word), "summary lacks {word}:\n{text}");
    }
}

#[test]
fn ac16_c_warnings_on_stderr_before_the_first_tick() {
    let fx = LoadApi::new();
    let (code, text) = fx.load_interleaved(OK, &[&["--env", "Remote"][..], &SHORT].concat());
    assert_eq!(code, Some(0), "{text}");
    let warning = line_index(&text, "[load.remote_target] ").expect("no remote warning");
    let tick = line_index(&text, "1s ").expect("no tick");
    assert!(warning < tick, "{text}");

    let out = fx.load(SCRIPTED, &SHORT);
    exits(&out, 0);
    let err = stderr(&out);
    assert!(
        err.lines()
            .any(|l| l.starts_with("[load.scripts_skipped] ")),
        "{err}"
    );
}

#[test]
fn ac16_d_var_env_file_and_folder_reach_the_engine() {
    let fx = LoadApi::new();
    exits(
        &fx.load(ECHO, &[&SHORT[..], &["--var", "envVal=zz"]].concat()),
        0,
    );
    let seen = fx.header_values("/echo", "x-env");
    assert!(
        !seen.is_empty() && seen.iter().all(|v| v == "zz"),
        "{seen:?}"
    );

    let fx = LoadApi::new();
    let file = fx.tmp.path().join("vars.env");
    fs::write(&file, "envVal=ff\n").unwrap();
    let file = file.to_string_lossy();
    exits(
        &fx.load(ECHO, &[&SHORT[..], &["--env-file", &file]].concat()),
        0,
    );
    let seen = fx.header_values("/echo", "x-env");
    assert!(
        !seen.is_empty() && seen.iter().all(|v| v == "ff"),
        "{seen:?}"
    );

    let fx = LoadApi::new();
    exits(
        &fx.load(LOAD, &[&SHORT[..], &["--folder", "Session"]].concat()),
        0,
    );
    let paths = fx.paths();
    assert!(!paths.is_empty(), "nothing sent");
    assert!(
        paths.iter().all(|p| p == "/me" || p == "/login"),
        "{paths:?}"
    );
}

#[test]
fn ac16_e_defaults_and_help() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &[&SHORT[..], &["--format", "json"]].concat());
    exits(&out, 0);
    let doc = json_out(&out);
    assert_eq!(doc["config"]["vus"], 10, "{doc}");
    assert_eq!(doc["config"]["ramp_up_ms"], 0, "{doc}");

    let help = fx
        .command(PASSPHRASE)
        .args(["load", "--help"])
        .output()
        .unwrap();
    exits(&help, 0);
    let text = stdout(&help);
    let duration = text.lines().skip_while(|l| !l.contains("--duration"));
    let block: String = duration.take(4).collect::<Vec<_>>().join(" ");
    assert!(block.contains("[default: 30s]"), "{text}");
}

#[test]
fn ac16_f_lang_vi_prints_the_vi_lines() {
    let fx = LoadApi::new();
    let en = fx.load(OK, &SHORT);
    let vi = fx.load(OK, &[&SHORT[..], &["--lang", "vi"]].concat());
    exits(&en, 0);
    exits(&vi, 0);
    let (en, vi) = (masked(&stdout(&en)), masked(&stdout(&vi)));
    assert!(!vi.trim().is_empty(), "no vi output");
    assert_ne!(en, vi, "vi output equals en:\n{vi}");
}

#[test]
fn ac17_a_request_errors_without_thresholds_exit_0() {
    let fx = LoadApi::new();
    exits(&fx.load(ERR500, &SHORT), 0);
}

#[test]
fn ac17_b_caps_and_no_limits() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &["--vus", "101"]);
    exits(&out, 2);
    assert!(has_error(&out, "load.cap_exceeded"), "{}", output(&out));
    assert!(fx.paths().is_empty(), "sent {:?}", fx.paths());
    exits(
        &fx.load(OK, &[&["--vus", "101", "--no-limits"][..], &SHORT].concat()),
        0,
    );
}

#[test]
fn ac17_c_setup_errors_exit_2_before_sending() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &["--duration", "0s"]);
    exits(&out, 2);
    assert!(has_error(&out, "load.duration_invalid"), "{}", output(&out));
    let out = fx.load(OK, &["--ramp-up", "2s", "--duration", "1s"]);
    exits(&out, 2);
    assert!(has_error(&out, "load.invalid"), "{}", output(&out));
    let out = fx.load(PROMPTED, &SHORT);
    exits(&out, 2);
    assert!(
        has_error(&out, "template.prompt_required"),
        "{}",
        output(&out)
    );
    exits(&fx.load("collections/load/nope.req.yaml", &SHORT), 2);
    assert!(fx.paths().is_empty(), "sent {:?}", fx.paths());
}

#[test]
fn ac17_d_stopping_error_exits_2() {
    let fx = LoadApi::new();
    let mut cmd = fx.command("wrong");
    let out = cmd
        .args(["load", &fx.path(ECHO), "--env", "Local"])
        .args(SHORT)
        .output();
    let out = out.unwrap();
    exits(&out, 2);
    assert!(
        stderr(&out).lines().any(|l| l.starts_with("error[")),
        "{}",
        output(&out)
    );
    assert!(fx.paths().is_empty(), "sent {:?}", fx.paths());
}

/// Runs `load <rel> --env Local <args…>`, sends SIGINT once the server received `hits`
/// requests on `path` and returns the output with the time from the signal.
#[cfg(unix)]
fn interrupted_after(
    fx: &LoadApi,
    rel: &str,
    args: &[&str],
    path: &str,
    hits: usize,
) -> (std::process::Output, std::time::Duration) {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let child = fx
        .command(PASSPHRASE)
        .args(["load", &fx.path(rel), "--env", "Local"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while fx.paths().iter().filter(|p| *p == path).count() < hits {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no {hits} on {path}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let at = Instant::now();
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    assert!(kill.unwrap().success());
    (child.wait_with_output().unwrap(), at.elapsed())
}

#[cfg(unix)]
#[test]
fn ac17_e_sigint_exits_130_quickly_even_with_a_failed_threshold() {
    let fx = LoadApi::new();
    let (out, took) = fx.interrupted(SLOW, &["--vus", "1", "--rps", "2", "--duration", "30s"]);
    exits(&out, 130);
    assert!(took < std::time::Duration::from_secs(2), "took {took:?}");

    // One user: the second request starts only after the first failing response is in.
    let fx = LoadApi::new();
    let args = [
        "--vus",
        "1",
        "--rps",
        "5",
        "--duration",
        "30s",
        "--max-error-rate",
        "1%",
    ];
    let (out, took) = interrupted_after(&fx, ASSERT404, &args, "/status/404", 2);
    exits(&out, 130);
    assert!(took < std::time::Duration::from_secs(2), "took {took:?}");
}

#[test]
fn ac15_d_cli_thresholds() {
    let fx = LoadApi::new();
    exits(
        &fx.load(
            ASSERT404,
            &[&SHORT[..], &["--max-error-rate", "1%"]].concat(),
        ),
        1,
    );
    let pass = ["--max-error-rate", "1", "--max-p95", "5s"];
    exits(&fx.load(OK, &[&SHORT[..], &pass].concat()), 0);
    let out = fx.load(OK, &[&SHORT[..], &["--max-error-rate", "abc"]].concat());
    exits(&out, 2);
    assert!(
        has_error(&out, "load.threshold_invalid"),
        "{}",
        output(&out)
    );
}

#[test]
fn ac18_a_format_json_is_one_document_and_warnings_stay_on_stderr() {
    let fx = LoadApi::new();
    let remote = ["--env", "Remote", "--format", "json"];
    let out = fx.load_raw(OK, &[&remote[..], &SHORT].concat());
    exits(&out, 0);
    let doc: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("one JSON document");
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert!(ticks(&stdout(&out)).is_empty(), "{}", stdout(&out));
    let err = stderr(&out);
    assert!(
        err.lines().any(|l| l.starts_with("[load.remote_target]")),
        "{err}"
    );
}

#[test]
fn ac18_b_reporter_json_html_default_paths() {
    let fx = LoadApi::new();
    exits(
        &fx.load(OK, &[&SHORT[..], &["--reporter", "json,html"]].concat()),
        0,
    );
    let dir = fx.cwd.path().join("sendrook-reports");
    let mut names = file_names(&dir);
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(is_report_name(&names[0], "ok-load", "html"), "{names:?}");
    assert!(is_report_name(&names[1], "ok-load", "json"), "{names:?}");
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join(&names[1])).unwrap()).unwrap();
    assert_eq!(json["schema"], "sendrook.load/1");
    let html = fs::read_to_string(dir.join(&names[0])).unwrap();
    assert!(html.starts_with("<!doctype html>"), "{html}");
}

#[test]
fn ac18_c_export_paths_are_written_with_their_folders() {
    let fx = LoadApi::new();
    let exports = [
        "--reporter-json-export",
        "a/b.json",
        "--reporter-html-export",
        "c.html",
    ];
    exits(&fx.load(OK, &[&SHORT[..], &exports].concat()), 0);
    let json = fs::read_to_string(fx.cwd.path().join("a/b.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["schema"], "sendrook.load/1");
    let html = fs::read_to_string(fx.cwd.path().join("c.html")).unwrap();
    assert!(html.starts_with("<!doctype html>"), "{html}");
}

#[test]
fn ac18_d_reporter_junit_is_a_usage_error() {
    let fx = LoadApi::new();
    let out = fx.load(OK, &[&SHORT[..], &["--reporter", "junit"]].concat());
    exits(&out, 2);
    // A clap value error names the flag (as `run` does for `--reporter xml`).
    assert!(stderr(&out).contains("--reporter"), "{}", output(&out));
    assert!(!fx.cwd.path().join("sendrook-reports").exists());
    assert!(fx.paths().is_empty(), "sent {:?}", fx.paths());
}

#[test]
fn ac18_e_unwritable_html_export_is_cli_io() {
    let fx = LoadApi::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("x.html");
    let target = target.to_string_lossy();
    let out = fx.load(
        OK,
        &[&SHORT[..], &["--reporter-html-export", &target]].concat(),
    );
    exits(&out, 2);
    assert!(has_error(&out, "cli.io"), "{}", output(&out));
}
