//! `sendrook load`: output and flags (AC-16.a-f), exit codes (AC-17.a-e, AC-15.d), JSON
//! output and report files (AC-18.a-e).

use std::fs;
use std::process::Stdio;

use super::support::*;

/// Lines of stdout that are a tick line (`<n>s …`), as `(n, line)`.
fn ticks(text: &str) -> Vec<(u32, String)> {
    text.lines()
        .filter_map(|l| {
            let (n, rest) = l.split_once("s ")?;
            let n: u32 = n.parse().ok()?;
            (!rest.is_empty()).then(|| (n, l.to_string()))
        })
        .collect()
}

/// Text outside the `{ … }` placeables of a Fluent value, in pieces with a letter.
fn literal_parts(value: &str) -> Vec<String> {
    let mut parts = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for c in value.chars() {
        match c {
            '{' => {
                depth += 1;
                parts.push(std::mem::take(&mut cur));
            }
            '}' => depth -= 1,
            _ if depth == 0 => cur.push(c),
            _ => {}
        }
    }
    parts.push(cur);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| p.chars().any(char::is_alphabetic))
        .collect()
}

const SHORT: [&str; 4] = ["--duration", "1s", "--rps", "5"];

// ---------------------------------------------------------------- AC-16

#[test]
fn ac16_a_one_tick_line_per_second() {
    let fx = LoadFx::new();
    let out = fx.load(OK, &["--vus", "2", "--rps", "5", "--duration", "2s"]);
    exits(&out, 0);
    let text = stdout(&out);
    let ticks = ticks(&text);
    let seconds: Vec<u32> = ticks.iter().map(|(n, _)| *n).collect();
    let one = seconds.iter().position(|n| *n == 1).expect("no 1s line");
    let two = seconds.iter().position(|n| *n == 2).expect("no 2s line");
    assert!(one < two, "{text}");
    for (_, line) in &ticks {
        for word in ["req", "err", "p95", "VU"] {
            assert!(line.contains(word), "{line:?} lacks {word}");
        }
    }
}

#[test]
fn ac16_b_summary_after_the_ticks() {
    let fx = LoadFx::new();
    let out = fx.load(OK, &["--vus", "2", "--rps", "5", "--duration", "2s"]);
    exits(&out, 0);
    let text = stdout(&out);
    let lines: Vec<&str> = text.lines().collect();
    let last_tick = lines
        .iter()
        .rposition(|l| ticks(l).len() == 1)
        .expect("no tick line");
    let summary = lines[last_tick + 1..].join("\n").to_lowercase();
    for word in [
        "requests", "req/s", "errors", "p50", "p95", "p99", "dropped",
    ] {
        assert!(summary.contains(word), "summary lacks {word}:\n{summary}");
    }
    assert!(!ftl_ids("en", "cli.ftl", "cli-load-summary-").is_empty());
}

/// `sendrook <args…>` with stdout and stderr into one file, in write order.
fn merged(fx: &LoadFx, args: &[&str]) -> (i32, String) {
    let log = fx.tmp.path().join("merged.log");
    let file = fs::File::create(&log).unwrap();
    let status = fx
        .std_command()
        .args(args)
        .stdout(Stdio::from(file.try_clone().unwrap()))
        .stderr(Stdio::from(file))
        .status()
        .unwrap();
    (
        status.code().unwrap_or(-1),
        fs::read_to_string(log).unwrap(),
    )
}

#[test]
fn ac16_c_warnings_on_stderr_before_the_first_tick() {
    let fx = LoadFx::new();
    let ok = fx.path(OK);
    let args = [
        "load",
        ok.as_str(),
        "--env",
        "Remote",
        "--duration",
        "1s",
        "--rps",
        "2",
    ];
    let out = fx.cli(&args);
    exits(&out, 0);
    assert!(
        stderr(&out)
            .lines()
            .any(|l| l.starts_with("[load.remote_target] ")),
        "{}",
        output(&out)
    );
    assert!(!stdout(&out).contains("[load.remote_target]"));
    let (code, all) = merged(&fx, &args);
    assert_eq!(code, 0, "{all}");
    let warn = all
        .lines()
        .position(|l| l.starts_with("[load.remote_target]"))
        .expect("no warning");
    let first_tick = all
        .lines()
        .position(|l| ticks(l).len() == 1)
        .expect("no tick");
    assert!(warn < first_tick, "{all}");

    let out = fx.load(SCRIPTED, &SHORT);
    exits(&out, 0);
    assert!(
        stderr(&out)
            .lines()
            .any(|l| l.starts_with("[load.scripts_skipped] ")),
        "{}",
        output(&out)
    );
}

