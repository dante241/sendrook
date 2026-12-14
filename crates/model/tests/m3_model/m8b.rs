//! MQTT and SOAP model types: serde shape, key layout, log row fields, session
//! commands and kind changes, one test per clause (AC-01.a–g, AC-03.a–d).

use sendrook_model::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

fn rt<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(v: &T) -> Value {
    let j = serde_json::to_value(v).unwrap();
    assert_eq!(&serde_json::from_value::<T>(j.clone()).unwrap(), v, "{j}");
    assert_eq!(&from_yaml::<T>(&to_yaml(v).unwrap()).unwrap(), v);
    j
}

/// Top-level keys of a YAML mapping, in written order.
fn keys(yaml: &str) -> Vec<&str> {
    let top = |l: &&str| !l.starts_with([' ', '-']);
    yaml.lines()
        .filter(top)
        .filter_map(|l| l.split(':').next())
        .collect()
}

fn next_key<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    let k = keys(yaml);
    k.iter()
        .position(|x| *x == key)
        .and_then(|i| k.get(i + 1).copied())
}

fn led_on() -> SavedPublish {
    SavedPublish {
        name: "LED on".into(),
        topic: "sensors/led".into(),
        payload: "on".into(),
        format: MessageFormat::Text,
        qos: 1,
        retain: true,
    }
}

fn sensors_spec() -> MqttSpec {
    MqttSpec {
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
        messages: vec![led_on()],
        ..MqttSpec::default()
    }
}

/// `Sensors`: `kind: mqtt`, URL `{{mqttUrl}}`, Basic `sensor` / `{{brokerPass}}`.
fn sensors() -> Request {
    let mut r = Request::new_of_kind("Sensors", RequestKind::Mqtt);
    r.url = "{{mqttUrl}}".into();
    r.auth = Auth::Basic(BasicAuth {
        username: "sensor".into(),
        password: "{{brokerPass}}".into(),
        extra: Extra::new(),
    });
    r.mqtt = Some(sensors_spec());
    r
}

fn currency_spec() -> SoapSpec {
    SoapSpec {
        wsdl: "{{soapBase}}/currency.wsdl".into(),
        service: "CurrencyConverter".into(),
        port: "CurrencyConverterSoap".into(),
        operation: "ConvertCurrency".into(),
        action: "http://example.test/currency/ConvertCurrency".into(),
        ..SoapSpec::default()
    }
}

/// `CurrencyConverter`: `kind: soap`, `POST {{soapBase}}/currency.asmx`.
fn currency_converter() -> Request {
    let mut r = Request::new_of_kind("CurrencyConverter", RequestKind::Soap);
    r.url = "{{soapBase}}/currency.asmx".into();
    r.soap = Some(currency_spec());
    r
}

#[test]
fn ac01_a_mqtt_and_soap_kind_strings_and_format_version() {
    use RequestKind::*;
    for (k, s) in [(Mqtt, "mqtt"), (Soap, "soap")] {
        assert_eq!(rt(&k), json!(s));
        assert_eq!(from_yaml::<RequestKind>(s).unwrap(), k);
        assert_eq!(k.min_format_version(), Some(10), "{s}");
    }
    assert!(to_yaml(&sensors()).unwrap().contains("\nkind: mqtt\n"));
    assert!(
        to_yaml(&currency_converter())
            .unwrap()
            .contains("\nkind: soap\n")
    );
}

