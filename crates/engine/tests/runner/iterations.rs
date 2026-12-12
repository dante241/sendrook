//! Iterations and data rows of a run (Newman rules), and script writes carried from one
//! send to the next.
//!
//! Clause map:
//! - AC-03.a: `customers.csv`, no `iterations` → 2 iterations, `data_file`, `data_rows`
//! - AC-03.b: `/customers/acme` in iteration 0, `/customers/globex` in iteration 1, every
//!   request of iteration 0 first
//! - AC-03.c: `iterations[1] = {index: 1, data: {customer: globex, tier: silver}}`
//! - AC-03.d: `iterations = 3` → rows `acme`, `globex`, `globex`
//! - AC-03.e: `iterations = 1` → only `acme`
//! - AC-03.f: no data, `iterations = 3` → 3 iterations with empty data
//! - AC-03.g: no data, no `iterations` → 1 iteration, `data_file = null`, `data_rows = 0`
//! - AC-03.h: `iterations = 0` → `run.iterations_invalid {value: "0"}`, nothing sent
//! - AC-07.a/b: body of `Create order`: `seen`/`last` = `1`/`acme`, then `2`/`globex`
//! - AC-07.c: `Stats` warns `template.undefined` for `it`
//! - AC-07.d: no data → `last = anon`, `seen = 1`

use sendrook_model::{RunOptions, RunReport, RunTarget, Variables};
use serde_json::Value;

use crate::support::data_scope::hits_on;
use crate::support::run::*;

fn customers_of(report: &RunReport) -> Vec<&str> {
    report
        .iterations
        .iter()
        .map(|i| i.data.get("customer").map(String::as_str).unwrap_or(""))
        .collect()
}

/// Bodies the server got on `/echo` (one per `Create order`), in order.
fn echo_bodies(s: &Shop) -> Vec<Value> {
    hits_on(&s.server, "/echo")
        .iter()
        .map(|h| serde_json::from_slice(&h.body).unwrap())
        .collect()
}

#[tokio::test]
async fn ac03_a_data_rows_set_the_iteration_count() {
    let s = shop().await;
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), with_customers(None))
        .await;
    assert_eq!(report.iteration_count, 2);
    assert_eq!(report.iterations.len(), 2);
    assert_eq!(report.data_file.as_deref(), Some("customers.csv"));
    assert_eq!(report.data_rows, 2);
}

#[tokio::test]
async fn ac03_b_iterations_run_one_after_the_other() {
    let s = shop().await;
    s.report(RunTarget::Item(s.collection("Shop")), with_customers(None))
        .await;
    assert_eq!(
        s.server.paths(),
        [
            "/customers/acme",
            "/echo",
            "/plain",
            "/bin",
            "/customers/globex",
            "/echo",
            "/plain",
            "/bin",
        ]
    );
}

#[tokio::test]
async fn ac03_c_each_iteration_reports_its_index_and_row() {
    let s = shop().await;
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), with_customers(None))
        .await;
    let (first, second) = (&report.iterations[0], &report.iterations[1]);
    assert_eq!(first.index, 0);
    assert_eq!(
        first.data,
        row(&[("customer", "acme"), ("tier", "gold, plus")])
    );
    assert_eq!(second.index, 1);
    assert_eq!(
        second.data,
        row(&[("customer", "globex"), ("tier", "silver")])
    );
    assert_eq!(second.items.len(), 4);
}

#[tokio::test]
async fn ac03_d_more_iterations_than_rows_repeat_the_last_row() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_customers(Some(3)),
        )
        .await;
    assert_eq!(report.iteration_count, 3);
    assert_eq!(customers_of(&report), ["acme", "globex", "globex"]);
    assert_eq!(s.server.count_path("/customers/globex"), 2);
}

#[tokio::test]
async fn ac03_e_fewer_iterations_than_rows_take_the_first_rows() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_customers(Some(1)),
        )
        .await;
    assert_eq!(report.iteration_count, 1);
    assert_eq!(customers_of(&report), ["acme"]);
    assert_eq!(s.server.count_path("/customers/globex"), 0);
}

#[tokio::test]
async fn ac03_f_iterations_without_data_use_empty_rows() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(3),
        ..RunOptions::default()
    };
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    assert_eq!(report.iteration_count, 3);
    let got: Vec<(u32, Variables)> = report
        .iterations
        .iter()
        .map(|i| (i.index, i.data.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (0, Variables::new()),
            (1, Variables::new()),
            (2, Variables::new())
        ]
    );
    assert_eq!(s.server.count(), 12);
}

#[tokio::test]
async fn ac03_g_no_data_and_no_iterations_run_once() {
    let s = shop().await;
    let report = s.report_of(s.collection("Shop")).await;
    assert_eq!(report.iteration_count, 1);
    assert_eq!(report.iterations.len(), 1);
    assert!(report.iterations[0].data.is_empty());
    assert_eq!(report.data_file, None);
    assert_eq!(report.data_rows, 0);
}

#[tokio::test]
async fn ac03_h_zero_iterations_fail_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(0),
        ..RunOptions::default()
    };
    let (code, args) = early_err(s.run(RunTarget::Item(s.collection("Shop")), options).await);
    assert_eq!(code, "run.iterations_invalid");
    assert_eq!(args.get("value").map(String::as_str), Some("0"));
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac07_a_b_script_writes_carry_to_later_requests_and_iterations() {
    let s = shop().await;
    s.report(RunTarget::Item(s.collection("Shop")), with_customers(None))
        .await;
    let bodies = echo_bodies(&s);
    assert_eq!(bodies.len(), 2);
    assert_eq!(
        (&bodies[0]["seen"], &bodies[0]["last"]),
        (&Value::from("1"), &Value::from("acme"))
    );
    assert_eq!(
        (&bodies[1]["seen"], &bodies[1]["last"]),
        (&Value::from("2"), &Value::from("globex"))
    );
}

#[tokio::test]
async fn ac07_c_locals_do_not_reach_the_next_request() {
    let s = shop().await;
    let report = s.report_of(s.collection("Shop")).await;
    let stats = item(&report, 0, "Stats");
    assert!(
        stats.warnings.iter().any(|d| d.code == "template.undefined"
            && d.args.get("name").map(String::as_str) == Some("it")),
        "{:?}",
        stats.warnings
    );
}

#[tokio::test]
async fn ac07_d_without_data_the_environment_values_are_used() {
    let s = shop().await;
    s.report_of(s.collection("Shop")).await;
    let bodies = echo_bodies(&s);
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["last"], "anon");
    assert_eq!(bodies[0]["seen"], "1");
}
