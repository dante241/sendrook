//! The `mqtt-soap-api` workspace (env `Local`: `mqttUrl`, `mqttWsUrl`, `soapBase`,
//! `device` = `sendrook-1`, secret `brokerPass` = `s3cret-9f`; collection `Protocols`
//! with `Sensors`, `Sensors 311`, `Sensors ws`, `CurrencyConverter`,
//! `CurrencyConverter 12`, `CurrencyConverter file`; the sample WSDL copied to `wsdl/`)
//! open and trusted on an engine over an in-memory secret store, against
//! `sendrook_test_support::{mqtt, soap}`. Proxy, HTTP server and TLS material come from
//! the binary's shared `crate::support`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, SessionHandle, SharedOptions,
};
use sendrook_model::{
    Auth, BasicAuth, Body, CloseBy, Collection, ConsoleEntry, ConsoleFilter, Diagnostic,
    Environment, Extra, HistoryQuery, HistorySummary, Id, Item, KeyValue, MessageDir,
    MessageFormat, MessageKind, MqttPublish, MqttSpec, MqttSubscription, MqttWill, NetworkSettings,
    OutgoingMessage, RawLang, Request, RequestEdit, RequestKind, RequestSettings, SavedPublish,
    SecretScope, SendContext, SessionEvent, SessionHandshake, SessionMessage, SoapSpec,
    SoapVersion, TextMode, TrustDecision, Variable, Workspace,
};
use sendrook_soap::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD};
use sendrook_soap::wsdl::{Loader, Location, Wsdl};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::mqtt::{self, MqttFixture, MqttOptions, MqttRecord};
use sendrook_test_support::soap::{self, SoapFixture, SoapOptions};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Upper bound of a cancel or a close.
pub const CANCEL_MAX: Duration = Duration::from_secs(1);
/// Value of the secret `brokerPass` of `Local`.
pub const BROKER_PASS: &str = "s3cret-9f";
pub const DEVICE: &str = "sendrook-1";
pub const ACTION: &str = "http://example.test/currency/ConvertCurrency";
pub const TNS: &str = "http://example.test/currency";
pub const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
pub const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

pub const SENSORS_FILE: &str = "collections/protocols/sensors.req.yaml";
pub const SENSORS_311_FILE: &str = "collections/protocols/sensors-311.req.yaml";
pub const SENSORS_WS_FILE: &str = "collections/protocols/sensors-ws.req.yaml";
pub const CURRENCY_FILE: &str = "collections/protocols/currency-converter.req.yaml";
pub const CURRENCY_12_FILE: &str = "collections/protocols/currency-converter-12.req.yaml";
pub const CURRENCY_FILE_FILE: &str = "collections/protocols/currency-converter-file.req.yaml";

// ---------------------------------------------------------------- model

