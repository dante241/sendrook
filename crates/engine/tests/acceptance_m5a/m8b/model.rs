//! AC-01.a–h: the MQTT / SOAP model types on the wire and on disk.

use std::fs;

use sendrook_model::{
    Extra, MessageDir, MessageFormat, MessageKind, MqttPublish, MqttSpec, MqttSubscribe,
    MqttSubscription, MqttVersion, MqttWill, RequestKind, SavedPublish, SessionCmd, SessionMessage,
    SoapOperationInfo, SoapPortInfo, SoapServiceInfo, SoapServices, SoapSpec, SoapStyle,
    SoapVersion, SocketioSpec, from_yaml, to_yaml,
};
use serde_json::{Value, json};

use super::support::*;

/// Top-level keys of a YAML mapping, in the order written.
fn top_keys(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '-', '#']) && !l.is_empty())
        .filter_map(|l| l.split_once(':').map(|(k, _)| k.to_string()))
        .collect()
}

fn pos(keys: &[String], key: &str) -> usize {
    keys.iter()
        .position(|k| k == key)
        .unwrap_or_else(|| panic!("no key {key} in {keys:?}"))
}

fn keys_of(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

/// JSON and YAML round trip of `$value: $t`.
macro_rules! round_trips {
    ($t:ty, $value:expr) => {{
        let value: &$t = $value;
        let v = serde_json::to_value(value).unwrap();
        assert_eq!(&serde_json::from_value::<$t>(v).unwrap(), value);
        assert_eq!(&from_yaml::<$t>(&to_yaml(value).unwrap()).unwrap(), value);
    }};
}

#[test]
fn ac01_a_mqtt_and_soap_kind_values_and_min_format_version() {
    for (kind, text) in [(RequestKind::Mqtt, "mqtt"), (RequestKind::Soap, "soap")] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<RequestKind>(json!(text)).unwrap(),
            kind
        );
        assert_eq!(to_yaml(&kind).unwrap().trim(), text);
        assert_eq!(from_yaml::<RequestKind>(text).unwrap(), kind);
        assert_eq!(kind.min_format_version(), Some(10));
    }
}

#[test]
fn ac01_b_specs_round_trip_and_defaults_are_not_written() {
    assert_eq!(
        serde_json::to_value(MqttSpec::default()).unwrap(),
        json!({})
    );
    assert_eq!(
        serde_json::to_value(SoapSpec::default()).unwrap(),
        json!({})
    );
    let v311 = MqttSpec {
        version: MqttVersion::V311,
        ..MqttSpec::default()
    };
    assert_eq!(
        serde_json::to_value(&v311).unwrap(),
        json!({"version": "v311"})
    );
    let soap12 = SoapSpec {
        version: SoapVersion::Soap12,
        ..SoapSpec::default()
    };
    assert_eq!(
        serde_json::to_value(&soap12).unwrap(),
        json!({"version": "soap12"})
    );

    let will = MqttWill {
        topic: "t".into(),
        payload: String::new(),
        qos: 0,
        retain: false,
    };
    assert_eq!(serde_json::to_value(&will).unwrap(), json!({"topic": "t"}));
    let sub = MqttSubscription {
        filter: "a/#".into(),
        qos: 0,
    };
    assert_eq!(
        serde_json::to_value(&sub).unwrap(),
        json!({"filter": "a/#"})
    );
    let saved = SavedPublish {
        name: "n".into(),
        topic: "t".into(),
        payload: String::new(),
        format: MessageFormat::Text,
        qos: 0,
        retain: false,
    };
    assert_eq!(
        serde_json::to_value(&saved).unwrap(),
        json!({"name": "n", "topic": "t"})
    );

    let spec = sensors_spec("{{device}}");
    assert_eq!(
        serde_json::to_value(&spec).unwrap(),
        json!({
            "client_id": "{{device}}",
            "keep_alive_s": 60,
            "will": {"topic": "devices/{{device}}/status", "payload": "offline", "qos": 1, "retain": true},
            "subscriptions": [{"filter": "sensors/#", "qos": 1}],
            "messages": [{"name": "LED on", "topic": "sensors/led", "payload": "on", "qos": 1, "retain": true}]
        })
    );
    for spec in [spec, v311] {
        round_trips!(MqttSpec, &spec);
    }
    round_trips!(MqttWill, &will);
    round_trips!(MqttSubscription, &sub);
    round_trips!(SavedPublish, &saved);
    let soap = currency().soap.unwrap();
    let v = serde_json::to_value(&soap).unwrap();
    assert!(v.get("version").is_none(), "{v}");
    round_trips!(SoapSpec, &soap);
    round_trips!(SoapSpec, &soap12);
}

#[test]
fn ac01_c_unknown_keys_kept_in_extra() {
    let mqtt: MqttSpec = from_yaml("client_id: a\nx-future: 1\n").unwrap();
    assert_eq!(mqtt.client_id, "a");
    assert_eq!(mqtt.extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&mqtt).unwrap().contains("x-future: 1"));

    let soap: SoapSpec = from_yaml("service: S\nx-future: 1\n").unwrap();
    assert_eq!(soap.service, "S");
    assert_eq!(soap.extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&soap).unwrap().contains("x-future: 1"));
}

