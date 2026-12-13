//! The self-test workspace `action/selftest/` run against a local `/health`, and the
//! `action` job of `.github/workflows/ci.yml` that runs the action on it.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::thread;

use serde_json::Value;

use super::{root, run_of, text, uses_of, yaml};
use crate::support::{copy_tree, stderr, stdout};

const CI_BASE: &str = "http://127.0.0.1:8787";

/// A local server answering `GET /health` with 200 `{"ok":true}` (404 otherwise);
/// returns its base URL.
fn health_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).ok();
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let (status, body) = if first.starts_with("GET /health ") {
                ("200 OK", r#"{"ok":true}"#)
            } else {
                ("404 Not Found", "")
            };
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).ok();
        }
    });
    base
}

/// Replaces `CI_BASE` with `base` in every file under `dir`; returns how many changed.
fn rebase(dir: &Path, base: &str) -> usize {
    let mut changed = 0;
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            changed += rebase(&path, base);
        } else if let Ok(s) = fs::read_to_string(&path)
            && s.contains(CI_BASE)
        {
            fs::write(&path, s.replace(CI_BASE, base)).unwrap();
            changed += 1;
        }
    }
    changed
}

#[test]
fn ac27_d_selftest_workspace_passes_one_assertion() {
    let (tmp, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let ws = tmp.path().join("selftest");
    copy_tree(&root().join("action/selftest"), &ws);
    assert!(
        rebase(&ws, &health_server()) > 0,
        "no {CI_BASE} in the workspace"
    );
    let h = home.path();
    let out = Command::new(env!("CARGO_BIN_EXE_sendrook"))
        .env_remove("LANG")
        .env_remove("LC_ALL")
        .env("SENDROOK_SECRET_STORE", "none")
        .env("HOME", h)
        .env("XDG_DATA_HOME", h.join("data"))
        .env("XDG_CONFIG_HOME", h.join("config"))
        .env("APPDATA", h.join("appdata"))
        .env("LOCALAPPDATA", h.join("localappdata"))
        .env("SENDROOK_DATA_DIR", h.join("sendrook-data"))
        .current_dir(tmp.path())
        .arg("run")
        .arg(&ws)
        .args(["--env", "ci"])
        .output()
        .unwrap();
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\nstderr: {}",
        stderr(&out)
    );
    let tests: Vec<&str> = text.lines().filter(|l| l.starts_with("[test] ")).collect();
    assert_eq!(tests.len(), 1, "{text}");
    assert!(tests[0].starts_with("[test] pass "), "{text}");
}

#[test]
fn ac27_e_ci_action_job_runs_the_action_on_selftest() {
    let ci = yaml(".github/workflows/ci.yml");
    let job = &ci["jobs"]["action"];
    assert_eq!(job["runs-on"], "ubuntu-latest");
    let steps: Vec<Value> = job["steps"].as_array().expect("jobs.action.steps").clone();
    let server = steps
        .iter()
        .position(|s| {
            ["127.0.0.1", "8787", "health"]
                .iter()
                .all(|w| run_of(s).contains(w))
        })
        .expect("no step serving /health on 127.0.0.1:8787");
    let at = steps
        .iter()
        .position(|s| uses_of(s) == "./")
        .expect("no `uses: ./` step");
    assert!(server < at);
    let action = &steps[at];
    let id = text(&action["id"]);
    assert!(!id.is_empty(), "the `uses: ./` step has no id");
    assert_eq!(text(&action["with"]["path"]), "action/selftest");
    assert_eq!(text(&action["with"]["env"]), "ci");
    let wants = [
        format!("steps.{id}.outputs.exit-code"),
        format!("steps.{id}.outputs.report-dir"),
        "report.html".to_string(),
    ];
    assert!(
        steps[at + 1..]
            .iter()
            .any(|s| wants.iter().all(|w| s.to_string().contains(w))),
        "no step checking exit-code and report.html"
    );
}
