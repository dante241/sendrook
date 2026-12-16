//! `Engine::load_plan` and the checks before the first send: option limits (AC-02.a–f),
//! targets / environments / prompts / secrets (AC-07.a–e) and the remote-target warning
//! (AC-11.a–d).

use sendrook_load::LoadEngine as _;
use sendrook_model::{
    EnvironmentSelection, Id, LoadConfig, LoadEvent, LoadOptions, RunTarget, SendContext,
};

use super::support::*;

const MIN: u64 = 60_000;

fn cfg(
    vus: u32,
    rps: Option<u32>,
    duration_ms: u64,
    ramp_up_ms: u64,
    no_limits: bool,
) -> LoadConfig {
    LoadConfig {
        vus,
        rps,
        duration_ms,
        ramp_up_ms,
        no_limits,
    }
}

async fn plan_err(fx: &Lx, config: LoadConfig, code: &str, args: &[(&str, &str)]) {
    let r = fx.plan(fx.ids.ok, &options(config)).await;
    assert_err(&r, code, args);
}

fn in_env(env: EnvironmentSelection) -> SendContext {
    SendContext {
        environment: env,
        ..SendContext::default()
    }
}

fn base_override(base: &str) -> SendContext {
    SendContext {
        overrides: [("baseUrl".to_string(), base.to_string())].into(),
        ..SendContext::default()
    }
}

fn remote_hosts(plan_warnings: &[sendrook_model::Diagnostic]) -> Vec<String> {
    plan_warnings
        .iter()
        .filter(|d| d.code == "load.remote_target")
        .map(|d| d.args.get("host").cloned().unwrap_or_default())
        .collect()
}

#[tokio::test]
async fn ac02_a_invalid_options() {
    let fx = load_fx().await;
    plan_err(
        &fx,
        cfg(0, None, 1_000, 0, false),
        "load.invalid",
        &[("field", "vus")],
    )
    .await;
    plan_err(
        &fx,
        cfg(1, Some(0), 1_000, 0, false),
        "load.invalid",
        &[("field", "rps")],
    )
    .await;
    plan_err(
        &fx,
        cfg(1, None, 0, 0, false),
        "load.invalid",
        &[("field", "duration")],
    )
    .await;
    plan_err(
        &fx,
        cfg(1, None, 1_000, 2_000, false),
        "load.invalid",
        &[("field", "ramp_up")],
    )
    .await;
}

#[tokio::test]
async fn ac02_b_caps() {
    let fx = load_fx().await;
    let cap = "load.cap_exceeded";
    plan_err(
        &fx,
        cfg(101, None, 1_000, 0, false),
        cap,
        &[("field", "vus"), ("max", "100")],
    )
    .await;
    plan_err(
        &fx,
        cfg(1, Some(501), 1_000, 0, false),
        cap,
        &[("field", "rps"), ("max", "500")],
    )
    .await;
    plan_err(
        &fx,
        cfg(1, None, 600_001, 0, false),
        cap,
        &[("field", "duration"), ("max", "10m")],
    )
    .await;
}

#[tokio::test]
async fn ac02_c_no_limits_lifts_caps_only() {
    let fx = load_fx().await;
    let r = fx
        .plan(fx.ids.ok, &options(cfg(101, Some(501), 11 * MIN, 0, true)))
        .await;
    assert!(r.is_ok(), "{r:?}");
    plan_err(
        &fx,
        cfg(0, None, 1_000, 0, true),
        "load.invalid",
        &[("field", "vus")],
    )
    .await;
}

#[tokio::test]
async fn ac02_d_order_of_checks() {
    let fx = load_fx().await;
    plan_err(
        &fx,
        cfg(0, Some(501), 1_000, 0, false),
        "load.invalid",
        &[("field", "vus")],
    )
    .await;
    plan_err(
        &fx,
        cfg(101, None, 0, 0, false),
        "load.invalid",
        &[("field", "duration")],
    )
    .await;
}

#[tokio::test]
async fn ac02_e_exactly_at_the_caps_is_valid() {
    let fx = load_fx().await;
    let r = fx
        .plan(
            fx.ids.ok,
            &options(cfg(100, Some(500), 10 * MIN, 10 * MIN, false)),
        )
        .await;
    assert!(r.is_ok(), "{r:?}");
}

#[tokio::test]
async fn ac02_f_errors_come_before_any_send_or_event() {
    let fx = load_fx().await;
    let ran = fx
        .load(fx.ids.ok, options(cfg(101, Some(5), 1_000, 0, false)))
        .await;
    assert_err(
        &ran.result,
        "load.cap_exceeded",
        &[("field", "vus"), ("max", "100")],
    );
    assert!(ran.events.is_empty(), "{:?}", ran.events);
    assert_eq!(fx.server.count(), 0);
}

#[tokio::test]
async fn ac07_a_unanswered_prompt() {
    let fx = load_fx().await;
    let ran = fx.load(fx.ids.prompted, short()).await;
    let e = ran.result.as_ref().expect_err("prompt_required");
    assert_eq!(e.code(), "template.prompt_required");
    assert!(
        e.args().values().any(|v| v.contains("order_id")),
        "{:?}",
        e.args()
    );
    assert!(ran.events.is_empty());
    assert_eq!(fx.server.count(), 0);
}