#[test]
fn ac01_d_key_order_and_byte_round_trip() {
    let mut all = sensors();
    all.socketio = Some(SocketioSpec {
        path: "/rt/".into(),
        ..SocketioSpec::default()
    });
    all.soap = Some(SoapSpec {
        service: "S".into(),
        ..SoapSpec::default()
    });
    let yaml = to_yaml(&all).unwrap();
    let keys = top_keys(&yaml);
    assert_eq!(pos(&keys, "mqtt"), pos(&keys, "socketio") + 1, "{keys:?}");
    assert_eq!(pos(&keys, "soap"), pos(&keys, "mqtt") + 1, "{keys:?}");

    let (_tmp, root, _) = written(|_, _| {});
    let files: Vec<_> = ["Sensors", "CurrencyConverter"]
        .into_iter()
        .map(|name| crate::support::find_req_file(&root, name).expect(name))
        .collect();
    let before: Vec<Vec<u8>> = files.iter().map(|f| fs::read(f).unwrap()).collect();
    let mut opened = sendrook_workspace::open(&root).unwrap();
    sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
    for (file, bytes) in files.iter().zip(before) {
        assert_eq!(fs::read(file).unwrap(), bytes, "{}", file.display());
    }
}

fn message(
    topic: Option<&str>,
    qos: Option<u8>,
    retain: Option<bool>,
    id: Option<u16>,
) -> SessionMessage {
    SessionMessage {
        seq: 1,
        dir: MessageDir::Received,
        at_unix_us: 1,
        kind: MessageKind::Text,
        preview: "21.5".into(),
        size: 4,
        sse_event: None,
        sse_id: None,
        rpc: None,
        event: Some("PUBLISH".into()),
        ack_id: None,
        op_id: None,
        topic: topic.map(str::to_string),
        qos,
        retain,
        packet_id: id,
    }
}

#[test]
fn ac01_e_session_message_mqtt_fields() {
    let none = serde_json::to_value(message(None, None, None, None)).unwrap();
    for key in ["topic", "qos", "retain", "packet_id"] {
        assert!(!keys_of(&none).contains(&key.to_string()), "{none}");
    }
    let some = message(Some("sensors/temp"), Some(1), Some(true), Some(7));
    let v = serde_json::to_value(&some).unwrap();
    assert_eq!(v["topic"], json!("sensors/temp"));
    assert_eq!(v["qos"], json!(1));
    assert_eq!(v["retain"], json!(true));
    assert_eq!(v["packet_id"], json!(7));
    assert_eq!(serde_json::from_value::<SessionMessage>(v).unwrap(), some);
}

#[test]
fn ac01_f_mqtt_session_commands() {
    let cmds = [
        (
            SessionCmd::Publish(MqttPublish {
                topic: "sensors/led".into(),
                payload: text_msg("on"),
                qos: 1,
                retain: true,
            }),
            "Publish",
        ),
        (
            SessionCmd::Subscribe(MqttSubscribe {
                filter: "sensors/#".into(),
                qos: 1,
            }),
            "Subscribe",
        ),
        (
            SessionCmd::Unsubscribe {
                filter: "sensors/#".into(),
            },
            "Unsubscribe",
        ),
    ];
    for (cmd, tag) in cmds {
        let v = serde_json::to_value(&cmd).unwrap();
        assert_eq!(keys_of(&v), [tag], "{v}");
        assert_eq!(serde_json::from_value::<SessionCmd>(v).unwrap(), cmd);
    }
    let v = serde_json::to_value(SessionCmd::Unsubscribe { filter: "a".into() }).unwrap();
    assert_eq!(v, json!({"Unsubscribe": {"filter": "a"}}));
}

#[test]
fn ac01_g_soap_services_round_trip() {
    let op = |name: &str, style| SoapOperationInfo {
        name: name.into(),
        action: String::new(),
        style,
        input: format!("{{{TNS}}}{name}"),
    };
    let services = SoapServices {
        fetched_unix_ms: 5,
        services: vec![SoapServiceInfo {
            name: "CurrencyConverter".into(),
            ports: vec![
                SoapPortInfo {
                    name: "CurrencyConverterSoap".into(),
                    version: SoapVersion::Soap11,
                    address: "http://h/currency.asmx".into(),
                    operations: vec![op("ConvertCurrency", SoapStyle::Document)],
                },
                SoapPortInfo {
                    name: "CurrencyConverterSoap12".into(),
                    version: SoapVersion::Soap12,
                    address: "http://h/currency.asmx".into(),
                    operations: vec![op("ListCurrencies", SoapStyle::Rpc)],
                },
            ],
        }],
    };
    let v = serde_json::to_value(&services).unwrap();
    let ports = &v["services"][0]["ports"];
    assert_eq!(ports[0]["version"], json!("soap11"));
    assert_eq!(ports[1]["version"], json!("soap12"));
    assert_eq!(ports[0]["operations"][0]["style"], json!("document"));
    assert_eq!(ports[1]["operations"][0]["style"], json!("rpc"));
    assert_eq!(serde_json::from_value::<SoapServices>(v).unwrap(), services);
    let _ = Extra::new();
}

#[test]
fn ac01_h_bindings_have_the_new_types_and_commands() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/ui/src/lib/bindings.ts"
    );
    let ts = fs::read_to_string(path).unwrap();
    for ty in [
        "MqttSpec",
        "MqttVersion",
        "MqttWill",
        "MqttSubscription",
        "SavedPublish",
        "MqttPublish",
        "MqttSubscribe",
        "SoapSpec",
        "SoapVersion",
        "SoapStyle",
        "SoapServices",
        "SoapServiceInfo",
        "SoapPortInfo",
        "SoapOperationInfo",
    ] {
        assert!(
            ts.contains(&format!("export type {ty} ")),
            "missing type {ty}"
        );
    }
    for cmd in [
        "session_publish",
        "session_subscribe",
        "session_unsubscribe",
        "soap_operations",
        "soap_envelope",
    ] {
        assert!(ts.contains(&format!("(\"{cmd}\"")), "missing command {cmd}");
    }
}
