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
//! - AC-06 row: in scripts data beats `--var` alone; a data column named like a secret
//!   never reads the (locked) secret store

use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, SendContext, Variable};
use sendrook_script::Limits;
use sendrook_storage::SecretStore;

use crate::support::data_scope::*;
use crate::support::run::LockedStore;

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
async fn ac06_data_row_wins_overrides_in_scripts() {
    let (t, id) = order_lab().await;
    let ctx = SendContext {
        overrides: vars(&[("customer", "over")]),
        ..row_ctx(&[("customer", "acme")], 0, 1)
    };
    let d = done(t.send_ctx(id, ctx).await.unwrap());
    let logs = log_texts(&d.script_logs);
    assert!(logs.contains(&"variables acme".to_owned()), "{logs:?}");
    assert!(logs.contains(&"post variables acme".to_owned()), "{logs:?}");
}

#[tokio::test]
async fn ac06_data_column_named_like_a_secret_skips_the_locked_store() {
    // With scripts every secret in scope is read: environment `Data` is `Development`
    // with `customer` as its only secret.
    let order = create_order();
    let id = order.id;
    let data_env = Id::new();
    let t = team_with(TeamOptions::default(), |ws, ids| {
        let dev = (ws.environments.iter()).find(|e| e.id == ids.dev).unwrap();
        let mut env = dev.clone();
        env.id = data_env;
        env.name = "Data".into();
        env.variables.retain(|v| !v.secret);
        env.variables.push(Variable {
            secret: true,
            ..var("customer", "")
        });
        ws.environments.push(env);
        add_lab(ws, vec![order]);
    })
    .await;
    t.trust().await;
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                Arc::new(LockedStore) as Arc<dyn SecretStore>
            )),
            ..team_options(&t.store, t.data.path(), Limits::default())
        })
        .unwrap(),
    );
    engine.open_workspace(t.root()).await.unwrap();
    engine.select_environment(Some(data_env)).await.unwrap();
    let ctx = row_ctx(&[("customer", "acme")], 0, 1);
    done(
        engine
            .execute(id, ctx, CancellationToken::new())
            .await
            .unwrap(),
    );
    assert_eq!(echoed_customer(&t), "acme");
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
