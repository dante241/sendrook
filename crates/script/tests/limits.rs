//! Script limits and sandbox: timeout, memory, cancel, system APIs, stack overflow.
//!
//! Clause map:
//! - AC-05.a: `Loop` with `timeout_ms = 300` → `script.timeout`, returns ≥ 300 ms and < 3 s
//! - AC-05.b: `Hog` → `script.memory`, the process lives and the next job runs
//! - AC-05.c: cancel flag set mid-run → `script.cancelled`, returns < 2 s after the flag
//! - AC-05.d: `typeof require/fetch/XMLHttpRequest/process/std/os` = "undefined"; `import("os")`
//!   never loads a module (sync throw or rejection both accepted) and the run ends cleanly
//! - AC-05.f: `Limits::default()` = `{timeout_ms: 5000, memory_bytes: 67108864}`
//! - AC-05.g: `function f() { return f(); } f();` → `script.error` with a non-empty message,
//!   the process lives and the next job runs
//! - AC-05.b (host side): test names and errors keep 4 KiB; past 10 000 tests and writes, or
//!   past `memory_bytes` of written text, the job ends `script.memory`, also when the script
//!   catches the error

use crate::script_support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use script_support::{NoHost, error_code, job, run_code, run_with, texts};
use sendrook_script::Limits;

const LOOP: &str = "while (true) {}";
const HOG: &str = r#"const a = []; while (true) a.push("x".repeat(1e6));"#;

fn next_job_runs() {
    let outcome = run_code(r#"console.log("still alive");"#);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["still alive".to_owned()]);
}

#[test]
fn ac05_a_loop_times_out_not_before_the_limit() {
    let limits = Limits {
        timeout_ms: 300,
        ..Limits::default()
    };
    let started = Instant::now();
    let outcome = run_with(LOOP, &limits);
    let took = started.elapsed();
    assert_eq!(error_code(&outcome), Some("script.timeout"));
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn ac05_b_hog_hits_the_memory_limit_and_the_next_job_runs() {
    let outcome = run_code(HOG);
    assert_eq!(error_code(&outcome), Some("script.memory"));
    next_job_runs();
}

#[test]
fn ac05_c_cancel_mid_run_stops_within_two_seconds() {
    let flag = Arc::new(AtomicBool::new(false));
    let setter = {
        let flag = Arc::clone(&flag);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::SeqCst);
            Instant::now()
        })
    };
    let limits = Limits {
        timeout_ms: 60_000,
        ..Limits::default()
    };
    let cancelled = || flag.load(Ordering::SeqCst);
    let outcome = sendrook_script::run(&job(LOOP), &mut NoHost, &limits, &cancelled);
    let returned = Instant::now();
    let flagged = setter.join().expect("setter thread");
    assert_eq!(error_code(&outcome), Some("script.cancelled"));
    assert!(returned >= flagged, "returned before the flag was set");
    assert!(
        returned - flagged < Duration::from_secs(2),
        "{:?}",
        returned - flagged
    );
}

#[test]
fn ac05_d_system_apis_are_absent() {
    let outcome = run_code(
        r#"console.log(typeof require, typeof fetch, typeof XMLHttpRequest, typeof process, typeof std, typeof os);
try {
  import("os").then(() => { globalThis.loaded = true; console.log("import loaded"); }, () => {});
} catch (e) {}
console.log(typeof loaded);"#,
    );
    assert_eq!(outcome.error, None);
    let lines = texts(&outcome);
    assert_eq!(
        lines.first().map(String::as_str),
        Some("undefined undefined undefined undefined undefined undefined")
    );
    assert_eq!(
        lines.get(1).map(String::as_str),
        Some("undefined"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l == "import loaded"), "{lines:?}");
}

#[test]
fn ac05_b_test_name_and_error_keep_4_kib() {
    let outcome =
        run_code(r#"pm.test("n".repeat(10000), () => { throw new Error("e".repeat(10000)); });"#);
    assert_eq!(outcome.error, None);
    let test = &outcome.tests[0];
    assert_eq!(test.name, "n".repeat(4096));
    let error = test.error.as_deref().expect("failed test");
    assert!(
        error.len() <= 4096 && error.ends_with("eee"),
        "{}",
        error.len()
    );
}

#[test]
fn ac05_b_too_many_tests_end_as_memory_even_when_caught() {
    let outcome = run_code(
        r#"const name = "x".repeat(5000);
try { for (;;) pm.test(name, () => {}); } catch (e) {}
for (;;) {}"#,
    );
    assert_eq!(error_code(&outcome), Some("script.memory"));
    assert_eq!(outcome.tests.len(), 10_000);
    assert!(outcome.tests.iter().all(|t| t.name.len() == 4096));
    next_job_runs();
}

#[test]
fn ac05_b_written_bytes_past_the_memory_limit_end_as_memory() {
    let limits = Limits {
        memory_bytes: 8 * 1024 * 1024,
        ..Limits::default()
    };
    let outcome = run_with(
        r#"const v = "x".repeat(100000); for (;;) pm.variables.set("k", v);"#,
        &limits,
    );
    assert_eq!(error_code(&outcome), Some("script.memory"));
    let written: usize = outcome
        .writes
        .iter()
        .map(|w| w.key.len() + w.value.as_ref().map_or(0, String::len))
        .sum();
    assert!(written <= limits.memory_bytes, "{written}");
    assert!(written > limits.memory_bytes - 200_000, "{written}");
}

#[test]
fn ac05_f_default_limits_are_five_seconds_and_64_mib() {
    assert_eq!(
        Limits::default(),
        Limits {
            timeout_ms: 5000,
            memory_bytes: 67_108_864,
        }
    );
}

#[test]
fn ac05_g_infinite_recursion_is_a_script_error_and_the_next_job_runs() {
    let outcome = run_code("function f() { return f(); } f();");
    let error = outcome.error.expect("script error");
    assert_eq!(error.code, "script.error");
    assert!(!error.message.is_empty());
    next_job_runs();
}
