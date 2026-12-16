//! MQTT requests skipped by runs, load tests, monitors and exports; SOAP requests sent
//! like HTTP.
//!
//! `team-api` (trusted) plus collection `Protocols`: `Sensors`, `Sensors 311`, `Sensors ws`
//! (`kind: mqtt`, pointing at the MQTT fixture broker, which records every packet) and
//! `CurrencyConverter`, `CurrencyConverter 12`, `CurrencyConverter file` (`kind: soap`,
//! `POST <soap fixture>/currency.asmx`, which records every request).

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Body, Diagnostic, EnvironmentSelection, ExportFormat, Id, Item, LoadConfig, LoadOptions,
    LoadThresholds, Monitor, MqttSpec, MqttSubscription, MqttVersion, MqttWill, RawLang, Request,
    RequestKind, RunOptions, RunRecordReport, RunReport, RunTarget, SavedPublish, Schedule,
    SnippetLang, SoapSpec, SoapVersion,
};
use sendrook_monitor::MonitorEngine;
use sendrook_test_support::mqtt::{self, MqttFixture, MqttOptions};
use sendrook_test_support::soap::{self, SoapFixture, SoapOptions};

use crate::support::ops::now_ms;
use crate::support::{Team, TeamOptions, collection, err_of, request, team_with, with_code};

const ACTION: &str = "http://example.test/currency/ConvertCurrency";

const ENVELOPE_11: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

const ENVELOPE_12: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

const MQTT_NAMES: [&str; 3] = ["Sensors", "Sensors 311", "Sensors ws"];
const SOAP_NAMES: [&str; 3] = [
    "CurrencyConverter",
    "CurrencyConverter 12",
    "CurrencyConverter file",
];

fn sensors(name: &str, url: String, version: MqttVersion, client_id: &str) -> Request {
    let mut r = request(name, "GET", &url);
    r.kind = RequestKind::Mqtt;
    r.mqtt = Some(MqttSpec {
        version,
        client_id: client_id.into(),
        keep_alive_s: Some(60),
        will: Some(MqttWill {
            topic: format!("devices/{client_id}/status"),
            payload: "offline".into(),
            qos: 1,
            retain: true,
        }),
        subscriptions: vec![MqttSubscription {
            filter: "sensors/#".into(),
            qos: 1,
        }],
        messages: vec![SavedPublish {
            name: "LED on".into(),
            topic: "sensors/led".into(),
            payload: "on".into(),
            format: Default::default(),
            qos: 1,
            retain: true,
        }],
        ..MqttSpec::default()
    });
    r
}

fn converter(name: &str, base: &str, wsdl: String, port: &str, version: SoapVersion) -> Request {
    let mut r = request(name, "POST", &format!("{base}/currency.asmx"));
    r.kind = RequestKind::Soap;
    let envelope = match version {
        SoapVersion::Soap11 => ENVELOPE_11,
        SoapVersion::Soap12 => ENVELOPE_12,
    };
    r.body = Body::raw(RawLang::Xml, envelope);
    r.soap = Some(SoapSpec {
        wsdl,
        service: "CurrencyConverter".into(),
        port: port.into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        ..SoapSpec::default()
    });
    r
}

struct Fx {
    t: Team,
    broker: MqttFixture,
    broker_ws: MqttFixture,
    soap: SoapFixture,
    protocols: Id,
    sensors: Id,
}

impl Fx {
    /// Nothing reached either broker.
    fn assert_no_mqtt(&self) {
        assert!(
            self.broker.packets().is_empty(),
            "{:?}",
            self.broker.packets()
        );
        assert!(
            self.broker_ws.packets().is_empty() && self.broker_ws.handshakes().is_empty(),
            "{:?} {:?}",
            self.broker_ws.packets(),
            self.broker_ws.handshakes()
        );
    }

    /// `POST /currency.asmx` requests the SOAP fixture recorded.
    fn soap_posts(&self) -> usize {
        (self.soap.requests().iter())
            .filter(|r| r.method == "POST" && r.path == "/currency.asmx")
            .count()
    }
}

async fn fixture() -> Fx {
    let broker = mqtt::spawn(MqttOptions::default());
    let broker_ws = mqtt::spawn(MqttOptions {
        ws: true,
        ..MqttOptions::default()
    });
    let soap = soap::spawn(SoapOptions::default());
    let base = soap.base();
    let s = sensors("Sensors", broker.url(), MqttVersion::V5, "sendrook-1");
    let s311 = sensors(
        "Sensors 311",
        broker.url(),
        MqttVersion::V311,
        "sendrook-311",
    );
    let sws = sensors("Sensors ws", broker_ws.url(), MqttVersion::V5, "sendrook-1");
    let wsdl = format!("{base}/currency.wsdl");
    let c11 = converter(
        "CurrencyConverter",
        &base,
        wsdl.clone(),
        "CurrencyConverterSoap",
        SoapVersion::Soap11,
    );
    let c12 = converter(
        "CurrencyConverter 12",
        &base,
        wsdl,
        "CurrencyConverterSoap12",
        SoapVersion::Soap12,
    );
    let cfile = converter(
        "CurrencyConverter file",
        &base,
        "wsdl/currency.wsdl".into(),
        "CurrencyConverterSoap",
        SoapVersion::Soap11,
    );
    let sensors_id = s.id;
    let mut protocols = None;
    let t = team_with(TeamOptions::default(), |ws, _| {
        let c = collection(
            "Protocols",
            [s, s311, sws, c11, c12, cfile]
                .into_iter()
                .map(Item::Request)
                .collect(),
        );
        protocols = Some(c.id);
        ws.collections.push(c);
    })
    .await;
    t.trust().await;
    Fx {
        t,
        broker,
        broker_ws,
        soap,
        protocols: protocols.unwrap(),
        sensors: sensors_id,
    }
}

