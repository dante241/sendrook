//! Fixture of the MQTT / SOAP app suite: workspace `mqtt-soap-api` (environment `Local`
//! selected, collection `Protocols` with `Sensors`, `Sensors 311`, `Sensors ws`,
//! `CurrencyConverter`, `CurrencyConverter 12`, `CurrencyConverter file`, the WSDL sample
//! copied to `wsdl/`) written in the on-disk layout of a temp folder over the engine
//! fixtures (`sendrook_engine::fixture::{mqtt, soap}`), opened and trusted through IPC on
//! the app's `MockRuntime` harness. The app has no secret store, so `brokerPass` is the
//! plain value `plain-pass`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::fixture::mqtt::{self, MqttFixture, MqttOptions, MqttRecord};
use sendrook_engine::fixture::soap::{self, SoapFixture, SoapOptions};
use sendrook_model::{
    Auth, BasicAuth, Body, Collection, Environment, Extra, Id, MqttSpec, MqttSubscription,
    MqttVersion, MqttWill, RawLang, Request, RequestKind, RequestSettings, SavedPublish, SoapSpec,
    SoapVersion, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::{Listener, Manager};

pub use crate::support::{AppFx, Window, app, err, ok, permissions, read};

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Value of `brokerPass` (a plain variable in the app suite).
pub const BROKER_PASS: &str = "plain-pass";
pub const DEVICE: &str = "sendrook-1";
pub const ACTION: &str = "http://example.test/currency/ConvertCurrency";

pub const SENSORS_FILE: &str = "collections/protocols/sensors.req.yaml";
pub const SENSORS_311_FILE: &str = "collections/protocols/sensors-311.req.yaml";
pub const SENSORS_WS_FILE: &str = "collections/protocols/sensors-ws.req.yaml";
pub const CURRENCY_FILE: &str = "collections/protocols/currency-converter.req.yaml";
pub const CURRENCY_12_FILE: &str = "collections/protocols/currency-converter-12.req.yaml";
pub const CURRENCY_FILE_FILE: &str = "collections/protocols/currency-converter-file.req.yaml";

// ---------------------------------------------------------------- requests

pub fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

/// `Sensors` of the fixture: Basic `sensor` / `{{brokerPass}}`, will, `sensors/#` QoS 1,
/// saved `LED on`.
pub fn sensors(name: &str, url: &str) -> Request {
    let mut r = request(name, RequestKind::Mqtt, "GET", url);
    r.auth = Auth::Basic(BasicAuth {
        username: "sensor".into(),
        password: "{{brokerPass}}".into(),
        extra: Extra::new(),
    });
    r.mqtt = Some(MqttSpec {
        client_id: "{{device}}".into(),
        keep_alive_s: Some(60),
        will: Some(MqttWill {
            topic: "devices/{{device}}/status".into(),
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

/// A `kind: mqtt` request on `{{mqttUrl}}` with no subscription and no auth.
pub fn bare_mqtt(name: &str) -> Request {
    let mut r = request(name, RequestKind::Mqtt, "GET", "{{mqttUrl}}");
    r.auth = Auth::None;
    r.mqtt = Some(MqttSpec {
        client_id: format!("bare-{}", Id::new()),
        ..MqttSpec::default()
    });
    r
}

/// The 1.1 envelope of `ConvertCurrency` from `USD` to `EUR`, amount `10`.
pub const ENVELOPE_11: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:tns="http://example.test/currency">
  <soap:Body>
    <tns:ConvertCurrency>
      <tns:From>USD</tns:From>
      <tns:To>EUR</tns:To>
      <tns:Amount>10</tns:Amount>
    </tns:ConvertCurrency>
  </soap:Body>
</soap:Envelope>
"#;

/// The 1.2 envelope of `ConvertCurrency` from `USD` to `EUR`, amount `10`.
pub const ENVELOPE_12: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" xmlns:tns="http://example.test/currency">
  <soap:Body>
    <tns:ConvertCurrency>
      <tns:From>USD</tns:From>
      <tns:To>EUR</tns:To>
      <tns:Amount>10</tns:Amount>
    </tns:ConvertCurrency>
  </soap:Body>
</soap:Envelope>
"#;

/// A `kind: soap` request `POST {{soapBase}}/currency.asmx` on WSDL `wsdl`.
pub fn soap_request(name: &str, wsdl: &str, port: &str, version: SoapVersion) -> Request {
    let mut r = request(
        name,
        RequestKind::Soap,
        "POST",
        "{{soapBase}}/currency.asmx",
    );
    r.body = Body::Raw {
        lang: RawLang::Xml,
        text: match version {
            SoapVersion::Soap11 => ENVELOPE_11,
            SoapVersion::Soap12 => ENVELOPE_12,
        }
        .into(),
        extra: Extra::new(),
    };
    r.soap = Some(SoapSpec {
        wsdl: wsdl.into(),
        service: "CurrencyConverter".into(),
        port: port.into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        extra: Extra::new(),
    });
    r
}

// ---------------------------------------------------------------- mqtt-soap-api

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub ws: Id,
    pub local: Id,
    pub protocols: Id,
    pub sensors: Id,
    pub sensors_311: Id,
    pub sensors_ws: Id,
    pub currency: Id,
    pub currency_12: Id,
    pub currency_file: Id,
}

struct Urls {
    mqtt: String,
    mqtt_ws: String,
    soap: String,
}

/// Writes `mqtt-soap-api` under `dir`; `extra` requests go to `Protocols` after the others.
fn write_workspace(dir: &Path, urls: &Urls, extra: &[Request]) -> (PathBuf, Ids) {
    let root = dir.join("mqtt-soap-api");
    let ws = Id::new();
    write(
        &root,
        "sendrook.yaml",
        &format!("id: {ws}\nname: mqtt-soap-api\nformat_version: 10\n"),
    );
    let protocols = Collection {
        id: Id::new(),
        name: "Protocols".into(),
        auth: Auth::None,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![],
        scripts: Default::default(),
        extra: Extra::new(),
    };
    write(
        &root,
        "collections/protocols/_collection.yaml",
        &to_yaml(&protocols).unwrap(),
    );

    let sensors_r = sensors("Sensors", "{{mqttUrl}}");
    let mut sensors_311 = sensors("Sensors 311", "{{mqttUrl}}");
    {
        let spec = sensors_311.mqtt.as_mut().unwrap();
        spec.version = MqttVersion::V311;
        spec.client_id = "sendrook-311".into();
    }
    let sensors_ws = sensors("Sensors ws", "{{mqttWsUrl}}");
    let currency = soap_request(
        "CurrencyConverter",
        "{{soapBase}}/currency.wsdl",
        "CurrencyConverterSoap",
        SoapVersion::Soap11,
    );
    let currency_12 = soap_request(
        "CurrencyConverter 12",
        "{{soapBase}}/currency.wsdl",
        "CurrencyConverterSoap12",
        SoapVersion::Soap12,
    );
    let currency_file = soap_request(
        "CurrencyConverter file",
        "wsdl/currency.wsdl",
        "CurrencyConverterSoap",
        SoapVersion::Soap11,
    );
    for (file, r) in [
        (SENSORS_FILE, &sensors_r),
        (SENSORS_311_FILE, &sensors_311),
        (SENSORS_WS_FILE, &sensors_ws),
        (CURRENCY_FILE, &currency),
        (CURRENCY_12_FILE, &currency_12),
        (CURRENCY_FILE_FILE, &currency_file),
    ] {
        write(&root, file, &to_yaml(r).unwrap());
    }
    for (i, r) in extra.iter().enumerate() {
        write(
            &root,
            &format!("collections/protocols/extra-{i}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    for (file, text) in [
        ("currency.wsdl", sendrook_soap::fixture::CURRENCY_WSDL),
        ("types.xsd", sendrook_soap::fixture::TYPES_XSD),
        ("common.xsd", sendrook_soap::fixture::COMMON_XSD),
    ] {
        write(
            &root,
            &format!("wsdl/{file}"),
            &text.replace("{{address}}", &urls.soap),
        );
    }

    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("mqttUrl", &urls.mqtt),
            var("mqttWsUrl", &urls.mqtt_ws),
            var("soapBase", &urls.soap),
            var("device", DEVICE),
            var("brokerPass", BROKER_PASS),
        ],
        extra: Extra::new(),
    };
    write(
        &root,
        "environments/local.env.yaml",
        &to_yaml(&local).unwrap(),
    );
    write(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", local.id),
    );
    let ids = Ids {
        ws,
        local: local.id,
        protocols: protocols.id,
        sensors: sensors_r.id,
        sensors_311: sensors_311.id,
        sensors_ws: sensors_ws.id,
        currency: currency.id,
        currency_12: currency_12.id,
        currency_file: currency_file.id,
    };
    (root, ids)
}

// ---------------------------------------------------------------- app fixture

/// The app with `mqtt-soap-api` open and trusted in `main`, over its own servers.
pub struct MqttSoapFx {
    pub h: AppFx,
    pub ids: Ids,
    /// Ids of the `extra` requests, in order.
    pub extra: Vec<Id>,
    pub root: PathBuf,
    pub broker: MqttFixture,
    pub broker_ws: MqttFixture,
    pub soap: SoapFixture,
    _dir: tempfile::TempDir,
}

/// `mqtt-soap-api` over default fixtures, no extra request.
pub fn fx() -> MqttSoapFx {
    fx_with(|_| Vec::new())
}

/// `mqtt-soap-api` with the requests `extra(soap_base)` appended to `Protocols`.
pub fn fx_with(extra: impl FnOnce(&str) -> Vec<Request>) -> MqttSoapFx {
    let broker = mqtt::spawn(MqttOptions::default());
    let broker_ws = mqtt::spawn(MqttOptions {
        ws: true,
        ..MqttOptions::default()
    });
    let soap = soap::spawn(SoapOptions::default());
    let dir = tempfile::tempdir().unwrap();
    let urls = Urls {
        mqtt: broker.url(),
        mqtt_ws: broker_ws.url(),
        soap: soap.base(),
    };
    let extra = extra(&urls.soap);
    let (root, ids) = write_workspace(dir.path(), &urls, &extra);
    let h = app();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    MqttSoapFx {
        h,
        ids,
        extra: extra.iter().map(|r| r.id).collect(),
        root,
        broker,
        broker_ws,
        soap,
        _dir: dir,
    }
}

impl MqttSoapFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// Makes `tab` (showing `request`) the one tab of `main`'s saved state.
    pub fn own_tab(&self, tab: &str, request: Id) {
        ok(
            self.main(),
            "workspace_local_set",
            json!({ "state": {
                "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
                "active_tab": tab, "secondary_tab": null, "focused_pane": "primary"
            } }),
        );
    }

    /// `main` listens on `session://<tab>` then opens `request` there.
    pub fn open(&self, tab: &str, request: Id) -> Sink {
        self.own_tab(tab, request);
        let events = on_window(self.main(), &format!("session://{tab}"));
        let r = ok(self.main(), "session_open", send_args(tab, request));
        assert_eq!(r, Value::Null);
        events
    }

    /// A second window, opened from `main` onto `request`.
    pub fn other_window(&self, request: Id) -> Window {
        let receipt = ok(
            self.main(),
            "window_open",
            json!({ "target": { "type": "request", "request_id": request } }),
        );
        let label = receipt["label"].as_str().unwrap().to_owned();
        let until = Instant::now() + WAIT;
        loop {
            if let Some(w) = self.h.app.get_webview_window(&label) {
                return w;
            }
            assert!(Instant::now() < until, "window {label} was not created");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits (≤ 5 s) for a client packet of the plain broker matching `pred`; returns it.
    pub fn packet(&self, what: &str, pred: impl Fn(&MqttRecord) -> bool) -> MqttRecord {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(p) = self.broker.packets().into_iter().find(|p| pred(p)) {
                return p;
            }
            assert!(
                Instant::now() < until,
                "no {what} packet in {:?}",
                self.broker.packets()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(v) = self.all().into_iter().find(|v| pred(v)) {
                return v;
            }
            assert!(
                Instant::now() < until,
                "no {what} event in {:?}",
                self.all()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits for the event of `type`.
    pub fn wait_type(&self, ty: &str) -> Value {
        self.wait(ty, |v| v["type"] == ty)
    }

    /// Index of the first event matching `pred` (≤ 5 s).
    pub fn position(&self, what: &str, pred: impl Fn(&Value) -> bool) -> usize {
        let hit = self.wait(what, &pred);
        self.all().iter().position(|v| *v == hit).unwrap()
    }
}

pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    Sink(sink)
}

/// A fresh opaque tab id, as the UI makes one.
pub fn tab_id() -> String {
    format!("tab-{}", Id::new())
}

pub fn send_args(tab: &str, id: Id) -> Value {
    json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false })
}

/// `code` of an IPC error value.
pub fn code(e: &Value) -> String {
    e["code"].as_str().unwrap_or_default().to_owned()
}