pub fn var(key: &str, value: &str) -> Variable {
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

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn basic(u: &str, p: &str) -> Auth {
    Auth::Basic(BasicAuth {
        username: u.into(),
        password: p.into(),
        extra: Extra::new(),
    })
}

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

/// The `mqtt` block of `Sensors` with client id `client_id`.
pub fn sensors_spec(client_id: &str) -> MqttSpec {
    MqttSpec {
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
    }
}

pub fn sensors() -> Request {
    let mut r = request("Sensors", RequestKind::Mqtt, "GET", "{{mqttUrl}}");
    r.auth = basic("sensor", "{{brokerPass}}");
    r.mqtt = Some(sensors_spec("{{device}}"));
    r
}

pub fn sensors_311() -> Request {
    let mut r = sensors();
    r.name = "Sensors 311".into();
    let spec = r.mqtt.as_mut().unwrap();
    spec.version = sendrook_model::MqttVersion::V311;
    spec.client_id = "sendrook-311".into();
    r
}

pub fn sensors_ws() -> Request {
    let mut r = sensors();
    r.name = "Sensors ws".into();
    r.url = "{{mqttWsUrl}}".into();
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

pub fn currency_spec(wsdl: &str, port: &str, version: SoapVersion) -> SoapSpec {
    SoapSpec {
        wsdl: wsdl.into(),
        service: "CurrencyConverter".into(),
        port: port.into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        extra: Extra::new(),
    }
}

pub fn currency() -> Request {
    let mut r = request(
        "CurrencyConverter",
        RequestKind::Soap,
        "POST",
        "{{soapBase}}/currency.asmx",
    );
    r.body = Body::raw(
        RawLang::Xml,
        envelope(SoapVersion::Soap11, "USD", "EUR", "10"),
    );
    r.soap = Some(currency_spec(
        "{{soapBase}}/currency.wsdl",
        "CurrencyConverterSoap",
        SoapVersion::Soap11,
    ));
    r
}

pub fn currency_12() -> Request {
    let mut r = currency();
    r.name = "CurrencyConverter 12".into();
    r.body = Body::raw(
        RawLang::Xml,
        envelope(SoapVersion::Soap12, "USD", "EUR", "10"),
    );
    r.soap = Some(currency_spec(
        "{{soapBase}}/currency.wsdl",
        "CurrencyConverterSoap12",
        SoapVersion::Soap12,
    ));
    r
}

pub fn currency_file() -> Request {
    let mut r = currency();
    r.name = "CurrencyConverter file".into();
    r.soap.as_mut().unwrap().wsdl = "wsdl/currency.wsdl".into();
    r
}

#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub local: Id,
    pub protocols: Id,
    pub sensors: Id,
    pub sensors_311: Id,
    pub sensors_ws: Id,
    pub currency: Id,
    pub currency_12: Id,
    pub currency_file: Id,
}

/// The `mqtt-soap-api` model for the three base URLs.
pub fn model(mqtt_url: &str, mqtt_ws_url: &str, soap_base: &str) -> (Workspace, Ids) {
    let mut pass = var("brokerPass", "");
    pass.secret = true;
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("mqttUrl", mqtt_url),
            var("mqttWsUrl", mqtt_ws_url),
            var("soapBase", soap_base),
            var("device", DEVICE),
            pass,
        ],
        extra: Extra::new(),
    };
    let all = [
        sensors(),
        sensors_311(),
        sensors_ws(),
        currency(),
        currency_12(),
        currency_file(),
    ];
    let ids = Ids {
        local: local.id,
        protocols: Id::new(),
        sensors: all[0].id,
        sensors_311: all[1].id,
        sensors_ws: all[2].id,
        currency: all[3].id,
        currency_12: all[4].id,
        currency_file: all[5].id,
    };
    let protocols = Collection {
        id: ids.protocols,
        name: "Protocols".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: all.into_iter().map(Item::Request).collect(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let ws = Workspace {
        default_env: None,
        id: Id::new(),
        name: "mqtt-soap-api".into(),
        format_version: 10,
        settings: RequestSettings::default(),
        collections: vec![protocols],
        examples: Default::default(),
        variables: vec![],
        environments: vec![local],
        extra: Extra::new(),
    };
    (ws, ids)
}

/// Request `id` of `ws`, mutably.
pub fn req_mut(ws: &mut Workspace, id: Id) -> &mut Request {
    fn find(items: &mut [Item], id: Id) -> Option<&mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&mut f.items, id),
        })
    }
    ws.collections
        .iter_mut()
        .find_map(|c| find(&mut c.items, id))
        .expect("no such request")
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut sendrook_workspace::FileIndex::default()).unwrap();
}