#[test]
fn ac01_b_mqtt_and_soap_specs_round_trip_and_defaults_unwritten() {
    assert_eq!(rt(&MqttSpec::default()), json!({}));
    let missing: MqttSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing, MqttSpec::default());
    assert_eq!(missing.version, MqttVersion::V5);
    assert_eq!(rt(&MqttVersion::V5), json!("v5"));
    assert_eq!(rt(&MqttVersion::V311), json!("v311"));
    let v311 = MqttSpec {
        version: MqttVersion::V311,
        ..MqttSpec::default()
    };
    assert_eq!(rt(&v311), json!({"version": "v311"}));

    let want = json!({
        "client_id": "{{device}}",
        "keep_alive_s": 60,
        "will": {"topic": "devices/{{device}}/status", "payload": "offline", "qos": 1, "retain": true},
        "subscriptions": [{"filter": "sensors/#", "qos": 1}],
        "messages": [{"name": "LED on", "topic": "sensors/led", "payload": "on", "qos": 1, "retain": true}],
    });
    assert_eq!(rt(&sensors_spec()), want);

    let bare_will = MqttWill {
        topic: "t".into(),
        payload: String::new(),
        qos: 0,
        retain: false,
    };
    assert_eq!(rt(&bare_will), json!({"topic": "t"}));
    let bare_sub = MqttSubscription {
        filter: "a/+".into(),
        qos: 0,
    };
    assert_eq!(rt(&bare_sub), json!({"filter": "a/+"}));
    let bare_publish = SavedPublish {
        payload: String::new(),
        qos: 0,
        retain: false,
        ..led_on()
    };
    assert_eq!(
        rt(&bare_publish),
        json!({"name": "LED on", "topic": "sensors/led"})
    );
    let json_publish = SavedPublish {
        format: MessageFormat::Json,
        ..bare_publish
    };
    assert_eq!(
        rt(&json_publish),
        json!({"name": "LED on", "topic": "sensors/led", "format": "json"})
    );
    let off = MqttSpec {
        clean_start: Some(false),
        session_expiry_s: Some(30),
        reconnect: Some(false),
        ..MqttSpec::default()
    };
    assert_eq!(
        rt(&off),
        json!({"clean_start": false, "session_expiry_s": 30, "reconnect": false})
    );

    assert_eq!(rt(&SoapSpec::default()), json!({}));
    let missing: SoapSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing, SoapSpec::default());
    assert_eq!(missing.version, SoapVersion::Soap11);
    assert_eq!(rt(&SoapVersion::Soap11), json!("soap11"));
    assert_eq!(rt(&SoapVersion::Soap12), json!("soap12"));
    let want = json!({
        "wsdl": "{{soapBase}}/currency.wsdl",
        "service": "CurrencyConverter",
        "port": "CurrencyConverterSoap",
        "operation": "ConvertCurrency",
        "action": "http://example.test/currency/ConvertCurrency",
    });
    assert_eq!(rt(&currency_spec()), want);
    let v12 = SoapSpec {
        version: SoapVersion::Soap12,
        ..SoapSpec::default()
    };
    assert_eq!(rt(&v12), json!({"version": "soap12"}));

    for field in [
        TemplateField::MqttClientId,
        TemplateField::MqttWillTopic,
        TemplateField::MqttWillPayload,
        TemplateField::SoapWsdl,
    ] {
        rt(&field);
    }
}

/// `SoapSpec::auto_headers()` per **Hợp đồng chung › Model**: 1.1 → `Content-Type`
/// + quoted `SOAPAction` (`""` when empty); 1.2 → one `Content-Type` with `action=`
/// (dropped when empty).
#[test]
fn ac01_b_soap_auto_headers_follow_the_version() {
    let action = "http://example.test/currency/ConvertCurrency";
    assert_eq!(
        currency_spec().auto_headers(),
        vec![
            ("Content-Type", "text/xml; charset=utf-8".to_owned()),
            ("SOAPAction", format!("\"{action}\"")),
        ]
    );
    assert_eq!(
        SoapSpec::default().auto_headers(),
        vec![
            ("Content-Type", "text/xml; charset=utf-8".to_owned()),
            ("SOAPAction", "\"\"".to_owned()),
        ]
    );
    let v12 = SoapSpec {
        version: SoapVersion::Soap12,
        ..currency_spec()
    };
    assert_eq!(
        v12.auto_headers(),
        vec![(
            "Content-Type",
            format!("application/soap+xml; charset=utf-8; action=\"{action}\"")
        )]
    );
    let v12_empty = SoapSpec {
        version: SoapVersion::Soap12,
        ..SoapSpec::default()
    };
    assert_eq!(
        v12_empty.auto_headers(),
        vec![(
            "Content-Type",
            "application/soap+xml; charset=utf-8".to_owned()
        )]
    );
}