#[test]
fn ac16_d_var_env_file_and_folder() {
    let fx = LoadFx::new();
    let out = fx.load(
        ECHO,
        &["--var", "envVal=zz", "--duration", "1s", "--rps", "2"],
    );
    exits(&out, 0);
    let seen: Vec<String> = fx
        .server
        .hits()
        .iter()
        .filter_map(|h| h.header("x-env").map(str::to_string))
        .collect();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|v| v == "zz"), "{seen:?}");

    let fx = LoadFx::new();
    let env_file = fx.tmp.path().join("vars.env");
    fs::write(&env_file, "envVal=ff\n").unwrap();
    let env_file = env_file.to_string_lossy().into_owned();
    let out = fx.load(
        ECHO,
        &["--env-file", &env_file, "--duration", "1s", "--rps", "2"],
    );
    exits(&out, 0);
    let seen: Vec<String> = fx
        .server
        .hits()
        .iter()
        .filter_map(|h| h.header("x-env").map(str::to_string))
        .collect();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|v| v == "ff"), "{seen:?}");

    let fx = LoadFx::new();
    let out = fx.load(
        LOAD,
        &["--folder", "Session", "--duration", "1s", "--rps", "4"],
    );
    exits(&out, 0);
    let paths = fx.server.paths();
    assert!(!paths.is_empty());
    assert!(
        paths.iter().all(|p| p == "/me" || p == "/login"),
        "{paths:?}"
    );
}

#[test]
fn ac16_e_defaults() {
    let fx = LoadFx::new();
    let out = fx.load(OK, &["--duration", "1s", "--rps", "5", "--format", "json"]);
    exits(&out, 0);
    let doc = json_out(&out);
    assert_eq!(doc["config"]["vus"], 10, "{doc}");
    assert_eq!(doc["config"]["ramp_up_ms"], 0, "{doc}");

    let help = fx.cli(&["load", "--help"]);
    exits(&help, 0);
    let text = stdout(&help);
    let line = text
        .lines()
        .find(|l| l.contains("--duration"))
        .expect("no --duration in help");
    let rest = &text[text.find(line).unwrap()..];
    let block: String = rest.lines().take(4).collect::<Vec<_>>().join(" ");
    assert!(block.contains("[default: 30s]"), "{text}");
}

#[test]
fn ac16_f_lang_vi() {
    let fx = LoadFx::new();
    let out = fx.cli(&[
        "--lang",
        "vi",
        "load",
        &fx.path(OK),
        "--env",
        "Local",
        "--vus",
        "2",
        "--rps",
        "5",
        "--duration",
        "2s",
    ]);
    exits(&out, 0);
    let text = stdout(&out);
    let keys = ftl_ids("vi", "cli.ftl", "cli-load-summary-");
    assert!(!keys.is_empty());
    let mut differs = false;
    for key in keys.iter().chain(["cli-load-tick".to_string()].iter()) {
        let vi = ftl_value("vi", "cli.ftl", key);
        let en = ftl_value("en", "cli.ftl", key);
        differs |= vi != en;
        for part in literal_parts(&vi) {
            assert!(text.contains(&part), "{key}: {part:?} not in:\n{text}");
        }
    }
    assert!(differs, "vi cli-load-* equal en");
}

// ---------------------------------------------------------------- AC-17 / AC-15.d

#[test]
fn ac17_a_request_errors_without_thresholds_exit_0() {
    let fx = LoadFx::new();
    let out = fx.load(ERR500, &SHORT);
    exits(&out, 0);
    assert!(fx.server.count_path("/status/500") > 0);
}

#[test]
fn ac17_b_caps_and_no_limits() {
    let fx = LoadFx::new();
    let out = fx.load(OK, &["--vus", "101"]);
    exits(&out, 2);
    assert!(has_error(&out, "load.cap_exceeded"), "{}", output(&out));
    assert_eq!(fx.server.count(), 0);

    let out = fx.load(
        OK,
        &[
            "--vus",
            "101",
            "--no-limits",
            "--duration",
            "1s",
            "--rps",
            "5",
        ],
    );
    exits(&out, 0);
}

#[test]
fn ac17_c_setup_errors_exit_2_before_sending() {
    let fx = LoadFx::new();
    let cases: [(&str, &[&str], &str); 3] = [
        (OK, &["--duration", "0s"], "load.duration_invalid"),
        (OK, &["--ramp-up", "2s", "--duration", "1s"], "load.invalid"),
        (PROMPTED, &SHORT, "template.prompt_required"),
    ];
    for (rel, args, code) in cases {
        let out = fx.load(rel, args);
        exits(&out, 2);
        assert!(has_error(&out, code), "{code}: {}", output(&out));
    }
    let out = fx.load("collections/load/nope.req.yaml", &SHORT);
    exits(&out, 2);
    assert_eq!(fx.server.count(), 0);
}

#[test]
fn ac17_d_stopping_error_exits_2() {
    // The secret store cannot be opened: the run stops before its first send.
    let fx = LoadFx::new();
    let out = fx
        .sendrook()
        .env("SENDROOK_SECRETS_PASSPHRASE", "wrong")
        .args(["load", &fx.path(ECHO), "--env", "Local"])
        .args(SHORT)
        .output()
        .unwrap();
    exits(&out, 2);
    assert!(
        stderr(&out).lines().any(|l| l.starts_with("error[")),
        "{}",
        output(&out)
    );
    assert_eq!(fx.server.count(), 0);
}

