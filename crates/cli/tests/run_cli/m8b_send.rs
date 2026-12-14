//! `sendrook send` on MQTT and SOAP requests.
//!
//! Fixture: `sendrook init mqtt-soap-api`, then env `Local` (`mqttUrl` pointing at the
//! MQTT fixture broker, `soapBase` at the SOAP fixture server, `device` = `sendrook-1`,
//! `brokerPass` a plain variable `plain-pass`) and collection `Protocols` with `Sensors`
//! (`kind: mqtt`) and `CurrencyConverter` (`kind: soap`, `POST {{soapBase}}/currency.asmx`),
//! written to the paths the CLI is called with.

use std::fs;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::fixture::mqtt::{self, MqttFixture, MqttOptions};
use sendrook_engine::fixture::soap::{self, SoapFixture, SoapOptions};
use sendrook_model::{
    Auth, BasicAuth, Body, Environment, Extra, Id, MqttSpec, MqttSubscription, MqttWill, RawLang,
    Request, RequestKind, RequestSettings, SavedPublish, SoapSpec, Variable, to_yaml,
};
use serde_json::Value;
use tempfile::TempDir;

const SENSORS_FILE: &str = "collections/protocols/sensors.req.yaml";
const CURRENCY_FILE: &str = "collections/protocols/currency-converter.req.yaml";

const ENVELOPE: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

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

struct Fixture {
    _tmp: TempDir,
    home: TempDir,
    root: PathBuf,
    broker: MqttFixture,
    soap: SoapFixture,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("mqtt-soap-api"),
            home: tempfile::tempdir().unwrap(),
            broker: mqtt::spawn(MqttOptions::default()),
            soap: soap::spawn(SoapOptions::default()),
            _tmp: tmp,
        };
        let out = fx
            .sendrook()
            .current_dir(fx.root.parent().unwrap())
            .args(["init", "mqtt-soap-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    fn write_files(&self) {
        let dir = self.root.join("collections/protocols");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("_collection.yaml"),
            format!("id: {}\nname: Protocols\n", Id::new()),
        )
        .unwrap();

        let mut sensors = request("Sensors", RequestKind::Mqtt, "GET", "{{mqttUrl}}");
        sensors.auth = Auth::Basic(BasicAuth {
            username: "sensor".into(),
            password: "{{brokerPass}}".into(),
            extra: Extra::new(),
        });
        sensors.mqtt = Some(MqttSpec {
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
        let mut currency = request(
            "CurrencyConverter",
            RequestKind::Soap,
            "POST",
            "{{soapBase}}/currency.asmx",
        );
        currency.body = Body::raw(RawLang::Xml, ENVELOPE);
        currency.soap = Some(SoapSpec {
            wsdl: "{{soapBase}}/currency.wsdl".into(),
            service: "CurrencyConverter".into(),
            port: "CurrencyConverterSoap".into(),
            operation: "ConvertCurrency".into(),
            action: "http://example.test/currency/ConvertCurrency".into(),
            ..SoapSpec::default()
        });
        for (file, r) in [(SENSORS_FILE, sensors), (CURRENCY_FILE, currency)] {
            fs::write(self.root.join(file), to_yaml(&r).unwrap()).unwrap();
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var("mqttUrl", &self.broker.url()),
                var("soapBase", &self.soap.base()),
                var("device", "sendrook-1"),
                var("brokerPass", "plain-pass"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
    }

    fn sendrook(&self) -> Command {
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

    /// `sendrook send <root>/<file> --env <env> [extra args]`, run in `root`.
    fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(&self.root)
            .arg("send")
            .arg(self.root.join(file))
            .args(["--env", env])
            .args(extra)
            .output()
            .unwrap()
    }

    /// The exit code of the setup error `env.not_found` (an environment that does not
    /// exist), the code a refused kind exits with.
    fn setup_exit(&self) -> Option<i32> {
        let out = self.send(CURRENCY_FILE, "Nowhere", &[]);
        assert!(stderr(&out).contains("env.not_found"), "{}", stderr(&out));
        out.status.code()
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn ac16_a_mqtt_request_is_refused_with_the_setup_exit() {
    let fx = Fixture::new();
    let setup = fx.setup_exit();
    let out = fx.send(SENSORS_FILE, "Local", &[]);
    assert_eq!(out.status.code(), setup, "{}", stderr(&out));
    assert!(
        stderr(&out).contains("send.kind_unsupported"),
        "{}",
        stderr(&out)
    );

    let out = fx.send(SENSORS_FILE, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), setup, "{}", stderr(&out));
    let doc: Value = serde_json::from_str(&stdout(&out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(&out), stderr(&out)));
    assert_eq!(doc["schema"], "sendrook.send/1", "{doc}");
    assert_eq!(doc["error"]["code"], "send.kind_unsupported", "{doc}");
    assert_eq!(doc["error"]["args"]["kind"], "mqtt", "{doc}");
    assert!(fx.broker.packets().is_empty(), "{:?}", fx.broker.packets());
}

#[test]
fn ac16_f_soap_request_is_sent_and_exits_0_with_status_200() {
    // `--include` prints the status line before the body.
    let fx = Fixture::new();
    let out = fx.send(CURRENCY_FILE, "Local", &["--include"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    let status = text.lines().next().unwrap_or_default();
    assert!(status.starts_with("HTTP/1.1 200"), "{text}");
    let posts: Vec<_> = (fx.soap.requests().into_iter())
        .filter(|r| r.method == "POST" && r.path == "/currency.asmx")
        .collect();
    assert_eq!(posts.len(), 1, "{:?}", fx.soap.requests());
}
