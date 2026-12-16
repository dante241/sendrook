//! The GitHub Action: `action.yml` (AC-26.a-g), `action/summary.sh` (AC-27.a-c), the
//! self-test workspace (AC-27.d) and the `action` job of `ci.yml` (AC-27.e). AC-27.f needs
//! a GitHub-hosted runner and is checked by hand.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::support::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn yaml(rel: &str) -> Value {
    let text = fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_saphyr::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn action() -> Value {
    yaml("action.yml")
}

fn steps(doc: &Value) -> Vec<Value> {
    doc["runs"]["steps"].as_array().expect("runs.steps").clone()
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// `if:` of a step without `${{ }}` and surrounding spaces.
fn condition(step: &Value) -> String {
    s(&step["if"])
        .trim()
        .trim_start_matches("${{")
        .trim_end_matches("}}")
        .trim()
        .to_string()
}

fn position(steps: &[Value], what: &str, f: impl Fn(&Value) -> bool) -> usize {
    steps
        .iter()
        .position(f)
        .unwrap_or_else(|| panic!("no {what} step"))
}

fn uses(step: &Value, prefix: &str) -> bool {
    s(&step["uses"]).starts_with(prefix)
}

fn runs(step: &Value, needle: &str) -> bool {
    s(&step["run"]).contains(needle)
}

fn run_step(doc: &Value) -> Value {
    steps(doc)
        .into_iter()
        .find(|st| st["id"] == "run")
        .expect("no step with id: run")
}

// ---------------------------------------------------------------- AC-26

#[test]
fn ac26_a_composite_action() {
    let doc = action();
    assert_eq!(doc["runs"]["using"], "composite");
    assert!(!s(&doc["name"]).is_empty());
    assert!(!s(&doc["description"]).is_empty());
}

#[test]
fn ac26_b_inputs_and_outputs() {
    let doc = action();
    let inputs = doc["inputs"].as_object().expect("inputs");
    let mut keys: Vec<&str> = inputs.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "args",
            "artifact-name",
            "env",
            "path",
            "sendrook-path",
            "trust",
            "working-directory"
        ]
    );
    let required = |k: &str| inputs[k]["required"] == Value::Bool(true);
    assert!(required("path"));
    assert_eq!(s(&inputs["trust"]["default"]), "false");
    assert_eq!(s(&inputs["working-directory"]["default"]), ".");
    assert_eq!(s(&inputs["artifact-name"]["default"]), "sendrook-reports");

    let outputs = doc["outputs"].as_object().expect("outputs");
    let mut keys: Vec<&str> = outputs.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["exit-code", "report-dir"]);
    for k in keys {
        assert_eq!(
            s(&outputs[k]["value"]).replace(' ', ""),
            format!("${{{{steps.run.outputs.{k}}}}}")
        );
    }
    run_step(&doc);
}

#[test]
fn ac26_c_step_order_without_cache() {
    let steps = steps(&action());
    let toolchain = position(&steps, "toolchain", |st| {
        uses(st, "dtolnay/rust-toolchain@stable")
    });
    let install = position(&steps, "install", |st| {
        runs(
            st,
            r#"cargo install --locked --path "$GITHUB_ACTION_PATH/crates/cli""#,
        )
    });
    let run = position(&steps, "run", |st| st["id"] == "run");
    let summary = position(&steps, "summary", |st| runs(st, "summary.sh"));
    let upload = position(&steps, "upload", |st| uses(st, "actions/upload-artifact@"));
    let exit = position(&steps, "exit", |st| {
        runs(st, "exit") && !runs(st, "summary.sh") && st["id"] != "run"
    });
    let order = [toolchain, install, run, summary, upload, exit];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    for i in [toolchain, install] {
        assert_eq!(
            condition(&steps[i]).replace('"', "'"),
            "inputs.sendrook-path == ''"
        );
    }
    for st in &steps {
        let u = s(&st["uses"]);
        assert!(
            !u.contains("rust-cache") && !u.starts_with("actions/cache"),
            "{u}"
        );
    }
}

#[test]
fn ac26_d_run_step_reports_and_outputs() {
    let step = run_step(&action());
    let script = s(&step["run"]);
    for needle in [
        "--reporter junit,json,html",
        "--reporter-junit-export",
        "--reporter-json-export",
        "--reporter-html-export",
        "exit-code=",
        "report-dir=",
        "$GITHUB_OUTPUT",
    ] {
        assert!(
            script.contains(needle),
            "run step lacks {needle}:\n{script}"
        );
    }
    assert!(
        script.contains("set +e") || script.contains("|| code=$?"),
        "the step stops on a failed run before writing its outputs:\n{script}"
    );
}