/// The three sample documents with `{{address}}` = `base`.
pub fn wsdl_docs(base: &str) -> [(&'static str, String); 3] {
    [
        ("currency.wsdl", CURRENCY_WSDL.replace("{{address}}", base)),
        ("types.xsd", TYPES_XSD.replace("{{address}}", base)),
        ("common.xsd", COMMON_XSD.replace("{{address}}", base)),
    ]
}

/// Writes the sample WSDL to `<root>/wsdl/` with `{{address}}` = `base`.
pub fn write_wsdl(root: &Path, base: &str) {
    let dir = root.join("wsdl");
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in wsdl_docs(base) {
        fs::write(dir.join(name), text).unwrap();
    }
}

/// The sample WSDL loaded from `<base>/currency.wsdl` (no network).
pub fn sample_wsdl(base: &str) -> Wsdl {
    let docs = wsdl_docs(base);
    let mut loader = Loader::new(Location::Url(
        url::Url::parse(&format!("{base}/currency.wsdl")).unwrap(),
    ));
    while let Some(at) = loader.pending().into_iter().next() {
        let Location::Url(u) = &at else {
            panic!("not a URL: {at:?}")
        };
        let name = u.path().rsplit('/').next().unwrap().to_string();
        let text = &docs.iter().find(|(n, _)| *n == name).unwrap().1;
        loader.add(&at, text.as_bytes()).unwrap();
    }
    loader.finish().unwrap()
}

/// `mqtt-soap-api` written to a fresh temp folder (no engine, no fixtures).
pub fn written(edit: impl FnOnce(&mut Workspace, &Ids)) -> (TempDir, PathBuf, Ids) {
    let (mut ws, ids) = model(
        "mqtt://127.0.0.1:1",
        "ws://127.0.0.1:2/mqtt",
        "http://127.0.0.1:3",
    );
    edit(&mut ws, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mqtt-soap-api");
    fs::create_dir_all(&root).unwrap();
    save_workspace(&root, &ws);
    (tmp, root, ids)
}

// ---------------------------------------------------------------- engine fixture

pub fn options(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        protocols: crate::support::mqtt_protocols(),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// How the fixtures and the machine settings are built.
pub struct Setup {
    pub mqtt: MqttOptions,
    pub soap: SoapOptions,
    /// The CA of a TLS fixture is an extra root of the machine settings.
    pub trust_ca: bool,
    /// Machine network settings (CA roots are added to it).
    pub network: Option<NetworkSettings>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            mqtt: MqttOptions::default(),
            soap: SoapOptions::default(),
            trust_ca: true,
            network: None,
        }
    }
}

impl Setup {
    pub fn broker(mqtt: MqttOptions) -> Setup {
        Setup {
            mqtt,
            ..Setup::default()
        }
    }
}

/// `mqtt-soap-api` open on an engine: trusted, `Local` selected,
/// `brokerPass` = `s3cret-9f`.
pub struct Fx {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub shared: Arc<EngineShared>,
    pub engine: Engine,
    pub mqtt: MqttFixture,
    pub soap: SoapFixture,
    pub ids: Ids,
    pub model: Workspace,
}

pub async fn fx() -> Fx {
    fx_full(Setup::default(), |_, _| {}).await
}

pub async fn fx_with(edit: impl FnOnce(&mut Workspace, &Ids)) -> Fx {
    fx_full(Setup::default(), edit).await
}

pub async fn with_broker(mqtt: MqttOptions) -> Fx {
    fx_full(Setup::broker(mqtt), |_, _| {}).await
}

pub async fn fx_full(setup: Setup, edit: impl FnOnce(&mut Workspace, &Ids)) -> Fx {
    let ws = setup.mqtt.ws;
    let mqtt = mqtt::spawn(setup.mqtt);
    let soap = soap::spawn(setup.soap);
    let (mqtt_url, ws_url) = if ws {
        ("mqtt://127.0.0.1:1".to_string(), mqtt.url())
    } else {
        (mqtt.url(), "ws://127.0.0.1:1/mqtt".to_string())
    };
    let (mut model, ids) = model(&mqtt_url, &ws_url, &soap.base());
    edit(&mut model, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("mqtt-soap-api");
    fs::create_dir_all(&root).unwrap();
    let root = dunce::canonicalize(root).unwrap();
    save_workspace(&root, &model);
    write_wsdl(&root, &soap.base());
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let mut shared_options = options(&store, data.path());
    let mut network = setup.network;
    if setup.trust_ca {
        for (name, pem) in [("mqtt-ca.pem", &mqtt.ca_pem), ("soap-ca.pem", &soap.ca_pem)] {
            if let Some(pem) = pem {
                let file = data.path().join(name);
                fs::write(&file, pem).unwrap();
                network
                    .get_or_insert_with(NetworkSettings::default)
                    .ca_cert_paths
                    .push(file.to_string_lossy().into_owned());
            }
        }
    }
    shared_options.network = network;
    let shared = EngineShared::new(shared_options).unwrap();
    let engine = Engine::with_shared(shared.clone());
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.local)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.local },
            "brokerPass".into(),
            BROKER_PASS.into(),
        )
        .await
        .unwrap();
    Fx {
        tmp,
        root,
        data,
        store,
        shared,
        engine,
        mqtt,
        soap,
        ids,
        model,
    }
}

