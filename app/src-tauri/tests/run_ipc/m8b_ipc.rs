//! MQTT and SOAP over IPC against the engine fixtures: `session_publish` /
//! `session_subscribe` / `session_unsubscribe` on a live `Sensors` tab and its
//! `session://<tab>` events, the commands a session kind does not support, and
//! `soap_operations` / `soap_envelope` on `CurrencyConverter`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_engine::fixture::mqtt::{self, MqttFixture, MqttOptions, MqttRecord};
use sendrook_engine::fixture::sio::{self, SioOptions};
use sendrook_engine::fixture::soap::{self, SoapFixture, SoapOptions};
use sendrook_grpc::fixture::FixtureOptions;
use sendrook_model::{
    Extra, GrpcSource, GrpcSpec, Id, McpCall, McpCallKind, McpSpec, McpTransport, MqttSubscription,
    Request, RequestKind, SoapSpec, to_yaml,
};
use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

/// Workspace `mqtt-soap-api` open and trusted in `main`: `Sensors` (MQTT on the
/// broker, subscribed to `sensors/#`), `Bare` (MQTT, no subscription),
/// `CurrencyConverter` (SOAP on `<soap>/currency.wsdl`), `Missing WSDL` (SOAP on
/// `<soap>/missing.wsdl`), then the `extra` requests.
struct Fx {
    h: Harness,
    broker: MqttFixture,
    soap: SoapFixture,
    sensors: Id,
    bare: Id,
    currency: Id,
    missing: Id,
    extra: Vec<Id>,
    _dir: tempfile::TempDir,
}

fn mqtt_request(name: &str, url: &str, subscribe: bool) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Mqtt);
    r.url = url.into();
    let spec = r.mqtt.as_mut().unwrap();
    spec.client_id = format!("ipc-{}", Id::new());
    if subscribe {
        spec.subscriptions = vec![MqttSubscription {
            filter: "sensors/#".into(),
            qos: 1,
        }];
    }
    r
}

fn soap_request(name: &str, base: &str, wsdl: &str) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Soap);
    r.url = format!("{base}/currency.asmx");
    r.soap = Some(SoapSpec {
        wsdl: format!("{base}{wsdl}"),
        service: "CurrencyConverter".into(),
        port: "CurrencyConverterSoap".into(),
        operation: "ConvertCurrency".into(),
        ..SoapSpec::default()
    });
    r
}