#[test]
fn ac26_e_summary_and_upload_always_run() {
    let steps = steps(&action());
    let summary = &steps[position(&steps, "summary", |st| runs(st, "summary.sh"))];
    let upload = &steps[position(&steps, "upload", |st| uses(st, "actions/upload-artifact@"))];
    for st in [summary, upload] {
        assert!(condition(st).contains("always()"), "{st}");
    }
    assert_eq!(s(&upload["uses"]), "actions/upload-artifact@v4");
    assert_eq!(
        s(&upload["with"]["name"]).replace(' ', ""),
        "${{inputs.artifact-name}}"
    );
    let path = s(&upload["with"]["path"]);
    assert!(
        path.contains("sendrook-reports") || path.contains("steps.run.outputs.report-dir"),
        "{path}"
    );
}

#[test]
fn ac26_f_scripts_take_inputs_through_env() {
    for st in steps(&action()) {
        if st["run"].is_null() {
            continue;
        }
        assert_eq!(st["shell"], "bash", "{st}");
        let script = s(&st["run"]).replace("${{ ", "${{");
        for bad in ["${{inputs.", "${{github.event"] {
            assert!(!script.contains(bad), "{bad} in {script}");
        }
        assert!(
            !script
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == "eval"),
            "eval in {script}"
        );
    }
}

#[test]
fn ac26_g_trust_and_sendrook_path() {
    let step = run_step(&action());
    let script = s(&step["run"]);
    assert!(script.contains("--trust"), "{script}");
    let env: Vec<String> = step["env"]
        .as_object()
        .expect("run step env")
        .values()
        .map(|v| s(v).replace(' ', ""))
        .collect();
    for input in ["inputs.trust", "inputs.sendrook-path"] {
        assert!(
            env.iter().any(|v| v.contains(input)),
            "{input} not in {env:?}"
        );
    }
}

// ---------------------------------------------------------------- AC-27

#[cfg(unix)]
mod summary {
    use std::fs;
    use std::path::Path;
    use std::process::{Command, Output};

    use sendrook_model::Diagnostic;
    use sendrook_report as report;

    use super::repo;
    use crate::m6a::reports::shop;

    /// `bash action/summary.sh <file>` with `GITHUB_STEP_SUMMARY` = `summary` (unset when
    /// `None`).
    fn summary_sh(file: &Path, summary: Option<&Path>) -> Output {
        let mut cmd = Command::new("bash");
        cmd.arg(repo().join("action/summary.sh")).arg(file);
        match summary {
            Some(p) => cmd.env("GITHUB_STEP_SUMMARY", p),
            None => cmd.env_remove("GITHUB_STEP_SUMMARY"),
        };
        cmd.output().unwrap()
    }

    /// Runs `summary.sh` on `json` and returns the summary file.
    fn summarize(json: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("report.json");
        fs::write(&file, json).unwrap();
        let out_file = dir.path().join("summary.md");
        let out = summary_sh(&file, Some(&out_file));
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        fs::read_to_string(out_file).unwrap()
    }

    fn cells(line: &str) -> Vec<String> {
        line.trim()
            .trim_matches('|')
            .split(" | ")
            .map(|c| c.trim().to_string())
            .collect()
    }

    #[test]
    fn ac27_a_title_and_totals_row() {
        let text = summarize(&report::run_json(&shop()).to_string());
        assert!(
            text.lines().any(|l| l == "## Sendrook run: Shop API"),
            "{text}"
        );
        let row = text
            .lines()
            .find(|l| l.starts_with('|') && cells(l).first().is_some_and(|c| c == "6"))
            .unwrap_or_else(|| panic!("no totals row:\n{text}"));
        let row = cells(row);
        assert_eq!(row.len(), 7, "{row:?}");
        assert_eq!(&row[..6], ["6", "2", "2", "2", "2", "2"]);
        assert!(!row[6].is_empty());
        let header = text
            .lines()
            .find(|l| l.starts_with("| Requests"))
            .expect("no header row");
        assert_eq!(
            cells(header),
            [
                "Requests",
                "Passed",
                "Failed",
                "Errors",
                "Tests passed",
                "Tests failed",
                "Duration"
            ]
        );
    }

