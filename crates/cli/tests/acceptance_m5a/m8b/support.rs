//! The `mqtt-soap-api` workspace of the "Fixture chung" for the CLI, written after
//! `sendrook init mqtt-soap-api` (a workspace created on this machine is trusted): env
//! `Local` (`mqttUrl`, `mqttWsUrl`, `soapBase`, `device` = `sendrook-1`, plain variable
//! `brokerPass` = `plain-pass`), collection `Protocols` with `Sensors`, `Sensors 311`,
//! `Sensors ws`, `CurrencyConverter`, `CurrencyConverter 12`, `CurrencyConverter file`
//! and the sample WSDL in `wsdl/`, against `sendrook_engine::fixture::{mqtt, soap}`.
//! HOME and the data folders point into temp dirs.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::fixture::mqtt::{self, MqttFixture, MqttOptions};
use sendrook_engine::fixture::soap::{self, SoapFixture, SoapOptions};
use sendrook_model::{
    Auth, BasicAuth, Body, Environment, Extra, Id, MessageFormat, MqttSpec, MqttSubscription,
    MqttVersion, MqttWill, RawLang, Request, RequestKind, RequestSettings, SavedPublish, SoapSpec,
    SoapVersion, Variable, to_yaml,
};
use sendrook_soap::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD};
use tempfile::TempDir;

pub const SENSORS_FILE: &str = "collections/protocols/sensors.req.yaml";
pub const SENSORS_311_FILE: &str = "collections/protocols/sensors-311.req.yaml";
pub const SENSORS_WS_FILE: &str = "collections/protocols/sensors-ws.req.yaml";
pub const CURRENCY_FILE: &str = "collections/protocols/currency-converter.req.yaml";
pub const CURRENCY_12_FILE: &str = "collections/protocols/currency-converter-12.req.yaml";
pub const CURRENCY_FILE_FILE: &str = "collections/protocols/currency-converter-file.req.yaml";

pub const ACTION: &str = "http://example.test/currency/ConvertCurrency";
const TNS: &str = "http://example.test/currency";
const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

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

fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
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
        scripts: Default::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

fn sensors(name: &str, url: &str, version: MqttVersion, client_id: &str) -> Request {
    let mut r = request(name, RequestKind::Mqtt, "GET", url);
    r.auth = Auth::Basic(BasicAuth {
        username: "sensor".into(),
        password: "{{brokerPass}}".into(),
        extra: Extra::new(),
    });
    r.mqtt = Some(MqttSpec {
        version,
        client_id: client_id.into(),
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
            format: MessageFormat::Text,
            qos: 1,
            retain: true,
        }],
        ..MqttSpec::default()
    });
    r
}

/// The `ConvertCurrency` envelope of `version` with `From`, `To`, `Amount`.
pub fn envelope(version: SoapVersion, from: &str, to: &str, amount: &str) -> String {
    let ns = match version {
        SoapVersion::Soap11 => SOAP11_NS,
        SoapVersion::Soap12 => SOAP12_NS,
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <soap:Envelope xmlns:soap=\"{ns}\" xmlns:tns=\"{TNS}\">\n  <soap:Body>\n    \
         <tns:ConvertCurrency>\n      <tns:From>{from}</tns:From>\n      \
         <tns:To>{to}</tns:To>\n      <tns:Amount>{amount}</tns:Amount>\n    \
         </tns:ConvertCurrency>\n  </soap:Body>\n</soap:Envelope>\n"
    )
}

/// A `ConvertCurrency` request of `version` from `from` with its WSDL at `wsdl`.
pub fn currency(name: &str, version: SoapVersion, from: &str, wsdl: &str) -> Request {
    let mut r = request(
        name,
        RequestKind::Soap,
        "POST",
        "{{soapBase}}/currency.asmx",
    );
    r.body = Body::raw(RawLang::Xml, envelope(version, from, "EUR", "10"));
    r.soap = Some(SoapSpec {
        wsdl: wsdl.into(),
        service: "CurrencyConverter".into(),
        port: match version {
            SoapVersion::Soap11 => "CurrencyConverterSoap",
            SoapVersion::Soap12 => "CurrencyConverterSoap12",
        }
        .into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        extra: Extra::new(),
    });
    r
}

pub struct Fixture {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub mqtt: MqttFixture,
    pub soap: SoapFixture,
}

impl Fixture {
    pub fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("mqtt-soap-api"),
            tmp,
            home,
            mqtt: mqtt::spawn(MqttOptions::default()),
            soap: soap::spawn(SoapOptions::default()),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "mqtt-soap-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    /// Writes request `r` to `file` (relative to the root).
    pub fn write_request(&self, file: &str, r: &Request) {
        fs::write(self.root.join(file), to_yaml(r).unwrap()).unwrap();
    }

    fn write_files(&self) {
        let dir = self.root.join("collections/protocols");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("_collection.yaml"),
            format!("id: {}\nname: Protocols\n", Id::new()),
        )
        .unwrap();
        let wsdl = "{{soapBase}}/currency.wsdl";
        for (file, r) in [
            (
                SENSORS_FILE,
                sensors("Sensors", "{{mqttUrl}}", MqttVersion::V5, "{{device}}"),
            ),
            (
                SENSORS_311_FILE,
                sensors(
                    "Sensors 311",
                    "{{mqttUrl}}",
                    MqttVersion::V311,
                    "sendrook-311",
                ),
            ),
            (
                SENSORS_WS_FILE,
                sensors("Sensors ws", "{{mqttWsUrl}}", MqttVersion::V5, "{{device}}"),
            ),
            (
                CURRENCY_FILE,
                currency("CurrencyConverter", SoapVersion::Soap11, "USD", wsdl),
            ),
            (
                CURRENCY_12_FILE,
                currency("CurrencyConverter 12", SoapVersion::Soap12, "USD", wsdl),
            ),
            (
                CURRENCY_FILE_FILE,
                currency(
                    "CurrencyConverter file",
                    SoapVersion::Soap11,
                    "USD",
                    "wsdl/currency.wsdl",
                ),
            ),
        ] {
            self.write_request(file, &r);
        }

        let base = self.soap.base();
        let wsdl_dir = self.root.join("wsdl");
        fs::create_dir_all(&wsdl_dir).unwrap();
        for (name, text) in [
            ("currency.wsdl", CURRENCY_WSDL),
            ("types.xsd", TYPES_XSD),
            ("common.xsd", COMMON_XSD),
        ] {
            fs::write(wsdl_dir.join(name), text.replace("{{address}}", &base)).unwrap();
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var("mqttUrl", &self.mqtt.url()),
                var("mqttWsUrl", "ws://127.0.0.1:1/mqtt"),
                var("soapBase", &base),
                var("device", "sendrook-1"),
                var("brokerPass", "plain-pass"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
    }

    pub fn sendrook(&self) -> Command {
        let home = self.home.path();
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", home.join("sendrook-data"))
            .timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook send <file> --env <env> [extra args]`.
    pub fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(&self.root)
            .arg("send")
            .arg(self.root.join(file))
            .args(["--env", env])
            .args(extra)
            .output()
            .unwrap()
    }
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