fn request(name: &str, kind: RequestKind, url: &str) -> Request {
    let mut r = Request::new_of_kind(name, kind);
    r.url = url.into();
    r
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn fx(extra: Vec<Request>) -> Fx {
    let broker = mqtt::spawn(MqttOptions::default());
    let soap = soap::spawn(SoapOptions::default());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mqtt-soap-api");
    let ws = format!(
        "id: {}\nname: mqtt-soap-api\nformat_version: 10\n",
        Id::new()
    );
    write(&root, "sendrook.yaml", &ws);
    let col = format!("id: {}\nname: Protocols\n", Id::new());
    write(&root, "collections/protocols/_collection.yaml", &col);
    let base = soap.base();
    let mut all = vec![
        mqtt_request("Sensors", &broker.url(), true),
        mqtt_request("Bare", &broker.url(), false),
        soap_request("CurrencyConverter", &base, "/currency.wsdl"),
        soap_request("Missing WSDL", &base, "/missing.wsdl"),
    ];
    all.extend(extra);
    for (i, r) in all.iter().enumerate() {
        let file = format!("collections/protocols/r{i}.req.yaml");
        write(&root, &file, &to_yaml(r).unwrap());
    }
    let h = harness();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let ids: Vec<Id> = all.iter().map(|r| r.id).collect();
    Fx {
        h,
        broker,
        soap,
        sensors: ids[0],
        bare: ids[1],
        currency: ids[2],
        missing: ids[3],
        extra: ids[4..].to_vec(),
        _dir: dir,
    }
}

impl Fx {
    /// `main` listens on `session://<tab>` of a fresh tab, opens `request` there and
    /// waits for an `open` or `ready` event; the tab and its events.
    fn open(&self, request: Id) -> (String, Arc<Mutex<Vec<Value>>>) {
        let tab = run_id();
        let events = record(&self.h.main, &format!("session://{tab}"));
        let args = json!({ "tabId": tab, "id": request, "promptAnswers": {}, "remember": false });
        assert_eq!(ok(&self.h.main, "session_open", args), Value::Null);
        wait_until(|| {
            (events.lock().unwrap())
                .iter()
                .any(|e| e["type"] == "open" || e["type"] == "ready")
        });
        (tab, events)
    }

    /// The first packet the broker recorded that matches `pred` (waits for it).
    fn packet(&self, pred: impl Fn(&MqttRecord) -> bool) -> MqttRecord {
        wait_until(|| self.broker.packets().iter().any(&pred));
        self.broker.packets().into_iter().find(pred).unwrap()
    }
}

fn publish_args(tab: &str) -> Value {
    json!({ "tabId": tab, "publish": {
        "topic": "sensors/led",
        "payload": { "format": "text", "text": "on" },
        "qos": 1,
        "retain": true
    } })
}

fn subscribe_args(tab: &str) -> Value {
    json!({ "tabId": tab, "subscribe": { "filter": "sensors/#", "qos": 1 } })
}

fn unsubscribe_args(tab: &str) -> Value {
    json!({ "tabId": tab, "filter": "sensors/#" })
}

fn assert_unsupported(e: &Value, cmd: &str) {
    assert_eq!(e["code"], "session.cmd_unsupported", "{e}");
    assert_eq!(e["detail"]["cmd"], cmd, "{e}");
}

/// Index of the first event matching `pred`, once there is one.
fn index_of(events: &Arc<Mutex<Vec<Value>>>, pred: impl Fn(&Value) -> bool) -> usize {
    wait_until(|| events.lock().unwrap().iter().any(&pred));
    events.lock().unwrap().iter().position(pred).unwrap()
}

/// The broker's PUBACK row (not the client's ack of a retained delivery).
fn is_puback(e: &Value) -> bool {
    e["type"] == "message" && e["event"] == "PUBACK" && e["dir"] == "received"
}

// ---------------------------------------------------------------- MQTT

#[test]
fn ac15_a_publish_reaches_the_broker_and_the_owner_gets_the_row_then_the_puback() {
    let fx = fx(vec![]);
    let (tab, events) = fx.open(fx.sensors);
    assert_eq!(
        ok(&fx.h.main, "session_publish", publish_args(&tab)),
        Value::Null
    );
    let sent = fx.packet(|p| p.packet == "PUBLISH" && p.topic.as_deref() == Some("sensors/led"));
    assert_eq!(sent.payload, b"on", "{sent:?}");
    assert_eq!(sent.qos, Some(1), "{sent:?}");
    assert!(sent.retain, "{sent:?}");

    let row = index_of(&events, |e| {
        e["type"] == "message" && e["topic"] == "sensors/led"
    });
    let ack = index_of(&events, is_puback);
    let all = events.lock().unwrap().clone();
    assert!(row < ack, "{all:?}");
    assert!(all[ack]["packet_id"].is_u64(), "{}", all[ack]);
    let id = sent.packet_id.map(u64::from);
    assert_eq!(all[ack]["packet_id"].as_u64(), id, "{all:?}");
}

#[test]
fn ac15_b_subscribe_and_unsubscribe_reach_the_broker() {
    let fx = fx(vec![]);
    let (tab, _events) = fx.open(fx.bare);
    assert_eq!(
        ok(&fx.h.main, "session_subscribe", subscribe_args(&tab)),
        Value::Null
    );
    let sub = fx.packet(|p| p.packet == "SUBSCRIBE");
    assert_eq!(sub.filters, [("sensors/#".to_owned(), 1)], "{sub:?}");
    assert_eq!(
        ok(&fx.h.main, "session_unsubscribe", unsubscribe_args(&tab)),
        Value::Null
    );
    let unsub = fx.packet(|p| p.packet == "UNSUBSCRIBE");
    let filters: Vec<&str> = unsub.filters.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(filters, ["sensors/#"], "{unsub:?}");
}

#[test]
fn ac15_c_mqtt_commands_on_websocket_and_socketio_tabs_are_cmd_unsupported() {
    let server = sio::spawn(SioOptions::default());
    let ws_url = format!("ws://{}/socket.io/?EIO=4&transport=websocket", server.addr);
    let fx = fx(vec![
        request("Socket", RequestKind::Websocket, &ws_url),
        request("SIO root", RequestKind::Socketio, &server.url("")),
    ]);
    for id in fx.extra.clone() {
        let (tab, _events) = fx.open(id);
        for (cmd, args, name) in [
            ("session_publish", publish_args(&tab), "publish"),
            ("session_subscribe", subscribe_args(&tab), "subscribe"),
            ("session_unsubscribe", unsubscribe_args(&tab), "unsubscribe"),
        ] {
            assert_unsupported(&err(&fx.h.main, cmd, args), name);
        }
    }
}

#[test]
fn ac15_c_mqtt_commands_on_a_tab_without_session_are_not_open() {
    let fx = fx(vec![]);
    let tab = run_id();
    for (cmd, args) in [
        ("session_publish", publish_args(&tab)),
        ("session_subscribe", subscribe_args(&tab)),
        ("session_unsubscribe", unsubscribe_args(&tab)),
    ] {
        let e = err(&fx.h.main, cmd, args);
        assert_eq!(e["code"], "session.not_open", "{cmd}: {e}");
    }
}

#[test]
fn ac15_d_emit_and_send_on_an_mqtt_tab_are_cmd_unsupported() {
    let fx = fx(vec![]);
    let (tab, _events) = fx.open(fx.sensors);
    let emit = json!({ "event": "join", "args": "[\"ops\"]", "ack": false });
    let e = err(
        &fx.h.main,
        "session_emit",
        json!({ "tabId": tab, "emit": emit }),
    );
    assert_unsupported(&e, "emit");
    let message = json!({ "format": "text", "text": "on" });
    let e = err(
        &fx.h.main,
        "session_send",
        json!({ "tabId": tab, "message": message }),
    );
    assert_unsupported(&e, "send");
}

#[test]
fn ac15_d_publish_on_grpc_and_mcp_sessions_is_cmd_unsupported_and_they_stay_open() {
    let grpc = sendrook_grpc::fixture::spawn(FixtureOptions::default());
    let mcp = sendrook_mcp::fixture::http();
    let mut chat = request(
        "Greeter.Chat",
        RequestKind::Grpc,
        &format!("grpc://{}", grpc.addr),
    );
    chat.grpc = Some(GrpcSpec {
        source: GrpcSource::Reflection,
        method: "helloworld.Greeter/Chat".into(),
        message: String::new(),
        extra: Extra::new(),
    });
    let mcp_url = format!("{}/mcp", mcp.base_url);
    let mut tools = request("Remote tools", RequestKind::Mcp, &mcp_url);
    tools.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: Some(McpCall {
            kind: McpCallKind::Tool,
            name: "search_files".into(),
            arguments: "{}".into(),
        }),
        extra: Extra::new(),
    });
    let fx = fx(vec![chat, tools]);
    for id in fx.extra.clone() {
        let (tab, events) = fx.open(id);
        assert_unsupported(
            &err(&fx.h.main, "session_publish", publish_args(&tab)),
            "publish",
        );
        let again = json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false });
        let busy = err(&fx.h.main, "session_open", again);
        assert_eq!(busy["code"], "session.busy", "session closed: {busy}");
        let all = events.lock().unwrap().clone();
        assert!(!all.iter().any(|e| e["type"] == "closed"), "{all:?}");
        ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    }
}