impl Fx {
    /// Applies `edit` to the draft of request `id` (not saved).
    pub async fn edit(&self, id: Id, edit: RequestEdit) {
        self.engine.edit_request(id, edit).await.unwrap();
    }

    pub async fn request(&self, id: Id) -> Request {
        self.engine.request(id).await.unwrap().request
    }

    /// Changes the `mqtt` block of request `id` (draft).
    pub async fn mqtt_spec(&self, id: Id, change: impl FnOnce(&mut MqttSpec)) {
        let mut spec = self.request(id).await.mqtt.unwrap_or_default();
        change(&mut spec);
        self.edit(id, RequestEdit::Mqtt(Some(spec))).await;
    }

    /// Changes the `soap` block of request `id` (draft).
    pub async fn soap_spec(&self, id: Id, change: impl FnOnce(&mut SoapSpec)) {
        let mut spec = self.request(id).await.soap.unwrap_or_default();
        change(&mut spec);
        self.edit(id, RequestEdit::Soap(Some(spec))).await;
    }

    /// Changes the settings of request `id` (draft).
    pub async fn settings(&self, id: Id, change: impl FnOnce(&mut RequestSettings)) {
        let mut settings = self.request(id).await.settings;
        change(&mut settings);
        self.edit(id, RequestEdit::Settings(settings)).await;
    }

    /// Opens a session of `id` in tab `tab`, panicking on an error.
    pub async fn live(&self, tab: &str, id: Id) -> Live {
        match open_live(&self.engine, tab, id).await {
            Ok(live) => live,
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        }
    }

    /// Opens `id` and waits for `Open`.
    pub async fn open(&self, tab: &str, id: Id) -> (Live, SessionHandshake) {
        let mut live = self.live(tab, id).await;
        let hs = live.opened().await;
        (live, hs)
    }

    /// Opens `Sensors` without its spec subscriptions and waits for `Open`.
    pub async fn open_bare(&self, tab: &str) -> Live {
        self.mqtt_spec(self.ids.sensors, |s| s.subscriptions.clear())
            .await;
        self.open(tab, self.ids.sensors).await.0
    }

    /// The error opening `id` failed with (`open_session` or `Closed {by: error}`).
    pub async fn failure(&self, tab: &str, id: Id) -> (String, BTreeMap<String, String>) {
        match open_live(&self.engine, tab, id).await {
            Err(e) => err_parts(&e),
            Ok(mut live) => live.closed_by_error().await,
        }
    }

    /// Broker records of packet `name`.
    pub fn packets(&self, name: &str) -> Vec<MqttRecord> {
        named(&self.mqtt, name)
    }

    /// Waits (≤ 5 s) for `n` broker records of packet `name` and returns them.
    pub async fn wait_packets(&self, name: &str, n: usize) -> Vec<MqttRecord> {
        eventually(|| self.packets(name).len() >= n, name).await;
        self.packets(name)
    }

    pub async fn history_count(&self) -> usize {
        self.engine.history_idle().await;
        self.engine
            .history_list(history_query())
            .await
            .unwrap()
            .entries
            .len()
    }