#[test]
fn ac01_c_unknown_keys_kept_in_mqtt_and_soap() {
    let id = Id::new();
    let file = format!(
        "id: {id}\nname: a\nkind: mqtt\nmethod: GET\nurl: ''\nmqtt:\n  x-future: 1\nsoap:\n  x-future: 2\n"
    );
    let r: Request = from_yaml(&file).unwrap();
    let mqtt = r.mqtt.as_ref().unwrap();
    assert_eq!(mqtt.extra.get("x-future"), Some(&json!(1)));
    let soap = r.soap.as_ref().unwrap();
    assert_eq!(soap.extra.get("x-future"), Some(&json!(2)));
    let back: Request = from_yaml(&to_yaml(&r).unwrap()).unwrap();
    let j = serde_json::to_value(&back).unwrap();
    assert_eq!(j["mqtt"], json!({"x-future": 1}), "{j}");
    assert_eq!(j["soap"], json!({"x-future": 2}), "{j}");
    assert_eq!(back, r);
}

#[test]
fn ac01_d_mqtt_after_socketio_soap_after_mqtt_and_byte_stable() {
    let mut every = sensors();
    every.socketio = Some(SocketioSpec::default());
    every.soap = Some(currency_spec());
    let first = to_yaml(&every).unwrap();
    assert_eq!(next_key(&first, "socketio"), Some("mqtt"), "{first}");
    assert_eq!(next_key(&first, "mqtt"), Some("soap"), "{first}");
    assert_eq!(next_key(&first, "soap"), Some("auth"), "{first}");

    for r in [sensors(), currency_converter(), every] {
        let first = to_yaml(&r).unwrap();
        let back: Request = from_yaml(&first).unwrap();
        assert_eq!((&back, to_yaml(&back).unwrap()), (&r, first));
    }
}

fn row(
    topic: Option<&str>,
    qos: Option<u8>,
    retain: Option<bool>,
    packet_id: Option<u16>,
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
        event: None,
        ack_id: None,
        op_id: None,
        topic: topic.map(Into::into),
        qos,
        retain,
        packet_id,
    }
}

#[test]
fn ac01_e_session_message_topic_qos_retain_packet_id() {
    let none = rt(&row(None, None, None, None));
    for key in ["topic", "qos", "retain", "packet_id"] {
        assert!(none.get(key).is_none(), "{key}: {none}");
    }
    let some = rt(&row(Some("sensors/temp"), Some(1), Some(true), Some(7)));
    assert_eq!(
        [
            &some["topic"],
            &some["qos"],
            &some["retain"],
            &some["packet_id"]
        ],
        [&json!("sensors/temp"), &json!(1), &json!(true), &json!(7)]
    );
}

#[test]
fn ac01_f_publish_subscribe_unsubscribe_commands() {
    let publish = MqttPublish {
        topic: "sensors/led".into(),
        payload: OutgoingMessage {
            format: MessageFormat::Text,
            text: "on".into(),
        },
        qos: 1,
        retain: true,
    };
    let subscribe = MqttSubscribe {
        filter: "sensors/#".into(),
        qos: 1,
    };
    rt(&publish);
    rt(&subscribe);
    let cmds = [
        SessionCmd::Publish(publish),
        SessionCmd::Subscribe(subscribe),
        SessionCmd::Unsubscribe {
            filter: "sensors/#".into(),
        },
    ];
    for cmd in cmds {
        let j = serde_json::to_value(&cmd).unwrap();
        assert_eq!(serde_json::from_value::<SessionCmd>(j).unwrap(), cmd);
    }
}

#[test]
fn ac01_g_soap_services_round_trip() {
    for (s, v) in [(SoapStyle::Document, "document"), (SoapStyle::Rpc, "rpc")] {
        assert_eq!(rt(&s), json!(v));
    }
    let op = |name: &str, style| SoapOperationInfo {
        name: name.into(),
        action: format!("http://example.test/currency/{name}"),
        style,
        input: format!("{{http://example.test/currency}}{name}"),
    };
    let services = SoapServices {
        fetched_unix_ms: 1,
        services: vec![SoapServiceInfo {
            name: "CurrencyConverter".into(),
            ports: vec![
                SoapPortInfo {
                    name: "CurrencyConverterSoap".into(),
                    version: SoapVersion::Soap11,
                    address: "http://127.0.0.1:1/currency.asmx".into(),
                    operations: vec![op("ConvertCurrency", SoapStyle::Document)],
                },
                SoapPortInfo {
                    name: "CurrencyConverterSoap12".into(),
                    version: SoapVersion::Soap12,
                    address: "http://127.0.0.1:1/currency.asmx".into(),
                    operations: vec![op("ListRates", SoapStyle::Rpc)],
                },
            ],
        }],
    };
    let j = rt(&services);
    let ports = &j["services"][0]["ports"];
    assert_eq!(ports[0]["version"], json!("soap11"), "{j}");
    assert_eq!(ports[1]["version"], json!("soap12"), "{j}");
    assert_eq!(ports[0]["operations"][0]["style"], json!("document"), "{j}");
    assert_eq!(ports[1]["operations"][0]["style"], json!("rpc"), "{j}");
}

