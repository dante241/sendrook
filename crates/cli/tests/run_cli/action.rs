//! The GitHub Action: `action.yml` read as JSON values (here), `action/summary.sh` run on
//! a hand-built `shop` report (`summary`), the self-test workspace against a local
//! `/health` and the `action` job of `ci.yml` (`selftest`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

mod selftest;
#[cfg(unix)]
mod summary;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn yaml(rel: &str) -> Value {
    let text = fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_saphyr::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn steps(doc: &Value) -> Vec<Value> {
    doc["runs"]["steps"].as_array().expect("runs.steps").clone()
}

pub fn run_of(step: &Value) -> &str {
    step["run"].as_str().unwrap_or("")
}

pub fn uses_of(step: &Value) -> &str {
    step["uses"].as_str().unwrap_or("")
}

/// A scalar as text (`false` and `"false"` alike); `${{ … }}` unwrapped.
pub fn text(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    };
    let t = s.trim();
    t.strip_prefix("${{")
        .and_then(|r| r.strip_suffix("}}"))
        .unwrap_or(t)
        .trim()
        .to_string()
}

fn pos(steps: &[Value], what: &str, pred: impl Fn(&Value) -> bool) -> usize {
    steps
        .iter()
        .position(pred)
        .unwrap_or_else(|| panic!("no {what} step"))
}

fn sorted_keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().expect("map").keys().cloned().collect();
    k.sort();
    k
}

/// Indexes of the toolchain, install, run, summary, upload and exit steps.
fn order(steps: &[Value]) -> [usize; 6] {
    [
        pos(steps, "toolchain", |s| {
            uses_of(s).starts_with("dtolnay/rust-toolchain@")
        }),
        pos(steps, "install", |s| {
            run_of(s).contains(r#"cargo install --locked --path "$GITHUB_ACTION_PATH/crates/cli""#)
        }),
        pos(steps, "run", |s| s["id"] == "run"),
        pos(steps, "summary", |s| {
            run_of(s).contains("action/summary.sh")
        }),
        pos(steps, "upload", |s| {
            uses_of(s).starts_with("actions/upload-artifact@")
        }),
        steps.len() - 1,
    ]
}

fn run_step(steps: &[Value]) -> Value {
    steps[pos(steps, "run", |s| s["id"] == "run")].clone()
}

#[test]
fn ac26_a_composite_with_name_and_description() {
    let doc = yaml("action.yml");
    assert_eq!(doc["runs"]["using"], "composite");
    assert!(!text(&doc["name"]).is_empty() && !text(&doc["description"]).is_empty());
}

#[test]
fn ac26_b_inputs_outputs_and_run_step() {
    let doc = yaml("action.yml");
    let inputs = &doc["inputs"];
    let want = [
        "args",
        "artifact-name",
        "env",
        "path",
        "sendrook-path",
        "trust",
        "working-directory",
    ];
    assert_eq!(sorted_keys(inputs), want);
    assert_eq!(text(&inputs["path"]["required"]), "true");
    assert_eq!(text(&inputs["trust"]["default"]), "false");
    assert_eq!(text(&inputs["working-directory"]["default"]), ".");
    assert_eq!(
        text(&inputs["artifact-name"]["default"]),
        "sendrook-reports"
    );
    let outputs = &doc["outputs"];
    assert_eq!(sorted_keys(outputs), ["exit-code", "report-dir"]);
    for k in ["exit-code", "report-dir"] {
        assert_eq!(text(&outputs[k]["value"]), format!("steps.run.outputs.{k}"));
    }
    run_step(&steps(&doc));
}

#[test]
fn ac26_c_step_order_install_gate_and_no_cache() {
    let steps = steps(&yaml("action.yml"));
    let idx = order(&steps);
    assert!(idx.windows(2).all(|w| w[0] < w[1]), "order {idx:?}");
    for i in &idx[..2] {
        assert_eq!(text(&steps[*i]["if"]), "inputs.sendrook-path == ''");
    }
    let cache = |s: &Value| {
        let u = uses_of(s);
        u.starts_with("Swatinem/rust-cache@") || u.starts_with("actions/cache@")
    };
    assert!(!steps.iter().any(cache));
    let exit = &steps[idx[5]];
    assert!(run_of(exit).contains("exit"));
    assert!(exit.to_string().contains("steps.run.outputs.exit-code"));
}

#[test]
fn ac26_d_run_step_reports_outputs_and_survives_failure() {
    let step = run_step(&steps(&yaml("action.yml")));
    let run = run_of(&step);
    for s in [
        "--reporter junit,json,html",
        "--reporter-junit-export",
        "--reporter-json-export",
        "--reporter-html-export",
        "sendrook-reports",
        "junit.xml",
        "report.json",
        "report.html",
        "exit-code=",
        "report-dir=",
        "$GITHUB_OUTPUT",
    ] {
        assert!(run.contains(s), "run step lacks {s}: {run}");
    }
    assert!(
        run.contains("set +e") || run.contains("|| code=$?"),
        "{run}"
    );
}

#[test]
fn ac26_e_summary_and_upload_always_run() {
    let steps = steps(&yaml("action.yml"));
    let idx = order(&steps);
    let (summary, upload) = (&steps[idx[3]], &steps[idx[4]]);
    assert!(text(&summary["if"]).contains("always()"));
    assert!(text(&upload["if"]).contains("always()"));
    assert_eq!(uses_of(upload), "actions/upload-artifact@v4");
    assert_eq!(text(&upload["with"]["name"]), "inputs.artifact-name");
    let path = text(&upload["with"]["path"]);
    assert!(path.contains("steps.run.outputs.report-dir") || path.contains("sendrook-reports"));
}

#[test]
fn ac26_f_run_steps_use_bash_and_no_inline_inputs() {
    for step in steps(&yaml("action.yml"))
        .iter()
        .filter(|s| !run_of(s).is_empty())
    {
        let run = run_of(step);
        assert_eq!(step["shell"], "bash", "{run}");
        for bad in ["${{ inputs.", "${{ github.event", "eval"] {
            assert!(!run.contains(bad), "run contains {bad}: {run}");
        }
    }
}

#[test]
fn ac26_g_trust_and_sendrook_path_via_env() {
    let step = run_step(&steps(&yaml("action.yml")));
    assert!(run_of(&step).contains("--trust"));
    let env = step["env"].to_string();
    assert!(
        env.contains("inputs.trust") && env.contains("inputs.sendrook-path"),
        "{env}"
    );
}
