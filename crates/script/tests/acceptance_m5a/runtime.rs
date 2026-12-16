//! The script runtime: crate layering (AC-04.a, AC-04.b), isolation and the pool
//! (AC-04.c, AC-04.d), limits, cancellation and the sandbox (AC-05).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_script::{Limits, Pool};

use crate::support::*;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

/// Package names printed by `cargo tree <args> --prefix none` (offline).
fn tree(args: &[&str]) -> Vec<String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .current_dir(workspace_root())
        .arg("tree")
        .args(args)
        .args(["-e", "normal", "--prefix", "none", "--offline"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

#[test]
fn ac04_a_script_crate_depends_only_on_model_and_only_engine_depends_on_it() {
    let deps = tree(&["-p", "sendrook-script"]);
    let ours: Vec<&String> = deps
        .iter()
        .filter(|d| d.starts_with("sendrook-") && *d != "sendrook-script")
        .collect();
    assert!(
        ours.iter().all(|d| *d == "sendrook-model"),
        "sendrook-* deps of sendrook-script: {ours:?}"
    );
    assert!(
        !deps.iter().any(|d| d == "tokio"),
        "tokio reached: {deps:?}"
    );

    let dependents = tree(&["-i", "sendrook-script", "--depth", "1"]);
    let direct: Vec<&String> = dependents
        .iter()
        .filter(|d| d.starts_with("sendrook-") && *d != "sendrook-script")
        .collect();
    assert_eq!(direct, ["sendrook-ai", "sendrook-engine"], "{dependents:?}");
}

#[test]
fn ac04_b_rquickjs_is_a_workspace_dependency_without_parallel() {
    let manifest = std::fs::read_to_string(workspace_root().join("Cargo.toml")).unwrap();
    let section = manifest
        .split("[workspace.dependencies]")
        .nth(1)
        .expect("no [workspace.dependencies]");
    let section = section.split("\n[").next().unwrap();
    let line = section
        .lines()
        .find(|l| l.trim_start().starts_with("rquickjs"))
        .expect("rquickjs not in [workspace.dependencies]");
    assert!(!line.contains("parallel"), "{line}");
}

#[test]
fn ac04_c_jobs_do_not_share_globals() {
    clean(&run(&pre_job(&["globalThis.x = 1;"])));
    let o = run(&pre_job(&["console.log(typeof x);"]));
    clean(&o);
    assert_eq!(logs(&o), ["undefined"]);
}

#[test]
fn ac04_d_pool_runs_at_most_its_thread_count() {
    let pool = Pool::new(4);
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let started = Instant::now();
    for _ in 0..8 {
        let (running, peak, tx) = (running.clone(), peak.clone(), tx.clone());
        pool.execute(Box::new(move || {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            let o = run(&pre_job(&[
                "const end = Date.now() + 300; while (Date.now() < end) {}",
            ]));
            running.fetch_sub(1, Ordering::SeqCst);
            tx.send(o.error.is_none()).unwrap();
        }));
    }
    let done: Vec<bool> = (0..8)
        .map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap())
        .collect();
    assert!(done.iter().all(|ok| *ok));
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(peak.load(Ordering::SeqCst), 4);
}

#[test]
fn ac05_a_loop_times_out_not_before_the_limit() {
    let started = Instant::now();
    let o = run_with(
        &pre_job(&[LOOP_PRE]),
        &Limits {
            timeout_ms: 300,
            ..Limits::default()
        },
    );
    let took = started.elapsed();
    assert_eq!(o.error.as_ref().map(|e| e.code), Some("script.timeout"));
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn ac05_b_memory_hog_fails_and_the_next_job_runs() {
    let o = run(&pre_job(&[HOG_PRE]));
    assert_eq!(o.error.as_ref().map(|e| e.code), Some("script.memory"));
    let next = run(&pre_job(&["console.log(\"alive\");"]));
    clean(&next);
    assert_eq!(logs(&next), ["alive"]);
}

#[test]
fn ac05_c_cancel_flag_stops_the_job_quickly() {
    let flag = Arc::new(AtomicBool::new(false));
    let set_at = Arc::new(std::sync::Mutex::new(None::<Instant>));
    {
        let (flag, set_at) = (flag.clone(), set_at.clone());
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            *set_at.lock().unwrap() = Some(Instant::now());
            flag.store(true, Ordering::SeqCst);
        });
    }
    let cancelled = || flag.load(Ordering::SeqCst);
    let o = sendrook_script::run(
        &pre_job(&[LOOP_PRE]),
        &mut Recorder::new(),
        &Limits::default(),
        &cancelled,
    );
    let returned = Instant::now();
    assert_eq!(o.error.as_ref().map(|e| e.code), Some("script.cancelled"));
    let set = set_at.lock().unwrap().expect("flag never set");
    assert!(returned.duration_since(set) < Duration::from_secs(2));
}

#[test]
fn ac05_d_no_require_fetch_process_or_modules() {
    let o = run(&pre_job(&[
        "console.log(typeof require, typeof fetch, typeof XMLHttpRequest, typeof process, typeof std, typeof os);",
    ]));
    clean(&o);
    assert_eq!(
        logs(&o),
        ["undefined undefined undefined undefined undefined undefined"]
    );
    let o = run(&pre_job(&[
        "import(\"os\").then(() => console.log(\"loaded\"), () => console.log(\"rejected\"));",
    ]));
    assert!(!logs(&o).contains(&"loaded".to_string()), "{:?}", o.logs);
    assert!(
        o.error.is_some() || logs(&o).contains(&"rejected".to_string()),
        "import(\"os\") neither threw nor rejected: {:?}",
        o.logs
    );
}

#[test]
fn ac05_e_host_wait_is_not_counted_in_the_deadline() {
    let mut host = Recorder::new();
    host.delay = Duration::from_millis(1500);
    let o = sendrook_script::run(
        &pre_job(&[
            "pm.sendRequest(\"http://127.0.0.1:9/slow\", (err, res) => console.log(res.code));",
        ]),
        &mut host,
        &Limits {
            timeout_ms: 1000,
            ..Limits::default()
        },
        &never,
    );
    clean(&o);
    assert_eq!(logs(&o), ["200"]);
}

#[test]
fn ac05_f_default_limits() {
    let l = Limits::default();
    assert_eq!((l.timeout_ms, l.memory_bytes), (5000, 67_108_864));
}

#[test]
fn ac05_g_stack_overflow_is_a_script_error() {
    let o = run(&pre_job(&["function f() { return f(); } f();"]));
    let e = o.error.as_ref().expect("no error");
    assert_eq!(e.code, "script.error");
    assert!(!e.message.is_empty());
    let next = run(&pre_job(&["console.log(\"alive\");"]));
    clean(&next);
    assert_eq!(logs(&next), ["alive"]);
}