    #[test]
    fn ac27_b_failed_items_in_order_with_escaped_pipes() {
        let text = summarize(&report::run_json(&shop()).to_string());
        let failed: Vec<&str> = text
            .lines()
            .skip_while(|l| *l != "### Failed")
            .skip(1)
            .filter(|l| l.starts_with("- "))
            .collect();
        let bad = "- Bad <b>&\"'x: Status == 200";
        let down = "- Down: http.connect";
        assert_eq!(failed, [bad, down, bad, down], "{text}");

        let mut r = shop();
        r.iterations[0].items[2].name = "A|B".into();
        let text = summarize(&report::run_json(&r).to_string());
        assert!(text.contains("- A\\|B: http.connect"), "{text}");
    }

    #[test]
    fn ac27_c_missing_report_error_and_stdout() {
        let dir = tempfile::tempdir().unwrap();
        let out_file = dir.path().join("summary.md");
        for (name, body) in [("missing.json", None), ("broken.json", Some("{not json"))] {
            let file = dir.path().join(name);
            if let Some(b) = body {
                fs::write(&file, b).unwrap();
            }
            let out = summary_sh(&file, Some(&out_file));
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            let text = fs::read_to_string(&out_file).unwrap();
            let line = format!("> Sendrook: no report ({})", file.display());
            assert!(text.lines().any(|l| l == line), "{text}");
        }

        let mut r = shop();
        r.error = Some(Diagnostic::new("template.strict", "strict"));
        let text = summarize(&report::run_json(&r).to_string());
        assert!(
            text.lines().any(|l| l == "> Error: template.strict"),
            "{text}"
        );

        let file = dir.path().join("shop.json");
        fs::write(&file, report::run_json(&shop()).to_string()).unwrap();
        let out = summary_sh(&file, None);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("## Sendrook run: Shop API"), "{stdout}");
    }
}

#[test]
fn ac27_d_selftest_runs_against_a_local_health() {
    let fx = LoadFx::new();
    let copy = fx.tmp.path().join("selftest");
    copy_tree(&repo().join("action/selftest"), &copy);
    let mut patched = 0;
    for entry in fs::read_dir(copy.join("environments")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        if text.contains("http://127.0.0.1:8787") {
            fs::write(
                &path,
                text.replace("http://127.0.0.1:8787", &fx.server.base),
            )
            .unwrap();
            patched += 1;
        }
    }
    assert_eq!(patched, 1, "env ci with baseUrl http://127.0.0.1:8787");
    let report = fx.tmp.path().join("selftest.json");
    let out = fx.cli(&[
        "run",
        &copy.to_string_lossy(),
        "--env",
        "ci",
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    exits(&out, 0);
    let doc: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(doc["totals"]["tests"], 1, "{doc}");
    assert_eq!(doc["totals"]["tests_passed"], 1, "{doc}");
    assert_eq!(fx.server.count_path("/health"), 1);
}

#[test]
fn ac27_e_ci_action_job() {
    let ci = yaml(".github/workflows/ci.yml");
    let job = &ci["jobs"]["action"];
    assert_eq!(job["runs-on"], "ubuntu-latest");
    let steps = job["steps"].as_array().expect("action job steps");
    let server = position(steps, "server", |st| runs(st, "8787") && runs(st, "health"));
    let used = position(steps, "uses ./", |st| st["uses"] == "./");
    let step = &steps[used];
    let id = s(&step["id"]);
    assert!(!id.is_empty(), "the `uses: ./` step has no id");
    assert_eq!(step["with"]["path"], "action/selftest");
    assert_eq!(step["with"]["env"], "ci");
    assert!(server < used);
    let output = |name: &str| format!("steps.{id}.outputs.{name}");
    let text_of = |st: &Value| format!("{} {}", s(&st["run"]), st["env"]).replace(' ', "");
    let checks: Vec<String> = steps[used + 1..].iter().map(text_of).collect();
    assert!(
        checks
            .iter()
            .any(|t| t.contains(&output("exit-code")) || t.contains("exit-code")),
        "no check of exit-code"
    );
    assert!(
        checks.iter().any(|t| t.contains("report.html")
            && (t.contains(&output("report-dir")) || t.contains("report-dir"))),
        "no check of report.html in report-dir"
    );
}
