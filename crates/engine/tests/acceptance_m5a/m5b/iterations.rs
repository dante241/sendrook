//! Iterations and data rows (AC-03.a–h) and script writes carried through a run
//! (AC-07.a–d).

use sendrook_model::{RunOptions, RunReport};

use super::support::*;

fn with_data(iterations: Option<u32>) -> RunOptions {
    RunOptions {
        iterations,
        data: Some(customers_csv()),
        ..RunOptions::default()
    }
}

fn customers_of(report: &RunReport) -> Vec<String> {
    report
        .iterations
        .iter()
        .map(|i| i.data.get("customer").cloned().unwrap_or_default())
        .collect()
}

#[tokio::test]
async fn ac03_a_data_rows_set_the_iteration_count() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), with_data(None)).await;
    assert_eq!(report.iteration_count, 2);
    assert_eq!(report.data_file.as_deref(), Some("customers.csv"));
    assert_eq!(report.data_rows, 2);
}

#[tokio::test]
async fn ac03_b_iteration_zero_finishes_before_iteration_one() {
    let s = shop().await;
    s.report(item(s.ids.shop), with_data(None)).await;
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
            "/bin"
        ]
    );
}

#[tokio::test]
async fn ac03_c_iteration_echoes_its_row() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), with_data(None)).await;
    let second = &report.iterations[1];
    assert_eq!(second.index, 1);
    assert_eq!(
        second.data,
        row(&[("customer", "globex"), ("tier", "silver")])
    );
    assert_eq!(report.iterations[0].index, 0);
}

#[tokio::test]
async fn ac03_d_more_iterations_than_rows_repeat_the_last_row() {
    let s = shop().await;
    let report = s.report(item(s.ids.ping), with_data(Some(3))).await;
    assert_eq!(customers_of(&report), ["acme", "globex", "globex"]);
}

#[tokio::test]
async fn ac03_e_fewer_iterations_take_the_first_rows() {
    let s = shop().await;
    let report = s.report(item(s.ids.ping), with_data(Some(1))).await;
    assert_eq!(customers_of(&report), ["acme"]);
    assert_eq!(report.iteration_count, 1);
}

#[tokio::test]
async fn ac03_f_iterations_without_data_have_empty_rows() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(3),
        ..RunOptions::default()
    };
    let report = s.report(item(s.ids.ping), options).await;
    assert_eq!(report.iterations.len(), 3);
    assert!(report.iterations.iter().all(|i| i.data.is_empty()));
}

#[tokio::test]
async fn ac03_g_no_data_no_iterations_is_one_iteration() {
    let s = shop().await;
    let report = s.report(item(s.ids.ping), RunOptions::default()).await;
    assert_eq!(report.iteration_count, 1);
    assert_eq!(report.iterations.len(), 1);
    assert!(report.iterations[0].data.is_empty());
    assert_eq!(report.data_file, None);
    assert_eq!(report.data_rows, 0);
}

#[tokio::test]
async fn ac03_h_zero_iterations_is_an_error_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(0),
        ..RunOptions::default()
    };
    let e = err_of(s.run(item(s.ids.shop), options).await);
    assert_eq!(e.code(), "run.iterations_invalid");
    assert_eq!(e.args().get("value").map(String::as_str), Some("0"));
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac07_a_first_iteration_sees_collection_and_environment_writes() {
    let s = shop().await;
    s.report(item(s.ids.shop), with_data(None)).await;
    let body = &echo_bodies(&s.server)[0];
    assert_eq!(body["seen"], "1");
    assert_eq!(body["last"], "acme");
}

#[tokio::test]
async fn ac07_b_writes_carry_into_the_next_iteration() {
    let s = shop().await;
    s.report(item(s.ids.shop), with_data(None)).await;
    let body = &echo_bodies(&s.server)[1];
    assert_eq!(body["seen"], "2");
    assert_eq!(body["last"], "globex");
}

#[tokio::test]
async fn ac07_c_local_variables_do_not_reach_the_next_request() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), RunOptions::default()).await;
    let stats = named(&report, "Stats");
    assert!(
        stats
            .warnings
            .iter()
            .any(|w| w.code == "template.undefined" && w.args.values().any(|v| v == "it")),
        "{:?}",
        stats.warnings
    );
}

#[tokio::test]
async fn ac07_d_without_data_the_environment_value_is_used() {
    let s = shop().await;
    s.report(item(s.ids.shop), RunOptions::default()).await;
    let body = &echo_bodies(&s.server)[0];
    assert_eq!(body["last"], "anon");
    assert_eq!(body["seen"], "1");
}