/// `Ping`: `GET https://api.test/ping` with header `Accept: */*` and body JSON `{}`.
fn ping() -> Request {
    let mut r = Request::new_of_kind("Ping", RequestKind::Http);
    r.url = "https://api.test/ping".into();
    r.headers = vec![KeyValue::new("Accept", "*/*")];
    r.body = Body::raw(RawLang::Json, "{}");
    r
}

fn to(mut r: Request, k: RequestKind) -> Request {
    r.apply(RequestEdit::Kind(k));
    r
}

fn empty_envelope() -> Body {
    Body::raw(RawLang::Xml, SOAP11_EMPTY_ENVELOPE)
}

#[test]
fn ac03_a_ping_to_mqtt_gets_default_spec_keeps_method_url_headers_body() {
    let r = to(ping(), RequestKind::Mqtt);
    assert_eq!(
        (r.kind, &r.mqtt),
        (RequestKind::Mqtt, &Some(MqttSpec::default()))
    );
    let p = ping();
    assert_eq!(
        (r.method.as_str(), r.url.as_str(), &r.headers, &r.body),
        ("GET", "https://api.test/ping", &p.headers, &p.body)
    );
}

#[test]
fn ac03_b_ping_to_soap_posts_the_empty_envelope() {
    assert!(SOAP11_EMPTY_ENVELOPE.contains("<soap:Envelope"));
    assert!(SOAP11_EMPTY_ENVELOPE.contains("http://schemas.xmlsoap.org/soap/envelope/"));
    let r = to(ping(), RequestKind::Soap);
    assert_eq!(
        (r.kind, &r.soap),
        (RequestKind::Soap, &Some(SoapSpec::default()))
    );
    assert_eq!((r.method.as_str(), &r.body), ("POST", &empty_envelope()));
    assert_eq!(r.url, "https://api.test/ping");

    let mut xml = ping();
    let own = Body::raw(RawLang::Xml, "<x/>");
    xml.body = own.clone();
    let r = to(xml, RequestKind::Soap);
    assert_eq!(r.body, own);
}

#[test]
fn ac03_c_mqtt_and_soap_blocks_and_body_kept_across_kind_changes() {
    let mut m = to(ping(), RequestKind::Mqtt);
    m.apply(RequestEdit::Mqtt(Some(sensors_spec())));
    let m = to(to(m, RequestKind::Http), RequestKind::Mqtt);
    assert_eq!(
        (m.kind, &m.mqtt),
        (RequestKind::Mqtt, &Some(sensors_spec()))
    );

    let mut s = to(ping(), RequestKind::Soap);
    s.apply(RequestEdit::Soap(Some(currency_spec())));
    let edited = Body::raw(RawLang::Xml, "<edited/>");
    s.apply(RequestEdit::Body(edited.clone()));
    let s = to(to(s, RequestKind::Http), RequestKind::Soap);
    assert_eq!(
        (s.kind, &s.soap, &s.body),
        (RequestKind::Soap, &Some(currency_spec()), &edited)
    );

    let mut r = sensors();
    r.apply(RequestEdit::Mqtt(None));
    assert_eq!(r.mqtt, None);
    r.apply(RequestEdit::Soap(Some(currency_spec())));
    assert_eq!(r.soap, Some(currency_spec()));
    rt(&RequestEdit::Mqtt(Some(sensors_spec())));
    rt(&RequestEdit::Soap(None));
}

#[test]
fn ac03_d_new_mqtt_is_get_and_new_soap_posts_the_empty_envelope() {
    let m = Request::new_of_kind("m", RequestKind::Mqtt);
    assert_eq!(
        (m.method.as_str(), &m.body, &m.mqtt, &m.soap),
        ("GET", &Body::None, &Some(MqttSpec::default()), &None)
    );
    let s = Request::new_of_kind("s", RequestKind::Soap);
    assert_eq!(
        (s.method.as_str(), &s.body, &s.soap, &s.mqtt),
        ("POST", &empty_envelope(), &Some(SoapSpec::default()), &None)
    );
}
