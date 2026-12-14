//! MQTT sessions: CONNECT/CONNACK inside `open_session`, the v5 → 3.1.1 fallback, and
//! the carriers (TCP, TLS, proxies, client certificates, WebSocket).
//!
//! The broker is the engine's `fixture::mqtt`: username `bad` is refused (v5 `0x86`,
//! 3.1.1 return code 4), `v311_only` answers a v5 CONNECT with `20 02 00 01`,
//! `unsupported_v5` with `20 03 00 84 00`, `no_connack` never answers, an empty v5
//! client id is assigned `auto-<n>`. The helpers here are shared with the other MQTT
//! modules.

use std::time::Duration;

use sendrook_engine::fixture::RecordedHandshake;
use sendrook_engine::fixture::mqtt::{self, MqttFixture, MqttOptions, MqttRecord};
use sendrook_engine::{CancellationToken, EngineError, EngineShared, SessionHandle};
use sendrook_model::{
    Auth, HostClientCert, Id, Item, MessageDir, MessageKind, MqttSpec, MqttSubscription,
    MqttVersion, MqttWill, NetworkSettings, ProxyMode, Request, RequestKind, SavedPublish,
    SecretScope, SendContext, SessionEvent, SessionHandshake, SessionMessage, TrustDecision,
};
use sendrook_script::Limits;
use tempfile::TempDir;
use tokio::sync::mpsc;

use crate::support::{
    Fx, basic, bearer, both, collection, dump, environment, proxy, request, secret_var, store,
    team_options, var, workspace,
};

pub(crate) const PASSWORD: &str = "s3cret-9f";
pub(crate) const WAIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- model

/// `Sensors`: MQTT at `url`, Basic `sensor` / `{{brokerPass}}`, client id `{{device}}`,
/// keep-alive 60, will `devices/{{device}}/status` = `offline` QoS 1 retained,
/// subscription `sensors/#` QoS 1, saved publish `LED on`.
pub(crate) fn sensors(url: &str) -> Request {
    let mut r = request("Sensors", "GET", url);
    r.kind = RequestKind::Mqtt;
    r.auth = basic("sensor", "{{brokerPass}}");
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

/// `Sensors 311`: `Sensors` speaking 3.1.1 with client id `sendrook-311`.
pub(crate) fn sensors_311(url: &str) -> Request {
    let mut r = sensors(url);
    r.name = "Sensors 311".into();
    let spec = spec(&mut r);
    spec.version = MqttVersion::V311;
    spec.client_id = "sendrook-311".into();
    r
}

pub(crate) fn spec(r: &mut Request) -> &mut MqttSpec {
    r.mqtt.get_or_insert_with(MqttSpec::default)
}

pub(crate) fn broker(opts: MqttOptions) -> MqttFixture {
    mqtt::spawn(opts)
}

// ---------------------------------------------------------------- lab

pub(crate) struct Lab {
    pub fx: Fx,
    _data: TempDir,
    ids: Vec<Id>,
}

/// One open session: its handle, its events and every event read so far.
#[allow(
    dead_code,
    reason = "the other MQTT modules send and cancel through it"
)]
pub(crate) struct Live {
    pub handle: SessionHandle,
    pub rx: mpsc::Receiver<SessionEvent>,
    pub cancel: CancellationToken,
    pub seen: Vec<SessionEvent>,
}

/// A workspace with `requests` and environment `Local` (`device` = `sendrook-1`, secret
/// `brokerPass` = `s3cret-9f`), selected; `network` as the engine's network settings.
pub(crate) async fn lab(requests: Vec<Request>, network: Option<NetworkSettings>) -> Lab {
    let ids = requests.iter().map(|r| r.id).collect();
    let items = requests.into_iter().map(Item::Request).collect();
    let mut ws = workspace(vec![collection("Protocols", items)]);
    let env = environment(
        "Local",
        vec![var("device", "sendrook-1"), secret_var("brokerPass")],
    );
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let mut options = team_options(&store, data.path(), Limits::default());
    options.network = network;
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    (fx.engine)
        .secret_set(
            SecretScope::Environment { id: local },
            "brokerPass".into(),
            PASSWORD.into(),
        )
        .await
        .unwrap();
    Lab {
        fx,
        _data: data,
        ids,
    }
}