    /// History entries newer than the first `before`, waiting (≤ 5 s) for at least one.
    pub async fn new_entries(&self, before: usize) -> Vec<HistorySummary> {
        let until = Instant::now() + WAIT;
        loop {
            self.engine.history_idle().await;
            let page = self.engine.history_list(history_query()).await.unwrap();
            if page.entries.len() > before {
                let n = page.entries.len() - before;
                return page.entries.into_iter().take(n).collect();
            }
            assert!(Instant::now() < until, "no new history entry");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The stored body of history entry `id`, line by line.
    pub async fn body_lines(&self, id: Id) -> Vec<String> {
        self.engine.history_view("hist", id).await.unwrap();
        self.engine
            .response_text("hist", TextMode::Raw, 0, 10_000)
            .await
            .unwrap()
            .lines
    }

    pub fn console(&self) -> Vec<ConsoleEntry> {
        self.engine
            .console_list(ConsoleFilter::default())
            .entries
            .iter()
            .map(|s| self.engine.console_get(s.id).unwrap())
            .collect()
    }

    /// SOAP fixture requests of `method` to `path`.
    pub fn soap_hits(&self, method: &str, path: &str) -> Vec<soap::RecordedRequest> {
        self.soap
            .requests()
            .into_iter()
            .filter(|r| r.method == method && r.path == path)
            .collect()
    }
}

/// Records of packet `name` on `broker`.
pub fn named(broker: &MqttFixture, name: &str) -> Vec<MqttRecord> {
    broker
        .packets()
        .into_iter()
        .filter(|p| p.packet == name)
        .collect()
}

pub fn history_query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    }
}

/// JSON rows of history body lines.
pub fn rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

// ---------------------------------------------------------------- errors

pub fn err_parts(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

pub fn err_of<T>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => err_parts(&e),
    }
}

pub fn arg<'a>(args: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    args.get(key).map(String::as_str)
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

/// Values of `name` (any case) in a header list.
pub fn values(headers: &[(String, String)], name: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .collect()
}

pub fn text_msg(text: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Text,
        text: text.into(),
    }
}

pub fn publish(topic: &str, payload: &str, qos: u8, retain: bool) -> MqttPublish {
    MqttPublish {
        topic: topic.into(),
        payload: text_msg(payload),
        qos,
        retain,
    }
}

pub fn subscribe(filter: &str, qos: u8) -> sendrook_model::MqttSubscribe {
    sendrook_model::MqttSubscribe {
        filter: filter.into(),
        qos,
    }
}

// ---------------------------------------------------------------- sessions

/// A live session: its handle and every event, forwarded from the bounded channel the
/// engine writes so that the engine never waits on the test. `seen` keeps every event
/// read so far.
pub struct Live {
    pub tab: String,
    pub handle: SessionHandle,
    pub cancel: CancellationToken,
    pub rx: mpsc::UnboundedReceiver<SessionEvent>,
    pub seen: Vec<SessionEvent>,
    pub opened_at: Option<Instant>,
}

pub async fn open_live(engine: &Engine, tab: &str, id: Id) -> Result<Live, EngineError> {
    let (tx, mut bounded) = mpsc::channel(256);
    let (fwd, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(e) = bounded.recv().await {
            if fwd.send(e).is_err() {
                return;
            }
        }
    });
    let cancel = CancellationToken::new();
    engine
        .open_session(tab, id, SendContext::default(), tx, cancel.clone())
        .await
        .map(|handle| Live {
            tab: tab.to_string(),
            handle,
            cancel,
            rx,
            seen: Vec::new(),
            opened_at: None,
        })
}

impl Live {
    /// The next event (≤ 5 s).
    pub async fn next(&mut self) -> SessionEvent {
        self.next_within(WAIT)
            .await
            .expect("no session event within 5 s")
    }

    /// The next event within `max`, `None` when none came.
    pub async fn next_within(&mut self, max: Duration) -> Option<SessionEvent> {
        match tokio::time::timeout(max, self.rx.recv()).await {
            Ok(Some(e)) => {
                if matches!(e, SessionEvent::Open { .. }) {
                    self.opened_at = Some(Instant::now());
                }
                self.seen.push(e.clone());
                Some(e)
            }
            _ => None,
        }
    }

