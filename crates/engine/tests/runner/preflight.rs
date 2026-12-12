//! `Engine::run_preflight`: the checks of a run that need the user, before anything is
//! sent. `Staging` prompts for `who` (`Needs prompt` sends it); [`two_prompts`] adds the
//! prompt `order_id`, sent by `Ping`.
//!
//! Clause map:
//! - AC-15.f: `requests = [Needs prompt, Ping]`, nothing answered →
//!   `template.prompt_required` listing every field (`who`, `order_id`); a dependency's
//!   prompt counts; answers or a data column of the first row clear them; untrusted +
//!   `Ask` with scripts (also a dependency's) → `workspace.trust_required`; errors in the
//!   order target/env → prompts → trust; the server gets 0 requests; `run_collection`
//!   still fails the item mid-run (M5B AC-08)

use sendrook_engine::EngineError;
use sendrook_model::{
    EnvironmentSelection, Id, KeyValue, RequestEdit, RunData, RunOptions, RunTarget,
    UntrustedScripts,
};

use crate::support::run::*;
use crate::support::var_prompt;

/// `Staging` gets the prompt variable `order_id`; `Ping` sends it in header `x-order`.
async fn two_prompts(s: &Shop) {
    let snap = s.engine.environments().await.unwrap();
    let mut staging = (snap.environments.into_iter())
        .find(|e| e.name == "Staging")
        .unwrap();
    staging.variables.push(var_prompt("order_id", ""));
    (s.engine)
        .save_environment(staging, snap.revision)
        .await
        .unwrap();
    let header = KeyValue::new("x-order", "{{order_id}}");
    (s.engine)
        .edit_request(s.req("Ping"), RequestEdit::Headers(vec![header]))
        .await
        .unwrap();
}

/// Options picking `names` of `Broken`, with `edit` applied.
fn picking(s: &Shop, names: &[&str], edit: impl FnOnce(&mut RunOptions)) -> RunOptions {
    let mut options = RunOptions {
        requests: Some(s.reqs(names)),
        ..RunOptions::default()
    };
    edit(&mut options);
    options
}

async fn preflight(s: &Shop, target: RunTarget, options: &RunOptions) -> Result<(), EngineError> {
    s.engine.run_preflight(&target, options).await
}

async fn broken(s: &Shop, options: &RunOptions) -> Result<(), EngineError> {
    preflight(s, RunTarget::Item(s.collection("Broken")), options).await
}

/// Code and prompt keys of a failed preflight.
fn failed(r: Result<(), EngineError>) -> (String, Vec<String>) {
    let e = r.expect_err("preflight passed");
    let keys = e.args().get("keys").cloned().unwrap_or_default();
    let mut keys: Vec<String> = keys.lines().map(str::to_owned).collect();
    keys.sort();
    (e.code().to_string(), keys)
}

#[tokio::test]
async fn ac15_f_one_error_lists_the_prompts_of_every_selected_request() {
    let s = shop().await;
    two_prompts(&s).await;
    let r = broken(&s, &picking(&s, &["Needs prompt", "Ping"], |_| {})).await;
    assert_eq!(
        failed(r),
        (
            "template.prompt_required".into(),
            vec!["order_id".into(), "who".into()]
        )
    );
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_f_prompts_of_a_dependency_count() {
    let s = shop().await;
    let dep = KeyValue::new("x-dep", r#"{{response("Needs prompt", "missing").status}}"#);
    (s.engine)
        .edit_request(s.req("Never"), RequestEdit::Headers(vec![dep]))
        .await
        .unwrap();
    let r = broken(&s, &picking(&s, &["Never"], |_| {})).await;
    assert_eq!(
        failed(r),
        ("template.prompt_required".into(), vec!["who".into()])
    );
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_f_answers_or_a_data_column_clear_the_prompts() {
    let s = shop().await;
    two_prompts(&s).await;
    let answered = picking(&s, &["Needs prompt", "Ping"], |o| {
        o.context.prompt_answers = row(&[("who", "ann"), ("order_id", "A1")]);
    });
    broken(&s, &answered).await.expect("answered prompts");
    let from_data = picking(&s, &["Needs prompt", "Ping"], |o| {
        o.data = Some(RunData {
            name: "rows.csv".into(),
            rows: vec![row(&[("who", "ann"), ("order_id", "A1")]), row(&[])],
        });
    });
    broken(&s, &from_data)
        .await
        .expect("data columns answer the prompts");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_f_untrusted_scripts_need_trust_in_ask_mode() {
    let s = shop_untrusted().await;
    let ask = mode(UntrustedScripts::Ask);
    let r = preflight(&s, RunTarget::Item(s.collection("Shop")), &ask).await;
    assert_eq!(failed(r).0, "workspace.trust_required");

    // `Stats` has no script; its dependency `Get customer` has.
    let dep = KeyValue::new(
        "x-status",
        r#"{{response("Get customer", "missing").status}}"#,
    );
    (s.engine)
        .edit_request(s.req("Stats"), RequestEdit::Headers(vec![dep]))
        .await
        .unwrap();
    let r = preflight(&s, RunTarget::Item(s.req("Stats")), &ask).await;
    assert_eq!(failed(r).0, "workspace.trust_required");

    preflight(&s, RunTarget::Item(s.collection("Slow")), &ask)
        .await
        .expect("no script, no gate");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_f_errors_come_target_env_prompts_then_trust() {
    let s = shop_untrusted().await;
    two_prompts(&s).await;
    let ask = |o: &mut RunOptions| o.context.untrusted_scripts = UntrustedScripts::Ask;
    let options = picking(&s, &["Needs prompt", "Ping"], ask);

    let r = preflight(&s, RunTarget::Item(Id::new()), &options).await;
    assert_eq!(failed(r).0, "engine.not_found");
    let mut no_env = options.clone();
    no_env.context.environment = EnvironmentSelection::Id(Id::new());
    assert_eq!(failed(broken(&s, &no_env).await).0, "env.not_found");
    assert_eq!(
        failed(broken(&s, &options).await).0,
        "template.prompt_required"
    );

    let mut answered = options.clone();
    answered.context.prompt_answers = row(&[("who", "ann"), ("order_id", "A1")]);
    assert_eq!(
        failed(broken(&s, &answered).await).0,
        "workspace.trust_required"
    );
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_f_run_collection_still_fails_the_prompted_item() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Broken")),
            picking(&s, &["Needs prompt"], |_| {}),
        )
        .await;
    let code = |d: &Option<sendrook_model::Diagnostic>| d.as_ref().map(|d| d.code.clone());
    assert_eq!(
        code(&items(&report)[0].error).as_deref(),
        Some("template.prompt_required")
    );
    assert_eq!(
        code(&report.error).as_deref(),
        Some("template.prompt_required")
    );
}