type Tried = (
    Result<SessionHandle, EngineError>,
    mpsc::Receiver<SessionEvent>,
    CancellationToken,
);

impl Lab {
    /// Opens request `index` on tab `tab`.
    pub(crate) async fn try_open(&self, tab: &str, index: usize) -> Tried {
        let (tx, rx) = mpsc::channel(256);
        let cancel = CancellationToken::new();
        let r = (self.fx.engine)
            .open_session(
                tab,
                self.ids[index],
                SendContext::default(),
                tx,
                cancel.clone(),
            )
            .await;
        (r, rx, cancel)
    }

    /// Opens request `index` on tab `tab`, panicking on an error.
    pub(crate) async fn open(&self, tab: &str, index: usize) -> Live {
        let (r, rx, cancel) = self.try_open(tab, index).await;
        let handle = match r {
            Ok(handle) => handle,
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        };
        Live {
            handle,
            rx,
            cancel,
            seen: Vec::new(),
        }
    }
}

impl Live {
    /// The next event, recorded in `seen`.
    pub(crate) async fn next(&mut self) -> SessionEvent {
        let e = tokio::time::timeout(WAIT, self.rx.recv())
            .await
            .unwrap_or_else(|_| panic!("no session event in time; seen {:?}", self.seen))
            .expect("events channel closed");
        self.seen.push(e.clone());
        e
    }

    /// Reads events up to and including the first one `stop` accepts.
    pub(crate) async fn until(&mut self, stop: impl Fn(&SessionEvent) -> bool) -> SessionEvent {
        loop {
            let e = self.next().await;
            if stop(&e) {
                return e;
            }
        }
    }

    /// Reads up to `SessionEvent::Open`; its handshake.
    pub(crate) async fn opened(&mut self) -> SessionHandshake {
        match self.until(|e| matches!(e, SessionEvent::Open { .. })).await {
            SessionEvent::Open { handshake } => handshake,
            _ => unreachable!(),
        }
    }

    /// Reads events for `wait`, or until the channel closes.
    pub(crate) async fn drain(&mut self, wait: Duration) {
        let until = tokio::time::Instant::now() + wait;
        while let Ok(Some(e)) = tokio::time::timeout_at(until, self.rx.recv()).await {
            self.seen.push(e);
        }
    }

