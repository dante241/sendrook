//! The data row and iteration of a send reach the template and the scripts.
//!
//! Clause map:
//! - AC-06.a: data `customer = acme` wins `overrides`, `prompt_answers` and `.env` (`over`)
//! - AC-06.b: data wins environment `customer = anon`; `pm.variables.get("customer")` = acme
//! - AC-06.c: iteration `{index: 2, count: 5}` → `x-it: 2`, `x-count: 5`, in both phases
//! - AC-06.d: `x-keys: customer+tier`; test `echo customer` passes; `toObject()` is a copy
//! - AC-06.e: data `it = x` → `x-it` is still the iteration index (local wins data)
//! - AC-06.f: single send → `x-it: 0`, `x-count: 1`, `x-keys` empty, `customer = anon`,
//!   `pm.iterationData.get("customer")` undefined

use sendrook_model::SendContext;

use crate::support::data_scope::*;

const ROW: &[(&str, &str)] = &[("customer", "acme"), ("tier", "gold")];

#[tokio::test]
async fn ac06_a_data_row_wins_overrides_prompts_and_env_file() {
    let (t, id) = order_lab().await;
    let over = vars(&[("customer", "over")]);
    let ctx = SendContext {
        overrides: over.clone(),
        prompt_answers: over.clone(),
        env_file_vars: over,
        ..row_ctx(ROW, 2, 5)
    };
    let d = done(t.send_ctx(id, ctx).await.unwrap());
    assert_eq!(echoed_customer(&t), "acme");
    assert!(
        log_texts(&d.script_logs).contains(&"variables acme".to_owned()),
        "{:?}",
        log_texts(&d.script_logs)
    );
}

#[tokio::test]
async fn ac06_b_data_row_wins_environment_in_template_and_scripts() {
    let (t, id) = order_lab().await;
    let d = done(t.send_ctx(id, row_ctx(ROW, 0, 1)).await.unwrap());
    assert_eq!(echoed_customer(&t), "acme");
    let logs = log_texts(&d.script_logs);
    assert!(logs.contains(&"variables acme".to_owned()), "{logs:?}");
    assert!(logs.contains(&"post variables acme".to_owned()), "{logs:?}");
}

#[tokio::test]
async fn ac06_c_iteration_reaches_both_phases() {
    let (t, id) = order_lab().await;
    let d = done(t.send_ctx(id, row_ctx(ROW, 2, 5)).await.unwrap());
    assert_eq!(echo_header(&t, "x-it"), "2");
    assert_eq!(echo_header(&t, "x-count"), "5");
    assert_eq!(
        verdicts(&d.tests),
        pass(&["echo customer", "same iteration"])
    );
}

#[tokio::test]
async fn ac06_d_iteration_data_reads_the_current_row() {
    let (t, id) = order_lab().await;
    let d = done(t.send_ctx(id, row_ctx(ROW, 2, 5)).await.unwrap());
    assert_eq!(echo_header(&t, "x-keys"), "customer+tier");
    assert_eq!(
        verdicts(&d.tests),
        pass(&["echo customer", "same iteration"])
    );
    let logs = log_texts(&d.script_logs);
    assert!(logs.contains(&"data string true".to_owned()), "{logs:?}");
    assert!(logs.contains(&"copy acme acme".to_owned()), "{logs:?}");
}

#[tokio::test]
async fn ac06_e_script_local_wins_the_data_row() {
    let (t, id) = order_lab().await;
    let row = &[("customer", "acme"), ("it", "x")];
    let d = done(t.send_ctx(id, row_ctx(row, 3, 4)).await.unwrap());
    assert_eq!(echo_header(&t, "x-it"), "3");
    assert_eq!(echo_header(&t, "x-keys"), "customer+it");
    assert_eq!(
        verdicts(&d.tests),
        pass(&["echo customer", "same iteration"])
    );
}

#[tokio::test]
async fn ac06_f_single_send_is_iteration_zero_of_one_without_data() {
    let (t, id) = order_lab().await;
    let d = done(t.send_ctx(id, SendContext::default()).await.unwrap());
    assert_eq!(echo_header(&t, "x-it"), "0");
    assert_eq!(echo_header(&t, "x-count"), "1");
    assert_eq!(echo_header(&t, "x-keys"), "");
    assert_eq!(echoed_customer(&t), "anon");
    let logs = log_texts(&d.script_logs);
    assert!(logs.contains(&"variables anon".to_owned()), "{logs:?}");
    assert!(
        logs.contains(&"data undefined false".to_owned()),
        "{logs:?}"
    );
    assert_eq!(verdicts(&d.tests)[1], ("same iteration".to_owned(), true));
}