#[cfg(unix)]
#[test]
fn ac17_e_sigint_exits_130_quickly() {
    let fx = LoadFx::new();
    let slow = fx.path(SLOW);
    let (out, took) = fx.interrupted(
        &["load", &slow, "--env", "Local", "--duration", "30s"],
        "/slow",
        1,
    );
    exits(&out, 130);
    assert!(took.as_secs_f64() < 2.0, "{took:?}");

    let fx = LoadFx::new();
    let a404 = fx.path(ASSERT404);
    let (out, took) = fx.interrupted(
        &[
            "load",
            &a404,
            "--env",
            "Local",
            "--duration",
            "30s",
            "--rps",
            "5",
            "--max-error-rate",
            "1%",
        ],
        "/status/404",
        2,
    );
    exits(&out, 130);
    assert!(took.as_secs_f64() < 2.0, "{took:?}");
}

#[test]
fn ac15_d_cli_thresholds() {
    let fx = LoadFx::new();
    let out = fx.load(
        ASSERT404,
        &["--max-error-rate", "1%", "--duration", "1s", "--rps", "5"],
    );
    exits(&out, 1);
    let out = fx.load(
        OK,
        &[
            "--max-error-rate",
            "1",
            "--max-p95",
            "5s",
            "--duration",
            "1s",
            "--rps",
            "5",
        ],
    );
    exits(&out, 0);
    let before = fx.server.count();
    let out = fx.load(OK, &["--max-error-rate", "abc"]);
    exits(&out, 2);
    assert!(
        has_error(&out, "load.threshold_invalid"),
        "{}",
        output(&out)
    );
    assert_eq!(fx.server.count(), before);
}

// ---------------------------------------------------------------- AC-18

#[test]
fn ac18_a_format_json_is_one_document() {
    let fx = LoadFx::new();
    let out = fx.cli(&[
        "load",
        &fx.path(OK),
        "--env",
        "Remote",
        "--duration",
        "1s",
        "--rps",
        "2",
        "--format",
        "json",
    ]);
    exits(&out, 0);
    let doc = json_out(&out);
    assert!(doc.is_object());
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert!(ticks(&stdout(&out)).is_empty());
    assert!(
        stderr(&out).contains("[load.remote_target]"),
        "{}",
        output(&out)
    );
}

#[test]
fn ac18_b_reporter_json_html_default_paths() {
    let fx = LoadFx::new();
    let out = fx.load(
        OK,
        &["--reporter", "json,html", "--duration", "1s", "--rps", "5"],
    );
    exits(&out, 0);
    let dir = fx.cwd.path().join("sendrook-reports");
    let names = files_in(&dir);
    assert_eq!(names.len(), 2, "{names:?}");
    let json = names
        .iter()
        .find(|n| stamped(n, "ok-load", "json"))
        .unwrap_or_else(|| panic!("{names:?}"));
    let html = names
        .iter()
        .find(|n| stamped(n, "ok-load", "html"))
        .unwrap_or_else(|| panic!("{names:?}"));
    let doc: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join(json)).unwrap()).unwrap();
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert!(
        fs::read_to_string(dir.join(html))
            .unwrap()
            .starts_with("<!doctype html>")
    );
}

#[test]
fn ac18_c_export_paths() {
    let fx = LoadFx::new();
    let out = fx.load(
        OK,
        &[
            "--reporter-json-export",
            "a/b.json",
            "--reporter-html-export",
            "c.html",
            "--duration",
            "1s",
            "--rps",
            "5",
        ],
    );
    exits(&out, 0);
    let json = fs::read_to_string(fx.cwd.path().join("a/b.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert!(
        fs::read_to_string(fx.cwd.path().join("c.html"))
            .unwrap()
            .starts_with("<!doctype html>")
    );
}

#[test]
fn ac18_d_reporter_junit_is_a_usage_error() {
    let fx = LoadFx::new();
    let out = fx.load(
        OK,
        &["--reporter", "junit", "--duration", "1s", "--rps", "5"],
    );
    exits(&out, 2);
    assert!(
        files_in(fx.cwd.path()).is_empty(),
        "{:?}",
        files_in(fx.cwd.path())
    );
    assert_eq!(fx.server.count(), 0);
}

#[test]
fn ac18_e_unwritable_export_is_cli_io() {
    let fx = LoadFx::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("x.html");
    let out = fx.load(
        OK,
        &[
            "--reporter-html-export",
            &target.to_string_lossy(),
            "--duration",
            "1s",
            "--rps",
            "5",
        ],
    );
    exits(&out, 2);
    assert!(has_error(&out, "cli.io"), "{}", output(&out));
}