    pub(crate) fn rows(&self) -> Vec<SessionMessage> {
        (self.seen.iter())
            .filter_map(|e| match e {
                SessionEvent::Message(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn opens(&self) -> usize {
        (self.seen.iter())
            .filter(|e| matches!(e, SessionEvent::Open { .. }))
            .count()
    }

    /// The first row whose `event` is `name`.
    pub(crate) fn event_row(&self, name: &str) -> SessionMessage {
        (self.rows().into_iter())
            .find(|m| m.event.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no {name} row in {:?}", self.rows()))
    }
}

pub(crate) fn arg(e: &EngineError, key: &str) -> Option<String> {
    e.args().get(key).cloned()
}

pub(crate) fn err_of(r: Result<SessionHandle, EngineError>) -> EngineError {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

pub(crate) fn connects(fx: &MqttFixture) -> Vec<MqttRecord> {
    (fx.packets().into_iter())
        .filter(|p| p.packet == "CONNECT")
        .collect()
}

/// The single CONNECT the broker recorded.
pub(crate) fn only_connect(fx: &MqttFixture) -> MqttRecord {
    let all = connects(fx);
    assert_eq!(all.len(), 1, "{all:?}");
    all.into_iter().next().unwrap()
}

/// Polls `cond` for up to `WAIT`.
pub(crate) async fn eventually(what: &str, cond: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !cond() {
        assert!(start.elapsed() < WAIT, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// After a short wait, the broker still recorded no packet.
async fn no_packets(fx: &MqttFixture) {
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.packets().is_empty(), "{:?}", fx.packets());
}

fn json(preview: &str) -> serde_json::Value {
    serde_json::from_str(preview).unwrap_or_else(|e| panic!("{preview:?}: {e}"))
}

fn single(handshakes: Vec<RecordedHandshake>) -> RecordedHandshake {
    assert_eq!(handshakes.len(), 1, "{handshakes:?}");
    handshakes.into_iter().next().unwrap()
}

fn write(dir: &TempDir, name: &str, text: &str) -> String {
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// The TLS broker's CA as a trusted root.
fn trusting(dir: &TempDir, fx: &MqttFixture) -> NetworkSettings {
    NetworkSettings {
        ca_cert_paths: vec![write(dir, "ca.pem", fx.ca_pem.as_deref().unwrap())],
        ..Default::default()
    }
}

fn manual(url: &str, no_proxy: &str) -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_url: Some(url.to_owned()),
        no_proxy: no_proxy.to_owned(),
        ..Default::default()
    }
}

fn no_proxy() -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Off,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- CONNECT / CONNACK

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_connect_carries_client_id_session_login_and_will() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let c = only_connect(&fx);
    assert_eq!(c.version, 5);
    assert_eq!(c.client_id.as_deref(), Some("sendrook-1"));
    assert_eq!(c.clean, Some(true));
    assert_eq!(c.keep_alive, Some(60));
    assert_eq!(c.username.as_deref(), Some("sensor"));
    assert_eq!(c.password.as_deref(), Some(PASSWORD));
    assert_eq!(
        c.will,
        Some((
            "devices/sendrook-1/status".to_owned(),
            b"offline".to_vec(),
            1,
            true
        ))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_one_open_after_the_connack_row() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    live.drain(Duration::from_millis(300)).await;
    assert_eq!(live.opens(), 1, "{:?}", live.seen);
    let connack = (live.seen.iter())
        .position(
            |e| matches!(e, SessionEvent::Message(m) if m.event.as_deref() == Some("CONNACK")),
        )
        .unwrap_or_else(|| panic!("no CONNACK row in {:?}", live.seen));
    let open = (live.seen.iter())
        .position(|e| matches!(e, SessionEvent::Open { .. }))
        .unwrap();
    assert!(connack < open, "{:?}", live.seen);
    let row = live.event_row("CONNACK");
    assert_eq!(
        (row.dir, row.kind),
        (MessageDir::Received, MessageKind::Open)
    );
    assert_eq!(
        json(&row.preview)["session_present"],
        false,
        "{}",
        row.preview
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_connect_row_summarises_with_the_password_masked() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let row = live.event_row("CONNECT");
    assert_eq!((row.dir, row.kind), (MessageDir::Sent, MessageKind::Event));
    let summary = json(&row.preview);
    assert_eq!(summary["client_id"], "sendrook-1", "{}", row.preview);
    assert_eq!(summary["username"], "sensor", "{}", row.preview);
    assert_eq!(summary["password"], "***", "{}", row.preview);
    assert!(!row.preview.contains(PASSWORD), "{}", row.preview);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_tcp_handshake_is_connect_to_the_origin() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    assert_eq!(handshake.status, 0);
    assert_eq!(handshake.subprotocol.as_deref(), Some("mqtt/5"));
    assert_eq!(handshake.sent.method, "CONNECT");
    assert_eq!(
        handshake.sent.url,
        format!("mqtt://127.0.0.1:{}", fx.addr.port())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_spec_subscriptions_are_subscribed_after_open() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    eventually("SUBSCRIBE", || {
        fx.packets().iter().any(|p| p.packet == "SUBSCRIBE")
    })
    .await;
    let subscribe = (fx.packets().into_iter())
        .find(|p| p.packet == "SUBSCRIBE")
        .unwrap();
    assert_eq!(subscribe.filters, [("sensors/#".to_owned(), 1)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_empty_v5_client_id_is_assigned_by_the_broker() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).client_id = String::new();
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert_eq!(only_connect(&fx).client_id.as_deref(), Some(""));
    let row = live.event_row("CONNACK");
    assert!(
        row.preview.contains(r#""assigned_client_id":"auto-1""#),
        "{}",
        row.preview
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_refused_credentials_fail_the_open() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    r.auth = basic("bad", "{{brokerPass}}");
    let lab = lab(vec![r], None).await;
    let (r, mut rx, _cancel) = lab.try_open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "mqtt.connect_refused");
    assert_eq!(arg(&e, "code").as_deref(), Some("134"));
    assert_eq!(
        arg(&e, "reason").as_deref(),
        Some("bad_user_name_or_password")
    );
    while let Ok(e) = rx.try_recv() {
        assert!(!matches!(e, SessionEvent::Open { .. }), "{e:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_missing_connack_times_out_with_the_request_timeout() {
    let fx = broker(MqttOptions {
        no_connack: true,
        ..MqttOptions::default()
    });
    let mut r = sensors(&fx.url());
    r.settings.timeout_ms = Some(300);
    let lab = lab(vec![r], None).await;
    let (r, _rx, _cancel) = lab.try_open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "mqtt.connack_timeout");
    assert_eq!(arg(&e, "ms").as_deref(), Some("300"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_bearer_auth_warns_and_sends_no_login() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    r.auth = bearer("tok-1");
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    let warning = (handshake.warnings.iter())
        .find(|d| d.code == "mqtt.auth_unsupported")
        .unwrap_or_else(|| panic!("{:?}", handshake.warnings));
    assert_eq!(warning.args.get("auth").map(String::as_str), Some("bearer"));
    let c = only_connect(&fx);
    assert_eq!((c.username, c.password), (None, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_j_url_userinfo_is_the_login_without_auth() {
    let fx = broker(MqttOptions::default());
    let url = format!("mqtt://u1:pw1@127.0.0.1:{}", fx.addr.port());
    let mut r = sensors(&url);
    r.auth = Auth::None;
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    let c = only_connect(&fx);
    assert_eq!(c.username.as_deref(), Some("u1"));
    assert_eq!(c.password.as_deref(), Some("pw1"));
    assert!(!handshake.sent.url.contains("u1"), "{}", handshake.sent.url);
    assert!(!handshake.sent.url.contains('@'), "{}", handshake.sent.url);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_k_v311_empty_client_id_without_clean_start_is_refused_before_the_network() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors_311(&fx.url());
    spec(&mut r).client_id = String::new();
    spec(&mut r).clean_start = Some(false);
    let lab = lab(vec![r], None).await;
    let (r, _rx, _cancel) = lab.try_open("t", 0).await;
    assert_eq!(err_of(r).code(), "mqtt.client_id_required");
    no_packets(&fx).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_l_invalid_will_topic_is_refused_before_the_network() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).will.as_mut().unwrap().topic = "bad/#".into();
    let lab = lab(vec![r], None).await;
    let (r, _rx, _cancel) = lab.try_open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "mqtt.topic_invalid");
    assert_eq!(arg(&e, "topic").as_deref(), Some("bad/#"));
    no_packets(&fx).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_m_post_response_script_is_skipped_with_a_warning() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    r.scripts = both(
        "pm.environment.set('pre_ran', '1');",
        "pm.environment.set('post_ran', '1');",
    );
    let lab = lab(vec![r], None).await;
    (lab.fx.engine)
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    assert!(
        (handshake.warnings.iter()).any(|d| d.code == "session.post_skipped"),
        "{:?}",
        handshake.warnings
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    let local = dump(&lab.fx.engine.local_state().await.unwrap());
    assert!(local.contains("pre_ran"), "{local}");
    assert!(!local.contains("post_ran"), "{local}");
}

// ---------------------------------------------------------------- version fallback

/// `Sensors` against a broker that refuses v5: two CONNECTs (5 then 4), one `Open`.
async fn falls_back(opts: MqttOptions) {
    let fx = broker(opts);
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    live.drain(Duration::from_millis(300)).await;
    let versions: Vec<u8> = connects(&fx).iter().map(|c| c.version).collect();
    assert_eq!(versions, [5, 4]);
    assert_eq!(live.opens(), 1, "{:?}", live.seen);
    assert_eq!(handshake.subprotocol.as_deref(), Some("mqtt/3.1.1"));
    let fallback = live.event_row("mqtt.version_fallback");
    assert_eq!(
        (fallback.dir, fallback.kind),
        (MessageDir::Info, MessageKind::Text)
    );
    assert_eq!(fallback.preview, "3.1.1");
    let connack = live.event_row("CONNACK");
    assert_eq!(
        json(&connack.preview)["version"],
        "3.1.1",
        "{}",
        connack.preview
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_b_v311_only_broker_gets_a_second_connect_as_v4() {
    falls_back(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_unsupported_v5_reason_falls_back_the_same_way() {
    falls_back(MqttOptions {
        unsupported_v5: true,
        ..MqttOptions::default()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_v311_request_sends_only_a_v4_connect() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors_311(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    let c = only_connect(&fx);
    assert_eq!(c.version, 4);
    assert_eq!(c.client_id.as_deref(), Some("sendrook-311"));
    assert_eq!(handshake.subprotocol.as_deref(), Some("mqtt/3.1.1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_refusal_after_the_fallback_makes_no_third_connect() {
    let fx = broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    });
    let mut r = sensors(&fx.url());
    r.auth = basic("bad", "{{brokerPass}}");
    let lab = lab(vec![r], None).await;
    let (r, _rx, _cancel) = lab.try_open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "mqtt.connect_refused");
    assert_eq!(arg(&e, "code").as_deref(), Some("4"));
    assert_eq!(
        arg(&e, "reason").as_deref(),
        Some("bad_user_name_or_password")
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    let versions: Vec<u8> = connects(&fx).iter().map(|c| c.version).collect();
    assert_eq!(versions, [5, 4]);
}

// ---------------------------------------------------------------- TLS and proxies

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_mqtts_with_the_added_root_opens_with_tls() {
    let fx = broker(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    assert!(fx.url().starts_with("mqtts://localhost:"), "{}", fx.url());
    let dir = tempfile::tempdir().unwrap();
    let lab = lab(vec![sensors(&fx.url())], Some(trusting(&dir, &fx))).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    assert!(handshake.tls.is_some());
    assert_eq!(only_connect(&fx).client_id.as_deref(), Some("sendrook-1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_mqtts_without_the_root_fails_tls_before_connect() {
    let fx = broker(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    let lab = lab(vec![sensors(&fx.url())], Some(no_proxy())).await;
    let (r, _rx, _cancel) = lab.try_open("t", 0).await;
    assert_eq!(err_of(r).code(), "http.tls");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(connects(&fx).is_empty(), "{:?}", fx.packets());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_request_proxy_tunnels_mqtts_and_mqtt_with_connect() {
    let px = proxy(None);
    let tls = broker(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    let plain = broker(MqttOptions::default());
    let mut secure = sensors(&tls.url());
    secure.settings.proxy = Some(px.url.clone());
    let mut clear = sensors(&plain.url());
    clear.settings.proxy = Some(px.url.clone());
    let dir = tempfile::tempdir().unwrap();
    let lab = lab(vec![secure, clear], Some(trusting(&dir, &tls))).await;

    let mut first = lab.open("s", 0).await;
    first.opened().await;
    let mut second = lab.open("p", 1).await;
    second.opened().await;

    let hits: Vec<(String, String)> = (px.log().into_iter())
        .map(|h| (h.method, h.target))
        .collect();
    assert_eq!(
        hits,
        [
            (
                "CONNECT".to_owned(),
                format!("localhost:{}", tls.addr.port())
            ),
            (
                "CONNECT".to_owned(),
                format!("127.0.0.1:{}", plain.addr.port())
            ),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_no_proxy_host_bypasses_the_proxy() {
    let px = proxy(None);
    let fx = broker(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    let dir = tempfile::tempdir().unwrap();
    let network = NetworkSettings {
        ca_cert_paths: trusting(&dir, &fx).ca_cert_paths,
        ..manual(&px.url, "localhost")
    };
    let lab = lab(vec![sensors(&fx.url())], Some(network)).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert!(px.log().is_empty(), "{:?}", px.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_client_certificate_for_the_host_reaches_the_broker() {
    let fx = broker(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    let dir = tempfile::tempdir().unwrap();
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "sendrook-client");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ClientAuth];
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key).unwrap();
    let network = NetworkSettings {
        client_certs: vec![HostClientCert {
            host: "localhost".into(),
            cert_path: write(&dir, "client.pem", &cert.pem()),
            key_path: Some(write(&dir, "client.key", &key.serialize_pem())),
            extra: Default::default(),
        }],
        ..trusting(&dir, &fx)
    };
    let lab = lab(vec![sensors(&fx.url())], Some(network)).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert_eq!(fx.client_certs(), ["sendrook-client"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_k_settings_manual_proxy_tunnels_mqtt() {
    let px = proxy(None);
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], Some(manual(&px.url, ""))).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let hits: Vec<(String, String)> = (px.log().into_iter())
        .map(|h| (h.method, h.target))
        .collect();
    assert_eq!(
        hits,
        [(
            "CONNECT".to_owned(),
            format!("127.0.0.1:{}", fx.addr.port())
        )]
    );
}

// ---------------------------------------------------------------- WebSocket carrier

#[tokio::test(flavor = "multi_thread")]
async fn ac09_f_g_h_websocket_carrier_offers_mqtt_binary_frames_and_login_in_connect() {
    let fx = broker(MqttOptions {
        ws: true,
        ..MqttOptions::default()
    });
    let mut r = sensors(&fx.url());
    r.name = "Sensors ws".into();
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    let handshake = live.opened().await;
    assert_eq!(handshake.status, 101);
    assert_eq!(handshake.subprotocol.as_deref(), Some("mqtt"));
    let head = single(fx.handshakes());
    assert_eq!(head.path_and_query, "/mqtt");
    assert_eq!(head.offered, ["mqtt"]);
    assert!(
        !head.headers.iter().any(|(k, _)| k == "authorization"),
        "{:?}",
        head.headers
    );
    let c = only_connect(&fx);
    assert_eq!(c.username.as_deref(), Some("sensor"));
    assert_eq!(c.password.as_deref(), Some(PASSWORD));
    eventually("SUBSCRIBE", || {
        fx.packets().iter().any(|p| p.packet == "SUBSCRIBE")
    })
    .await;
    assert_eq!(fx.text_frames(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_i_wss_through_the_request_proxy_tunnels_with_connect() {
    let px = proxy(None);
    let fx = broker(MqttOptions {
        tls: true,
        ws: true,
        ..MqttOptions::default()
    });
    assert!(fx.url().starts_with("wss://localhost:"), "{}", fx.url());
    let mut r = sensors(&fx.url());
    r.settings.proxy = Some(px.url.clone());
    let dir = tempfile::tempdir().unwrap();
    let lab = lab(vec![r], Some(trusting(&dir, &fx))).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let hits: Vec<(String, String)> = (px.log().into_iter())
        .map(|h| (h.method, h.target))
        .collect();
    assert_eq!(
        hits,
        [(
            "CONNECT".to_owned(),
            format!("localhost:{}", fx.addr.port())
        )]
    );
}