#[test]
fn ac15_h_a_second_window_gets_no_session_event_of_main_s_mqtt_tab() {
    let fx = fx(vec![]);
    let target = json!({ "type": "request", "request_id": fx.currency });
    let receipt = ok(&fx.h.main, "window_open", json!({ "target": target }));
    let label = receipt["label"].as_str().unwrap();
    let other = fx.h.main.app_handle().get_webview_window(label).unwrap();
    let tab = run_id();
    let elsewhere = record(&other, &format!("session://{tab}"));
    let events = record(&fx.h.main, &format!("session://{tab}"));
    let args = json!({ "tabId": tab, "id": fx.sensors, "promptAnswers": {}, "remember": false });
    ok(&fx.h.main, "session_open", args);
    ok(&fx.h.main, "session_publish", publish_args(&tab));
    index_of(&events, is_puback);
    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    index_of(&events, |e| e["type"] == "closed");
    thread::sleep(Duration::from_millis(200));
    let stray = elsewhere.lock().unwrap().clone();
    assert!(
        stray.is_empty(),
        "events reached the other window: {stray:?}"
    );
}

// ---------------------------------------------------------------- SOAP

#[test]
fn ac15_e_soap_operations_lists_one_service_with_two_ports() {
    let fx = fx(vec![]);
    let args = json!({ "id": fx.currency, "refresh": false, "draft": null });
    let services = ok(&fx.h.main, "soap_operations", args);
    let list = services["services"].as_array().expect("services array");
    assert_eq!(list.len(), 1, "{services}");
    assert_eq!(list[0]["name"], "CurrencyConverter", "{services}");
    let mut ports: Vec<&str> = (list[0]["ports"].as_array().expect("ports array"))
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    ports.sort_unstable();
    assert_eq!(
        ports,
        ["CurrencyConverterSoap", "CurrencyConverterSoap12"],
        "{services}"
    );
}