#[tokio::test]
async fn ac07_b_missing_environment_and_item() {
    let fx = load_fx().await;
    let o = options_ctx(short().config, in_env(EnvironmentSelection::Id(Id::new())));
    let r = fx.plan(fx.ids.ok, &o).await;
    assert_eq!(
        r.as_ref().map_err(|e| e.code()).unwrap_err(),
        "env.not_found"
    );
    let r = fx
        .engine
        .load_plan(RunTarget::Item(Id::new()), &short())
        .await;
    assert_eq!(
        r.as_ref().map_err(|e| e.code()).unwrap_err(),
        "engine.not_found"
    );
    let ran = fx.load(Id::new(), short()).await;
    assert_eq!(
        ran.result.as_ref().map_err(|e| e.code()).unwrap_err(),
        "engine.not_found"
    );
    assert_eq!(fx.server.count(), 0);
}

#[tokio::test]
async fn ac07_c_strict_stop_is_the_report_error() {
    let fx = load_fx().await;
    let strict = SendContext {
        strict: true,
        ..SendContext::default()
    };
    let ran = fx
        .load(fx.ids.strict, options_ctx(short().config, strict))
        .await;
    let r = ran.report();
    assert_eq!(
        r.error.as_ref().map(|d| d.code.as_str()),
        Some("template.strict")
    );
    assert_eq!(r.totals.requests, 0);
    assert_eq!(fx.server.count(), 0);
}

#[tokio::test]
async fn ac07_d_locked_store_fails_before_sending() {
    let fx = load_fx().await;
    let engine = fx.locked_engine().await;
    let r = engine
        .load_plan(RunTarget::Item(fx.ids.echo), &short())
        .await;
    assert_eq!(
        r.as_ref().map_err(|e| e.code()).unwrap_err(),
        "secret.locked"
    );
    let ran = run_load(&engine, &fx.server, fx.ids.echo, short(), None).await;
    assert_eq!(
        ran.result.as_ref().map_err(|e| e.code()).unwrap_err(),
        "secret.locked"
    );
    assert!(ran.events.is_empty());
    assert_eq!(fx.server.count(), 0);
}

#[tokio::test]
async fn ac07_e_answered_prompt_runs() {
    let fx = load_fx().await;
    let answered = SendContext {
        prompt_answers: [("order_id".to_string(), "7".to_string())].into(),
        ..SendContext::default()
    };
    let ran = fx
        .load(fx.ids.prompted, options_ctx(short().config, answered))
        .await;
    assert!(ran.result.is_ok(), "{:?}", ran.result);
    let hits = hits_on(&fx.server, "/ok");
    assert!(!hits.is_empty());
    assert!(
        hits.iter()
            .all(|h| query_of(h, "o").as_deref() == Some("7"))
    );
}

#[tokio::test]
async fn ac11_a_local_target_has_no_warning() {
    let fx = load_fx().await;
    let plan = fx.plan(fx.ids.ok, &short()).await.unwrap();
    assert!(
        remote_hosts(&plan.warnings).is_empty(),
        "{:?}",
        plan.warnings
    );
}

#[tokio::test]
async fn ac11_b_remote_target_warns_but_still_sends() {
    let fx = load_fx().await;
    let remote = || {
        options_ctx(
            short().config,
            in_env(EnvironmentSelection::Id(fx.ids.remote)),
        )
    };
    let plan = fx.plan(fx.ids.ok, &remote()).await.unwrap();
    assert_eq!(remote_hosts(&plan.warnings), ["sendrook-remote.invalid"]);
    let ran = fx.load(fx.ids.ok, remote()).await;
    let r = ran.report();
    assert!(
        r.totals.requests > 0 && r.totals.errors == r.totals.requests,
        "{:?}",
        r.totals
    );
    assert!(!r.errors_by_code.is_empty());
    assert_eq!(remote_hosts(&r.warnings), ["sendrook-remote.invalid"]);
    let started = ran.events.iter().find_map(|e| match e {
        LoadEvent::Started { warnings, .. } => Some(warnings.clone()),
        _ => None,
    });
    assert_eq!(
        remote_hosts(&started.expect("Started")),
        ["sendrook-remote.invalid"]
    );
}

#[tokio::test]
async fn ac11_c_loopback_hosts_and_one_warning_per_host() {
    let fx = load_fx().await;
    for base in [
        "http://LOCALHOST:8080",
        "http://api.localhost",
        "http://127.9.9.9",
        "http://[::1]:1",
    ] {
        let plan = fx
            .plan(fx.ids.ok, &options_ctx(short().config, base_override(base)))
            .await
            .unwrap();
        assert!(
            remote_hosts(&plan.warnings).is_empty(),
            "{base}: {:?}",
            plan.warnings
        );
    }
    let both = options_ctx(
        short().config,
        in_env(EnvironmentSelection::Id(fx.ids.remote)),
    );
    let plan = fx.plan(fx.ids.session, &both).await.unwrap();
    assert_eq!(plan.requests.len(), 2);
    assert_eq!(remote_hosts(&plan.warnings), ["sendrook-remote.invalid"]);
}

#[tokio::test]
async fn ac11_d_url_without_a_host_has_no_warning() {
    let fx = load_fx().await;
    let o: LoadOptions = options_ctx(short().config, base_override("{{nope}}"));
    let plan = fx.plan(fx.ids.ok, &o).await.unwrap();
    assert!(
        remote_hosts(&plan.warnings).is_empty(),
        "{:?}",
        plan.warnings
    );
    assert_eq!(fx.server.count(), 0);
}