    /// The `Open` handshake (panics when the session closes first).
    pub async fn opened(&mut self) -> SessionHandshake {
        loop {
            match self.next().await {
                SessionEvent::Open { handshake } => return handshake,
                SessionEvent::Closed { by, .. } => panic!("closed before open: {by:?}"),
                _ => {}
            }
        }
    }

    /// The first message matching `pred` (other events skipped).
    pub async fn message(&mut self, pred: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
        if let Some(m) = self.messages().into_iter().find(|m| pred(m)) {
            return m;
        }
        loop {
            if let SessionEvent::Message(m) = self.next().await
                && pred(&m)
            {
                return m;
            }
        }
    }

    /// A new message matching `pred` within `max`, `None` when none came.
    pub async fn message_within(
        &mut self,
        max: Duration,
        pred: impl Fn(&SessionMessage) -> bool,
    ) -> Option<SessionMessage> {
        let until = Instant::now() + max;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.next_within(left).await {
                Some(SessionEvent::Message(m)) if pred(&m) => return Some(m),
                Some(_) => {}
                None => return None,
            }
        }
    }

    /// The first `Reconnecting` event (other events skipped).
    pub async fn reconnecting(&mut self) -> (u32, u64) {
        loop {
            if let SessionEvent::Reconnecting { attempt, delay_ms } = self.next().await {
                return (attempt, delay_ms);
            }
        }
    }

    /// The `Closed` event (other events skipped).
    pub async fn closed(&mut self) -> (Option<u16>, Option<String>, CloseBy) {
        self.closed_within(WAIT).await
    }

    /// The `Closed` event, within `max` in all.
    pub async fn closed_within(&mut self, max: Duration) -> (Option<u16>, Option<String>, CloseBy) {
        let until = Instant::now() + max;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.next_within(left).await {
                Some(SessionEvent::Closed { code, reason, by }) => return (code, reason, by),
                Some(_) => {}
                None => panic!("no Closed within {max:?}"),
            }
        }
    }

    /// `(code, detail)` of a `Closed {by: error}` event.
    pub async fn closed_by_error(&mut self) -> (String, BTreeMap<String, String>) {
        by_error(self.closed().await.2)
    }

    /// Reads every event for `d`.
    pub async fn drain_for(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if self.next_within(left).await.is_none() {
                return;
            }
        }
    }

    /// Every message read so far.
    pub fn messages(&self) -> Vec<SessionMessage> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                SessionEvent::Message(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn open_count(&self) -> usize {
        self.seen
            .iter()
            .filter(|e| matches!(e, SessionEvent::Open { .. }))
            .count()
    }

    pub fn reconnects(&self) -> usize {
        self.seen
            .iter()
            .filter(|e| matches!(e, SessionEvent::Reconnecting { .. }))
            .count()
    }
}

/// The error of a `CloseBy::Error`.
pub fn by_error(by: CloseBy) -> (String, BTreeMap<String, String>) {
    match by {
        CloseBy::Error { error } => (error.code, error.detail),
        other => panic!("closed by {other:?}, not by an error"),
    }
}

/// A message row of `dir` / `kind` with `event`.
pub fn row(dir: MessageDir, kind: MessageKind, event: &str) -> impl Fn(&SessionMessage) -> bool {
    let event = event.to_string();
    move |m| m.dir == dir && m.kind == kind && m.event.as_deref() == Some(event.as_str())
}

/// A received PUBLISH row on `topic`.
pub fn got_publish(topic: &str) -> impl Fn(&SessionMessage) -> bool {
    let topic = topic.to_string();
    move |m| {
        m.dir == MessageDir::Received
            && m.event.as_deref() == Some("PUBLISH")
            && m.topic.as_deref() == Some(topic.as_str())
    }
}

/// Waits (≤ 5 s) until `cond` holds.
pub async fn eventually(mut cond: impl FnMut() -> bool, what: &str) {
    let until = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
