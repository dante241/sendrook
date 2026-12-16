//! AC-16.b–e, g: `Engine::send` refuses MQTT; runner, load and monitor skip it and send
//! SOAP; exports skip or refuse MQTT. (AC-16.a, f: `sendrook-cli` `m8b::cli`.)

use std::fs;
use std::time::Duration;

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Diagnostic, EnvironmentSelection, ExportFormat, Id, LoadConfig, LoadOptions, LoadThresholds,
    Monitor, RunOptions, RunReport, RunTarget, Schedule, SendContext, SnippetLang,
};
use sendrook_monitor::MonitorEngine;

use super::support::*;

pub fn run_options() -> RunOptions {
    RunOptions {
        context: SendContext::default(),
        iterations: None,
        data: None,
        delay_ms: 0,
        stop_on_failure: false,
        folders: vec![],
        requests: None,
    }
}

pub fn diagnostics(report: &RunReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for it in &report.iterations {
        for item in &it.items {
            out.extend(item.warnings.iter().cloned());
            out.extend(item.error.iter().cloned());
        }
    }
    out
}

fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = with_code(list, code)
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

fn three_mqtt() -> Vec<String> {
    vec!["mqtt".to_string(); 3]
}

pub async fn run(fx: &Fx) -> RunReport {
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    fx.engine
        .run_collection(
            RunTarget::Item(fx.ids.protocols),
            run_options(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap()
}

fn posts(fx: &Fx) -> usize {
    fx.soap_hits("POST", "/currency.asmx").len()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_send_refuses_mqtt_without_connecting() {
    let fx = fx().await;
    let (code, args) = err_of(
        fx.engine
            .execute(
                fx.ids.sensors,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await,
    );
    assert_eq!(code, "send.kind_unsupported");
    assert_eq!(arg(&args, "kind"), Some("mqtt"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.mqtt.packets().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_runner_skips_mqtt_and_sends_soap() {
    let fx = fx().await;
    let report = run(&fx).await;
    let all = diagnostics(&report);
    assert_eq!(kinds_of(&all, "run.kind_skipped"), three_mqtt());
    assert_eq!(report.totals.skipped, 3);
    assert_eq!(posts(&fx), 3);
    assert!(fx.mqtt.packets().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_load_and_monitor_skip_mqtt_send_soap() {
    let fx = fx().await;
    let plan = fx
        .engine
        .load_plan(
            RunTarget::Item(fx.ids.protocols),
            &LoadOptions {
                config: LoadConfig {
                    vus: 1,
                    rps: None,
                    duration_ms: 1000,
                    ramp_up_ms: 0,
                    no_limits: false,
                },
                thresholds: LoadThresholds::default(),
                folders: vec![],
                context: SendContext::default(),
            },
        )
        .await
        .unwrap_or_else(|e| panic!("load plan failed: {} {:?}", e.code(), e.args()));
    assert_eq!(plan.requests.len(), 3, "{:?}", plan.requests);
    assert_eq!(kinds_of(&plan.warnings, "run.kind_skipped"), three_mqtt());

    let monitor = Monitor {
        id: Id::new(),
        workspace_id: fx.model.id,
        root: fx.root.to_string_lossy().into_owned(),
        name: "Protocols".into(),
        target: RunTarget::Item(fx.ids.protocols),
        target_path: "protocols".into(),
        environment: Some("Local".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let _ = fx.engine.run_monitor(&monitor, 0).await;
    assert_eq!(posts(&fx), 3);
    assert!(fx.mqtt.packets().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_exports_skip_or_refuse_mqtt() {
    let fx = fx().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = fx
            .engine
            .export_items(fx.ids.protocols, format)
            .await
            .unwrap();
        assert!(!exported.text.contains("{{mqttUrl}}"), "{format:?}");
        assert!(!exported.text.contains("Sensors"), "{format:?}");
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            three_mqtt(),
            "{format:?}"
        );
    }
    for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
        let (code, args) = err_of(
            fx.engine
                .export_snippet(fx.ids.sensors, lang, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(code, "export.kind_unsupported", "{lang:?}");
        assert_eq!(arg(&args, "kind"), Some("mqtt"));
    }
}

#[test]
fn ac16_g_kind_skipped_text_names_soap() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales");
    for (lang, words) in [
        ("en", ["HTTP", "GraphQL", "SOAP"]),
        ("vi", ["HTTP", "GraphQL", "SOAP"]),
    ] {
        let text = fs::read_to_string(format!("{root}/{lang}/errors.ftl")).unwrap();
        let line = text
            .lines()
            .find(|l| l.starts_with("run-kind_skipped ="))
            .unwrap_or_else(|| panic!("{lang}: no run-kind_skipped"));
        for w in words {
            assert!(line.contains(w), "{lang}: {line}");
        }
    }
}