/// Every diagnostic of a run report: the run error and each item's warnings and error.
fn diagnostics(report: &RunReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for item in report.iterations.iter().flat_map(|i| &i.items) {
        out.extend(item.warnings.iter().cloned());
        out.extend(item.error.iter().cloned());
    }
    out
}

/// `kind` of each `code` diagnostic, sorted.
fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = (with_code(list, code).into_iter())
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

/// One `mqtt` per MQTT request of `Protocols`.
fn three_mqtt() -> Vec<String> {
    vec!["mqtt".to_string(); 3]
}

/// Each MQTT item carries exactly one `run.kind_skipped {kind: "mqtt"}`; no SOAP item
/// carries any.
fn assert_items(report: &RunReport) {
    for item in report.iterations.iter().flat_map(|i| &i.items) {
        let skipped = kinds_of(&item.warnings, "run.kind_skipped");
        if MQTT_NAMES.contains(&item.name.as_str()) {
            assert_eq!(skipped, ["mqtt"], "{item:?}");
        } else {
            assert!(SOAP_NAMES.contains(&item.name.as_str()), "{item:?}");
            assert!(skipped.is_empty(), "{item:?}");
        }
    }
}

fn load_options() -> LoadOptions {
    LoadOptions {
        config: LoadConfig {
            vus: 1,
            rps: None,
            duration_ms: 300,
            ramp_up_ms: 0,
            no_limits: false,
        },
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: Default::default(),
    }
}

// ---------------------------------------------------------------- runs

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_ac16_f_run_skips_mqtt_and_sends_soap() {
    let fx = fixture().await;
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let report = (fx.t.engine)
        .run_collection(
            RunTarget::Item(fx.protocols),
            RunOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_items(&report);
    let all = diagnostics(&report);
    assert_eq!(kinds_of(&all, "run.kind_skipped"), three_mqtt(), "{all:?}");
    assert_eq!(report.totals.skipped, 3, "{:?}", report.totals);
    assert_eq!(fx.soap_posts(), 3, "{:?}", fx.soap.requests());
    fx.assert_no_mqtt();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_load_test_skips_mqtt_and_sends_soap() {
    let fx = fixture().await;
    let target = RunTarget::Item(fx.protocols);
    let plan = (fx.t.engine)
        .load_plan(target, &load_options())
        .await
        .unwrap();
    assert_eq!(
        kinds_of(&plan.warnings, "run.kind_skipped"),
        three_mqtt(),
        "{plan:?}"
    );
    let mut planned: Vec<&str> = plan.requests.iter().map(|r| r.name.as_str()).collect();
    planned.sort();
    assert_eq!(planned, SOAP_NAMES, "{plan:?}");

    let (tx, mut rx) = mpsc::channel(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let report = (fx.t.engine)
        .load_test(target, load_options(), tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(kinds_of(&report.warnings, "run.kind_skipped"), three_mqtt());
    assert!(fx.soap_posts() > 0, "{:?}", fx.soap.requests());
    fx.assert_no_mqtt();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_monitor_skips_mqtt_and_sends_soap() {
    let fx = fixture().await;
    let monitor = Monitor {
        id: Id::new(),
        workspace_id: fx.t.ws.id,
        root: fx.t.root().to_string_lossy().into_owned(),
        name: "Protocols".into(),
        target: RunTarget::Item(fx.protocols),
        target_path: "protocols".into(),
        environment: Some("Development".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let ran = fx.t.engine.run_monitor(&monitor, now_ms()).await.unwrap();
    assert!(ran.recorded, "{ran:?}");
    let record = fx.t.engine.run_history_get(ran.summary.id).await.unwrap();
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("no collection report: {record:?}");
    };
    assert_items(&report);
    assert_eq!(
        kinds_of(&diagnostics(&report), "run.kind_skipped"),
        three_mqtt()
    );
    assert_eq!(report.totals.skipped, 3, "{:?}", report.totals);
    assert_eq!(fx.soap_posts(), 3, "{:?}", fx.soap.requests());
    fx.assert_no_mqtt();
}

// ---------------------------------------------------------------- export

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_collection_exports_skip_mqtt() {
    let fx = fixture().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = (fx.t.engine)
            .export_items(fx.protocols, format)
            .await
            .unwrap();
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            three_mqtt(),
            "{format:?}: {:?}",
            exported.warnings
        );
        assert!(
            !exported.text.contains("Sensors"),
            "{format:?}: an MQTT item in\n{}",
            exported.text
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_curl_and_snippets_of_mqtt_unsupported() {
    let fx = fixture().await;
    for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
        let e = err_of(
            (fx.t.engine)
                .export_snippet(fx.sensors, lang, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(e.code(), "export.kind_unsupported", "{lang:?}: {e:?}");
        assert_eq!(
            e.args().get("kind").map(String::as_str),
            Some("mqtt"),
            "{lang:?}"
        );
    }
}
