//! `format_version` 10: `save` raises it for a `mqtt` or `soap` request, never
//! lowers it, a leftover `mqtt:`/`soap:` block on an `http` request does not raise
//! it, and a newer manifest stays read-only (AC-02.a–f).

use std::fs;
use std::path::Path;

use sendrook_model::{
    CURRENT_FORMAT_VERSION, Item, MqttSpec, MqttSubscription, Request, RequestKind, SoapSpec,
    SocketioSpec, Workspace,
};
use sendrook_workspace::{
    MANIFEST, MQTT_SOAP_FORMAT_VERSION, Opened, WS_DIALECTS_FORMAT_VERSION, save,
};

use super::common::{changed, req_item, snapshot};
use super::{demo, open_ok};

/// `format_version` as written in the manifest on disk.
fn manifest_version(dir: &Path) -> u32 {
    let text = fs::read_to_string(dir.join(MANIFEST)).unwrap();
    text.lines()
        .find_map(|l| l.strip_prefix("format_version: "))
        .unwrap_or_else(|| panic!("no format_version in manifest:\n{text}"))
        .trim()
        .parse()
        .unwrap()
}

/// Rewrites the manifest's `format_version` line by hand.
fn set_manifest_version(dir: &Path, version: u32) {
    let path = dir.join(MANIFEST);
    let text = fs::read_to_string(&path).unwrap();
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version: ") {
                format!("format_version: {version}")
            } else {
                l.to_owned()
            }
        })
        .collect();
    fs::write(&path, out.join("\n") + "\n").unwrap();
}

fn auth_items_mut(ws: &mut Workspace) -> &mut Vec<Item> {
    let Item::Folder(f) = &mut ws.collections[0].items[0] else {
        panic!("expected folder Auth")
    };
    &mut f.items
}

fn sio_notifications() -> Request {
    let mut r = Request::new_of_kind("SIO Notifications", RequestKind::Socketio);
    r.url = "{{sioUrl}}/admin".into();
    r.socketio = Some(SocketioSpec {
        listeners: vec!["notify".into()],
        ..SocketioSpec::default()
    });
    r
}

fn sensors_spec() -> MqttSpec {
    MqttSpec {
        client_id: "{{device}}".into(),
        subscriptions: vec![MqttSubscription {
            filter: "sensors/#".into(),
            qos: 1,
        }],
        ..MqttSpec::default()
    }
}

fn sensors() -> Request {
    let mut r = Request::new_of_kind("Sensors", RequestKind::Mqtt);
    r.url = "{{mqttUrl}}".into();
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

fn currency_converter() -> Request {
    let mut r = Request::new_of_kind("CurrencyConverter", RequestKind::Soap);
    r.url = "{{soapBase}}/currency.asmx".into();
    r.soap = Some(currency_spec());
    r
}

/// HTTP + Socket.IO workspace saved and reopened; it is at format 9 on disk.
fn http_and_sio(dir: &Path) -> Opened {
    let mut o = demo(dir, vec![req_item("Login")]);
    auth_items_mut(&mut o.workspace).push(Item::Request(sio_notifications()));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    assert_eq!(manifest_version(dir), 9);
    open_ok(dir)
}

/// The first request of `Auth` (the HTTP `Login`).
fn login(o: &mut Opened) -> &mut Request {
    let Item::Request(r) = &mut auth_items_mut(&mut o.workspace)[0] else {
        unreachable!()
    };
    assert_eq!(r.kind, RequestKind::Http);
    r
}

/// Saves `o` and returns the manifest version on disk.
fn saved_version(o: &mut Opened, dir: &Path) -> u32 {
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    manifest_version(dir)
}

#[test]
fn ac02_a_socketio_only_stays_at_9() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    login(&mut o).url = "http://127.0.0.1:1/changed".into();
    assert_eq!(saved_version(&mut o, dir.path()), 9);
}

#[test]
fn ac02_b_mqtt_or_soap_request_raises_to_10() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(sensors()));
    assert_eq!(saved_version(&mut o, dir.path()), 10);

    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(currency_converter()));
    assert_eq!(saved_version(&mut o, dir.path()), 10);
}

#[test]
fn ac02_c_removing_mqtt_and_soap_never_lowers() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    let items = auth_items_mut(&mut o.workspace);
    items.push(Item::Request(sensors()));
    items.push(Item::Request(currency_converter()));
    assert_eq!(saved_version(&mut o, dir.path()), 10);
    let items = auth_items_mut(&mut o.workspace);
    items.pop();
    items.pop();
    assert_eq!(saved_version(&mut o, dir.path()), 10);
}

#[test]
fn ac02_d_format_constants() {
    assert_eq!(
        CURRENT_FORMAT_VERSION,
        sendrook_workspace::PLUGIN_FORMAT_VERSION
    );
    assert_eq!(MQTT_SOAP_FORMAT_VERSION, 10);
    assert_eq!(WS_DIALECTS_FORMAT_VERSION, 9);
}

#[test]
fn ac02_e_newer_manifest_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    auth_items_mut(&mut o.workspace).push(Item::Request(sensors()));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    set_manifest_version(dir.path(), CURRENT_FORMAT_VERSION + 1);
    let before = snapshot(dir.path());

    let mut opened = open_ok(dir.path());
    assert!(opened.read_only);
    assert!(
        opened
            .warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new"),
        "{:?}",
        opened.warnings
    );

    login(&mut opened).name = "Sign in".into();
    let err = save(&opened.workspace, dir.path(), &mut opened.file_index)
        .expect_err("save must fail on newer format");
    assert_eq!(err.code(), "workspace.format_too_new");
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

#[test]
fn ac02_f_http_kind_with_leftover_mqtt_or_soap_block_does_not_raise() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = http_and_sio(dir.path());
    let r = login(&mut o);
    r.mqtt = Some(sensors_spec());
    r.soap = Some(currency_spec());
    let id = r.id;
    assert_eq!(saved_version(&mut o, dir.path()), 9);

    let rel = o.file_index.path(id).unwrap().to_path_buf();
    let saved = sendrook_workspace::read_request_file(&dir.path().join(rel)).unwrap();
    assert_eq!(saved.kind, RequestKind::Http);
    assert_eq!(
        (saved.mqtt, saved.soap),
        (Some(sensors_spec()), Some(currency_spec()))
    );
}
