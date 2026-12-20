//! Script runtime: fresh context per run, pool concurrency, console logs.
//!
//! Clause map:
//! - AC-04.c: a global set by one run is gone in the next (`typeof x` = "undefined")
//! - AC-04.d: `Pool::new(4)` + 8 jobs of ~300 ms → peak concurrency (atomic counter) = 4, all done < 3 s
//! - AC-09.d: `console.log/info/warn/error` → level log/info/warn/error; args joined by a space,
//!   strings raw, other values JSON (`String(v)` when JSON fails)
//! - AC-18.b: > 500 log lines → keep 500, each line ≤ 4 KiB, warning `script.logs_truncated`
//!   with a non-empty `location` and `limit` = "500"
//! - Contract: a throw stops the job with `script.error`, `owner`, 1-based `line`, `message` = `String(err)`

use crate::script_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use script_support::{OWNER, run_code, texts};
use sendrook_model::ConsoleLevel;
use sendrook_script::Pool;

#[test]
fn ac04_c_a_global_from_one_run_is_gone_in_the_next() {
    let first = run_code("globalThis.x = 1;");
    assert_eq!(first.error, None);
    let second = run_code("console.log(typeof x);");
    assert_eq!(second.error, None);
    assert_eq!(texts(&second), vec!["undefined".to_owned()]);
}

#[test]
fn ac04_d_pool_of_four_runs_four_jobs_at_once_and_never_more() {
    let pool = Pool::new(4);
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (done, finished) = channel();
    let started = Instant::now();
    for _ in 0..8 {
        let (running, peak, done) = (Arc::clone(&running), Arc::clone(&peak), done.clone());
        pool.execute(Box::new(move || {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let outcome = run_code("const t = Date.now(); while (Date.now() - t < 300) {}");
            running.fetch_sub(1, Ordering::SeqCst);
            let _ = done.send(outcome.error);
        }));
    }
    for _ in 0..8 {
        let error = finished
            .recv_timeout(Duration::from_secs(10))
            .expect("job finished");
        assert_eq!(error, None);
    }
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(peak.load(Ordering::SeqCst), 4);
}

#[test]
fn ac09_d_console_levels_and_argument_formatting() {
    let outcome = run_code(
        r#"console.log("a", 1, {k: "v"}, [1, 2], true);
console.info("info line");
console.warn("warn line");
console.error("error line");"#,
    );
    assert_eq!(outcome.error, None);
    let lines: Vec<(ConsoleLevel, &str)> = outcome
        .logs
        .iter()
        .map(|l| (l.level, l.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        vec![
            (ConsoleLevel::Log, r#"a 1 {"k":"v"} [1,2] true"#),
            (ConsoleLevel::Info, "info line"),
            (ConsoleLevel::Warn, "warn line"),
            (ConsoleLevel::Error, "error line"),
        ]
    );
}

#[test]
fn ac09_d_a_value_json_cannot_encode_logs_as_string() {
    let outcome = run_code("const o = {}; o.self = o; console.log(o);");
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["[object Object]".to_owned()]);
}

#[test]
fn ac18_b_more_than_500_lines_keeps_500_and_warns() {
    let outcome = run_code(r#"for (let i = 0; i < 600; i++) console.log("line " + i);"#);
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs.len(), 500);
    assert_eq!(outcome.logs[0].text, "line 0");
    assert_eq!(outcome.logs[499].text, "line 499");
    let warning = outcome
        .warnings
        .iter()
        .find(|w| w.code == "script.logs_truncated")
        .expect("script.logs_truncated warning");
    assert!(
        warning.args.get("location").is_some_and(|l| !l.is_empty()),
        "{warning:?}"
    );
    assert_eq!(warning.args.get("limit").map(String::as_str), Some("500"));
}

#[test]
fn ac18_b_a_long_line_is_cut_to_4_kib() {
    let outcome = run_code(r#"console.log("x".repeat(10000));"#);
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs.len(), 1);
    let text = &outcome.logs[0].text;
    assert!(text.starts_with("xxxx"), "{text}");
    assert!(text.len() <= 4096, "{} bytes", text.len());
}

#[test]
fn a_throw_stops_the_job_with_owner_line_and_message() {
    let outcome =
        run_code("console.log(\"before\");\nthrow new Error(\"boom\");\nconsole.log(\"after\");");
    assert_eq!(texts(&outcome), vec!["before".to_owned()]);
    let error = outcome.error.expect("script error");
    assert_eq!(error.code, "script.error");
    assert_eq!(error.owner, OWNER);
    assert_eq!(error.line, Some(2));
    assert_eq!(error.message, "Error: boom");
}
