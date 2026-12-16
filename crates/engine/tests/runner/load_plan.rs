//! `Engine::load_plan`: targets, folders, environment, prompts and warnings, without sending.
//!
//! Clause map:
//! - AC-02.a–e: option checks (`load.invalid` / `load.cap_exceeded`), order, caps, `no_limits`
//! - AC-02.f: a rejected option → `load_test` `Err` same code, no event, nothing sent
//! - AC-07.a–e: prompt, env, target, locked store before any send; `template.strict` mid-run
//! - AC-11.a–d: `load.remote_target` per remote host, loopback hosts and unparsed URLs exempt
//! - AC-11.e–f: dependencies a send chains to count (host, scripts); a secret host is masked,
//!   also when a secret holds the whole URL
//! - AC-14.d: `requests[0].url` = the stored template, credentials masked

use std::collections::BTreeMap;

use sendrook_engine::{CancellationToken, EngineError, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{EnvironmentSelection, Id, LoadConfig, LoadOptions, LoadPlan, RunTarget};

use crate::support::load::*;

const REMOTE: &str = "load.remote_target";

async fn plan(l: &LoadApi, name: &str, options: &LoadOptions) -> Result<LoadPlan, EngineError> {
    l.engine
        .load_plan(RunTarget::Item(l.id(name)), options)
        .await
}

/// Code and args of a rejected `Ok` plan with `config`.
async fn rejected(l: &LoadApi, config: LoadConfig) -> (String, BTreeMap<String, String>) {
    let e = plan(l, "Ok", &with_config(config))
        .await
        .expect_err("plan passed");
    (e.code().to_owned(), e.args())
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn invalid(field: &str) -> (String, BTreeMap<String, String>) {
    ("load.invalid".into(), args(&[("field", field)]))
}

fn capped(field: &str, max: &str) -> (String, BTreeMap<String, String>) {
    (
        "load.cap_exceeded".into(),
        args(&[("field", field), ("max", max)]),
    )
}

fn free(config: LoadConfig) -> LoadConfig {
    LoadConfig {
        no_limits: true,
        ..config
    }
}

fn in_env(mut options: LoadOptions, env: EnvironmentSelection) -> LoadOptions {
    options.context.environment = env;
    options
}

fn overriding_base(url: &str) -> LoadOptions {
    let mut options = opts(1, Some(1), 1000);
    options
        .context
        .overrides
        .insert("baseUrl".into(), url.into());
    options
}

#[tokio::test]
async fn ac02_a_unusable_values_are_invalid() {
    let l = load_api().await;
    assert_eq!(rejected(&l, config(0, None, 1000, 0)).await, invalid("vus"));
    assert_eq!(
        rejected(&l, config(1, Some(0), 1000, 0)).await,
        invalid("rps")
    );
    assert_eq!(
        rejected(&l, config(1, None, 0, 0)).await,
        invalid("duration")
    );
    assert_eq!(
        rejected(&l, config(1, None, 1000, 2000)).await,
        invalid("ramp_up")
    );
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac02_b_values_over_the_caps_are_rejected() {
    let l = load_api().await;
    assert_eq!(
        rejected(&l, config(101, None, 1000, 0)).await,
        capped("vus", "100")
    );
    assert_eq!(
        rejected(&l, config(1, Some(501), 1000, 0)).await,
        capped("rps", "500")
    );
    let long = config(1, None, 600_001, 0);
    assert_eq!(rejected(&l, long).await, capped("duration", "10m"));
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac02_c_no_limits_lifts_the_caps_only() {
    let l = load_api().await;
    let big = free(config(101, Some(501), 660_000, 0));
    plan(&l, "Ok", &with_config(big))
        .await
        .expect("no_limits plan rejected");
    assert_eq!(
        rejected(&l, free(config(0, None, 1000, 0))).await,
        invalid("vus")
    );
}

#[tokio::test]
async fn ac02_d_checks_run_in_order_invalid_first() {
    let l = load_api().await;
    assert_eq!(
        rejected(&l, config(0, Some(501), 1000, 0)).await,
        invalid("vus")
    );
    assert_eq!(
        rejected(&l, config(101, None, 0, 0)).await,
        invalid("duration")
    );
}

#[tokio::test]
async fn ac02_e_values_equal_to_the_caps_pass() {
    let l = load_api().await;
    let edge = config(100, Some(500), 600_000, 600_000);
    plan(&l, "Ok", &with_config(edge))
        .await
        .expect("plan at the caps rejected");
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac02_f_load_test_rejects_before_any_event() {
    let l = load_api().await;
    let (result, events) = l.drive("Ok", with_config(config(101, None, 1000, 0))).await;
    assert_eq!(result.expect_err("load passed").code(), "load.cap_exceeded");
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac07_a_unanswered_prompt_fails_before_sending() {
    let l = load_api().await;
    let e = plan(&l, "Prompted", &opts(1, Some(1), 1000))
        .await
        .expect_err("plan passed");
    assert_eq!(e.code(), "template.prompt_required");
    assert!(
        e.args().values().any(|v| v.contains("order_id")),
        "{:?}",
        e.args()
    );
    let (result, events) = l.drive("Prompted", opts(1, Some(1), 1000)).await;
    assert_eq!(
        result.expect_err("load passed").code(),
        "template.prompt_required"
    );
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac07_b_unknown_environment_or_target_fails() {
    let l = load_api().await;
    let ghost_env = in_env(opts(1, Some(1), 1000), EnvironmentSelection::Id(Id::new()));
    let e = plan(&l, "Ok", &ghost_env).await.expect_err("plan passed");
    assert_eq!(e.code(), "env.not_found");
    let ghost = RunTarget::Item(Id::new());
    let e = l
        .engine
        .load_plan(ghost, &opts(1, Some(1), 1000))
        .await
        .expect_err("plan passed");
    assert_eq!(e.code(), "engine.not_found");
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac07_c_strict_error_mid_run_stops_softly() {
    let l = load_api().await;
    let mut options = opts(1, Some(2), 1000);
    options.context.strict = true;
    let report = l.report("Strict", options).await;
    let error = report.error.expect("no report.error");
    assert_eq!(error.code, "template.strict");
    assert_eq!(report.totals.requests, 0);
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac07_d_locked_secret_store_fails_the_plan_and_the_load() {
    let l = load_api().await;
    let engine = l.locked_engine().await;
    let echo = RunTarget::Item(l.id("Echo"));
    let e = engine
        .load_plan(echo, &opts(1, Some(1), 1000))
        .await
        .expect_err("plan passed");
    assert_eq!(e.code(), "secret.locked");
    let (tx, mut rx) = mpsc::channel(64);
    let result = engine
        .load_test(echo, opts(1, Some(1), 1000), tx, CancellationToken::new())
        .await;
    assert_eq!(result.expect_err("load passed").code(), "secret.locked");
    assert!(rx.recv().await.is_none(), "an event was sent");
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac07_e_answered_prompt_runs() {
    let l = load_api().await;
    let mut options = opts(1, Some(1), 1000);
    options
        .context
        .prompt_answers
        .insert("order_id".into(), "7".into());
    l.report("Prompted", options).await;
    let hits = l.hits("/ok");
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.query() == "o=7"), "{hits:?}");
}

#[tokio::test]
async fn ac11_a_local_target_has_no_remote_warning() {
    let l = load_api().await;
    let p = plan(&l, "Ok", &opts(1, Some(1), 1000)).await.unwrap();
    assert_eq!(count(&p.warnings, REMOTE), 0, "{:?}", p.warnings);
}

#[tokio::test]
async fn ac11_b_remote_target_warns_and_still_sends() {
    let l = load_api().await;
    let remote = in_env(
        opts(1, Some(2), 1000),
        EnvironmentSelection::Id(l.env("Remote")),
    );
    let p = plan(&l, "Ok", &remote).await.unwrap();
    let warned: Vec<_> = p.warnings.iter().filter(|w| w.code == REMOTE).collect();
    assert_eq!(warned.len(), 1, "{:?}", p.warnings);
    assert_eq!(
        warned[0].args.get("host").map(String::as_str),
        Some(REMOTE_HOST)
    );
    let (result, events) = l.drive("Ok", remote).await;
    let report = result.expect("load failed");
    assert_eq!(count(&started_warnings(&events), REMOTE), 1);
    assert_eq!(count(&report.warnings, REMOTE), 1);
    // Every send that went out failed to reach the host (DNS or connect class).
    assert!(!report.errors_by_code.is_empty());
    let unreachable = ["http.dns", "http.connect", "http.timeout", "http.io"];
    assert!(
        (report.errors_by_code.iter()).all(|c| unreachable.contains(&c.code.as_str())),
        "{:?}",
        report.errors_by_code
    );
}

#[tokio::test]
async fn ac11_c_loopback_hosts_are_exempt_and_one_warning_per_host() {
    let l = load_api().await;
    for base in [
        "http://LOCALHOST:8080",
        "http://api.localhost",
        "http://127.9.9.9",
        "http://[::1]:1",
    ] {
        let p = plan(&l, "Ok", &overriding_base(base)).await.unwrap();
        assert_eq!(count(&p.warnings, REMOTE), 0, "{base}: {:?}", p.warnings);
    }
    let remote = in_env(
        opts(1, Some(1), 1000),
        EnvironmentSelection::Id(l.env("Remote")),
    );
    let p = plan(&l, "Session", &remote).await.unwrap();
    assert_eq!(p.requests.len(), 2);
    assert_eq!(count(&p.warnings, REMOTE), 1, "{:?}", p.warnings);
}

#[tokio::test]
async fn ac11_d_url_without_a_host_has_no_warning() {
    let l = load_api().await;
    let unresolved = in_env(opts(1, Some(1), 1000), EnvironmentSelection::None);
    let p = plan(&l, "Ok", &unresolved).await.unwrap();
    assert_eq!(count(&p.warnings, REMOTE), 0, "{:?}", p.warnings);
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac11_e_remote_dependency_warns_and_its_scripts_count() {
    let l = load_api().await;
    let p = plan(&l, "Chained", &opts(1, Some(1), 1000)).await.unwrap();
    let warned: Vec<_> = p.warnings.iter().filter(|w| w.code == REMOTE).collect();
    assert_eq!(warned.len(), 1, "{:?}", p.warnings);
    assert_eq!(
        warned[0].args.get("host").map(String::as_str),
        Some(REMOTE_HOST)
    );
    assert_eq!(count(&p.warnings, "load.scripts_skipped"), 1);
    assert_eq!(p.requests.len(), 1);
    assert_eq!(l.server.count(), 0);
}

#[tokio::test]
async fn ac11_f_secret_host_is_masked() {
    let l = load_api().await;
    let scope = sendrook_model::SecretScope::Environment { id: l.env("Local") };
    (l.engine
        .secret_set(scope, "remoteHost".into(), "Hidden-Host.invalid".into()))
    .await
    .unwrap();
    let p = plan(&l, "SecretHost", &opts(1, Some(1), 1000))
        .await
        .unwrap();
    let warned: Vec<_> = p.warnings.iter().filter(|w| w.code == REMOTE).collect();
    assert_eq!(warned.len(), 1, "{:?}", p.warnings);
    assert_eq!(warned[0].args.get("host").map(String::as_str), Some("***"));
    assert!(
        !format!("{:?}", p.warnings)
            .to_lowercase()
            .contains("hidden-host")
    );
}

#[tokio::test]
async fn secret_containing_the_host_masks_it() {
    let l = load_api().await;
    let scope = sendrook_model::SecretScope::Environment { id: l.env("Vault") };
    let url = "https://Internal-Corp.invalid:8443";
    (l.engine.secret_set(scope, "baseUrl".into(), url.into()))
        .await
        .unwrap();
    let vault = in_env(
        opts(1, Some(1), 1000),
        EnvironmentSelection::Id(l.env("Vault")),
    );
    let p = plan(&l, "Ok", &vault).await.unwrap();
    let warned: Vec<_> = p.warnings.iter().filter(|w| w.code == REMOTE).collect();
    assert_eq!(warned.len(), 1, "{:?}", p.warnings);
    assert_eq!(warned[0].args.get("host").map(String::as_str), Some("***"));
    assert!(
        !format!("{:?}", p.warnings)
            .to_lowercase()
            .contains("internal-corp")
    );
}

#[tokio::test]
async fn ac14_d_request_url_is_the_masked_template() {
    let l = load_api().await;
    let masked = "{{baseUrl}}/ok?api_key=***";
    let p = plan(&l, "Key", &opts(1, Some(1), 1000)).await.unwrap();
    assert_eq!(p.requests.len(), 1);
    assert_eq!(
        (p.requests[0].name.as_str(), p.requests[0].method.as_str()),
        ("Key", "GET")
    );
    assert_eq!(p.requests[0].url, masked);
    let report = l.report("Key", opts(1, Some(1), 1000)).await;
    assert_eq!(report.requests[0].url, masked);
}