#[test]
fn ac15_e_missing_wsdl_is_wsdl_fetch_failed_with_location_and_status() {
    let fx = fx(vec![]);
    let args = json!({ "id": fx.missing, "refresh": false, "draft": null });
    let e = err(&fx.h.main, "soap_operations", args);
    assert_eq!(e["code"], "soap.wsdl_fetch_failed", "{e}");
    let location = format!("{}/missing.wsdl", fx.soap.base());
    assert_eq!(e["detail"]["location"], location, "{e}");
    assert_eq!(e["detail"]["status"], "404", "{e}");
}

#[test]
fn ac15_f_soap_envelope_returns_the_sample_envelope_of_convert_currency() {
    let fx = fx(vec![]);
    let args = json!({
        "id": fx.currency,
        "service": "CurrencyConverter",
        "port": "CurrencyConverterSoap",
        "operation": "ConvertCurrency",
        "draft": null
    });
    let r = ok(&fx.h.main, "soap_envelope", args);
    let envelope = r.as_str().expect("envelope string");
    for part in [
        "<soap:Envelope",
        "xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\"",
        "xmlns:tns=\"http://example.test/currency\"",
        "<tns:From></tns:From>",
        "<tns:To></tns:To>",
        "<tns:Amount>0</tns:Amount>",
        "<tns:Mode>half_up</tns:Mode>",
        "<tns:Live>false</tns:Live>",
        "<tns:At>1970-01-01T00:00:00Z</tns:At>",
    ] {
        assert!(envelope.contains(part), "no {part} in:\n{envelope}");
    }
    assert!(!envelope.contains("soap:Header"), "{envelope}");
    assert_eq!(envelope.matches("<tns:Parent/>").count(), 1, "{envelope}");
    let lines: Vec<&str> = envelope.lines().map(str::trim).collect();
    let note = (lines.iter())
        .position(|l| l.starts_with("<tns:Note>") || l.starts_with("<tns:Note/>"))
        .unwrap_or_else(|| panic!("no <tns:Note>:\n{envelope}"));
    assert_eq!(lines[note - 1], "<!-- optional -->", "{envelope}");
}
