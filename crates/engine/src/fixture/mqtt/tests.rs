//! The broker driven by a raw client built on the same codec.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use rumqttc::mqttbytes::{QoS as QoS4, v4};
use rumqttc::v5::mqttbytes::{QoS, v5};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_util::bytes::{Bytes, BytesMut};

use super::{Link, MqttFixture, MqttOptions, MqttRecord, header, spawn};
use crate::fixture::Io;

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(300);

struct Client {
    link: Link,
    buf: BytesMut,
}

impl Client {
    async fn tcp(fx: &MqttFixture) -> Client {
        let tcp = TcpStream::connect(fx.addr).await.unwrap();
        Client::new(Link::Raw(Box::new(tcp)))
    }

    fn new(link: Link) -> Client {
        Client {
            link,
            buf: BytesMut::new(),
        }
    }

    async fn write(&mut self, bytes: &[u8]) {
        assert!(self.link.write(bytes).await, "client write");
    }

    async fn send5(&mut self, packet: v5::Packet) {
        let mut buf = BytesMut::new();
        packet.write(&mut buf, None).unwrap();
        self.write(&buf).await;
    }

    async fn send4(&mut self, packet: v4::Packet) {
        let mut buf = BytesMut::new();
        packet.write(&mut buf, 1 << 20).unwrap();
        self.write(&buf).await;
    }

    /// The next whole packet as bytes; `None` once the broker closed.
    async fn frame(&mut self) -> Option<BytesMut> {
        let text_frames = AtomicUsize::new(0);
        loop {
            if let Ok(Some((head, len))) = header(&self.buf)
                && self.buf.len() >= head + len
            {
                return Some(self.buf.split_to(head + len));
            }
            let read = self.link.read(&mut self.buf, &text_frames);
            if !timeout(WAIT, read)
                .await
                .expect("broker answers within 5 s")
            {
                return None;
            }
        }
    }

    async fn next5(&mut self) -> v5::Packet {
        let mut frame = self.frame().await.expect("open connection");
        v5::Packet::read(&mut frame, None).unwrap()
    }

    async fn next4(&mut self) -> v4::Packet {
        let mut frame = self.frame().await.expect("open connection");
        v4::Packet::read(&mut frame, 1 << 20).unwrap()
    }

    /// Nothing arrives for [`QUIET`].
    async fn quiet(&mut self) -> bool {
        timeout(QUIET, self.frame()).await.is_err()
    }

    async fn closed(&mut self) -> bool {
        self.frame().await.is_none()
    }

    /// CONNECT v5 and the CONNACK.
    async fn connect5(&mut self, connect: v5::Packet) -> v5::ConnAck {
        self.send5(connect).await;
        match self.next5().await {
            v5::Packet::ConnAck(ack) => ack,
            other => panic!("expected CONNACK, got {other:?}"),
        }
    }

    /// SUBSCRIBE v5 and the SUBACK reason codes.
    async fn subscribe5(
        &mut self,
        pkid: u16,
        filters: &[(&str, u8)],
    ) -> Vec<v5::SubscribeReasonCode> {
        self.send5(subscribe5(pkid, filters)).await;
        match self.next5().await {
            v5::Packet::SubAck(ack) if ack.pkid == pkid => ack.return_codes,
            other => panic!("expected SUBACK {pkid}, got {other:?}"),
        }
    }

    async fn publish5(&mut self) -> v5::Publish {
        match self.next5().await {
            v5::Packet::Publish(p) => p,
            other => panic!("expected PUBLISH, got {other:?}"),
        }
    }

    /// PINGREQ → PINGRESP: every packet sent before has been handled.
    async fn sync5(&mut self) {
        self.send5(v5::Packet::PingReq(v5::PingReq)).await;
        assert!(matches!(self.next5().await, v5::Packet::PingResp(_)));
    }
}

fn qos(q: u8) -> QoS {
    rumqttc::v5::mqttbytes::qos(q).unwrap()
}

fn connect5(id: &str, clean: bool) -> v5::Packet {
    v5::Packet::Connect(
        v5::Connect {
            keep_alive: 60,
            client_id: id.to_owned(),
            clean_start: clean,
            properties: None,
        },
        None,
        None,
    )
}

/// [`connect5`] with a Session Expiry Interval.
fn connect5_expiring(id: &str, clean: bool, expiry: u32) -> v5::Packet {
    let v5::Packet::Connect(mut connect, will, login) = connect5(id, clean) else {
        unreachable!()
    };
    connect.properties = Some(v5::ConnectProperties {
        session_expiry_interval: Some(expiry),
        ..v5::ConnectProperties::new()
    });
    v5::Packet::Connect(connect, will, login)
}

fn with_will(packet: v5::Packet, topic: &str, payload: &str, retain: bool) -> v5::Packet {
    let v5::Packet::Connect(connect, _, login) = packet else {
        unreachable!()
    };
    let will = v5::LastWill::new(topic, payload, QoS::AtLeastOnce, retain, None);
    v5::Packet::Connect(connect, Some(will), login)
}

fn connect4(id: &str, username: Option<&str>) -> v4::Packet {
    let mut connect = v4::Connect::new(id);
    connect.login = username.map(|u| v4::Login::new(u, "pw"));
    v4::Packet::Connect(connect)
}

fn subscribe5(pkid: u16, filters: &[(&str, u8)]) -> v5::Packet {
    v5::Packet::Subscribe(v5::Subscribe {
        pkid,
        filters: filters
            .iter()
            .map(|(f, q)| v5::Filter::new(*f, qos(*q)))
            .collect(),
        properties: None,
    })
}

fn publish5(topic: &str, payload: &str, q: u8, retain: bool, pkid: u16) -> v5::Packet {
    v5::Packet::Publish(v5::Publish {
        qos: qos(q),
        retain,
        topic: Bytes::from(topic.to_owned()),
        pkid,
        payload: Bytes::from(payload.to_owned()),
        ..v5::Publish::default()
    })
}

fn names(records: &[MqttRecord]) -> Vec<&str> {
    records.iter().map(|r| r.packet.as_str()).collect()
}

#[tokio::test]
async fn v5_connect_subscribe_retained_and_qos_flows() {
    let fx = spawn(MqttOptions::default());
    assert_eq!(fx.url(), format!("mqtt://127.0.0.1:{}", fx.addr.port()));
    let mut c = Client::tcp(&fx).await;
    let v5::Packet::Connect(connect, will, _) =
        with_will(connect5("c1", true), "devices/c1/status", "offline", true)
    else {
        unreachable!()
    };
    let login = Some(v5::Login::new("sensor", "s3cret-9f"));
    let ack = c.connect5(v5::Packet::Connect(connect, will, login)).await;
    assert!(!ack.session_present);
    assert_eq!(ack.code, v5::ConnectReturnCode::Success);
    let rec = fx.packets().remove(0);
    assert_eq!(
        rec,
        MqttRecord {
            version: 5,
            packet: "CONNECT".to_owned(),
            client_id: Some("c1".to_owned()),
            clean: Some(true),
            keep_alive: Some(60),
            username: Some("sensor".to_owned()),
            password: Some("s3cret-9f".to_owned()),
            will: Some(("devices/c1/status".to_owned(), b"offline".to_vec(), 1, true)),
            ..MqttRecord::default()
        }
    );

    // Shared and forbidden filters; the retained value arrives with retain = 1.
    let codes = c
        .subscribe5(
            1,
            &[
                ("sensors/#", 1),
                ("forbidden/#", 1),
                ("$share/g1/sensors/#", 1),
            ],
        )
        .await;
    assert_eq!(
        codes,
        vec![
            v5::SubscribeReasonCode::Success(QoS::AtLeastOnce),
            v5::SubscribeReasonCode::NotAuthorized,
            v5::SubscribeReasonCode::Success(QoS::AtLeastOnce),
        ]
    );
    let retained = c.publish5().await;
    assert_eq!(
        (
            &retained.topic[..],
            &retained.payload[..],
            retained.qos,
            retained.retain
        ),
        (&b"sensors/temp"[..], &b"21.5"[..], QoS::AtLeastOnce, true)
    );
    c.send5(v5::Packet::PubAck(v5::PubAck::new(retained.pkid, None)))
        .await;

    fx.publish("sensors/hum", b"55", 0, false);
    let live = c.publish5().await;
    assert_eq!(
        (&live.topic[..], &live.payload[..]),
        (&b"sensors/hum"[..], &b"55"[..])
    );

    // QoS 1 from the client: PUBACK, stored as retained, routed back with retain = 0.
    c.send5(publish5("sensors/a", "1", 1, true, 7)).await;
    assert!(matches!(c.next5().await, v5::Packet::PubAck(a) if a.pkid == 7));
    let routed = c.publish5().await;
    assert_eq!(
        (&routed.topic[..], routed.retain),
        (&b"sensors/a"[..], false)
    );
    c.send5(v5::Packet::PubAck(v5::PubAck::new(routed.pkid, None)))
        .await;
    assert_eq!(fx.retained("sensors/a"), Some(b"1".to_vec()));

    // QoS 2 from the client: PUBREC, then PUBREL → PUBCOMP.
    c.send5(publish5("sensors/b", "2", 2, false, 8)).await;
    assert!(matches!(c.next5().await, v5::Packet::PubRec(a) if a.pkid == 8));
    let routed = c.publish5().await;
    assert_eq!(routed.qos, QoS::AtLeastOnce);
    c.send5(v5::Packet::PubAck(v5::PubAck::new(routed.pkid, None)))
        .await;
    c.send5(v5::Packet::PubRel(v5::PubRel::new(8, None))).await;
    assert!(matches!(c.next5().await, v5::Packet::PubComp(a) if a.pkid == 8));

    // `sensors/slow` gets no ack but is still routed.
    c.send5(publish5("sensors/slow", "3", 1, false, 9)).await;
    let routed = c.publish5().await;
    assert_eq!(&routed.topic[..], b"sensors/slow");
    c.send5(v5::Packet::PubAck(v5::PubAck::new(routed.pkid, None)))
        .await;

    // QoS 2 from the broker: PUBLISH → PUBREC → PUBREL → PUBCOMP.
    let codes = c.subscribe5(2, &[("q2/#", 2)]).await;
    assert_eq!(
        codes,
        vec![v5::SubscribeReasonCode::Success(QoS::ExactlyOnce)]
    );
    fx.publish("q2/x", b"z", 2, false);
    let exact = c.publish5().await;
    assert_eq!(exact.qos, QoS::ExactlyOnce);
    c.send5(v5::Packet::PubRec(v5::PubRec::new(exact.pkid, None)))
        .await;
    assert!(matches!(c.next5().await, v5::Packet::PubRel(r) if r.pkid == exact.pkid));
    c.send5(v5::Packet::PubComp(v5::PubComp::new(exact.pkid, None)))
        .await;
    c.sync5().await;
    let records = fx.packets();
    let subscribe = records.iter().find(|r| r.packet == "SUBSCRIBE").unwrap();
    assert_eq!(subscribe.packet_id, Some(1));
    assert_eq!(subscribe.filters[2], ("$share/g1/sensors/#".to_owned(), 1));
    let comp = records.iter().find(|r| r.packet == "PUBCOMP").unwrap();
    assert_eq!(comp.packet_id, Some(exact.pkid));

    // UNSUBSCRIBE stops delivery; DISCONNECT publishes no will.
    c.send5(v5::Packet::Unsubscribe(v5::Unsubscribe::new(
        "sensors/#",
        None,
    )))
    .await;
    assert!(matches!(c.next5().await, v5::Packet::UnsubAck(_)));
    fx.publish("sensors/hum", b"56", 0, false);
    assert!(c.quiet().await);
    c.write(&[0xE0, 0x00]).await;
    assert!(c.closed().await);
    let records = fx.packets();
    assert_eq!(
        names(&records[records.len() - 2..]),
        ["UNSUBSCRIBE", "DISCONNECT"]
    );
    assert_eq!(
        records[records.len() - 2].filters,
        [("sensors/#".to_owned(), 0)]
    );
    assert!(fx.wills().is_empty());
}

#[tokio::test]
async fn v311_session_and_refused_logins() {
    let fx = spawn(MqttOptions::default());
    let mut c = Client::tcp(&fx).await;
    c.send4(connect4("bad4", Some("bad"))).await;
    assert_eq!(&c.frame().await.unwrap()[..], [0x20, 0x02, 0x00, 0x04]);
    assert!(c.closed().await);

    let mut c = Client::tcp(&fx).await;
    let v5::Packet::Connect(connect, _, _) = connect5("bad5", true) else {
        unreachable!()
    };
    let ack = c
        .connect5(v5::Packet::Connect(
            connect,
            None,
            Some(v5::Login::new("bad", "x")),
        ))
        .await;
    assert_eq!(ack.code, v5::ConnectReturnCode::BadUserNamePassword);
    assert!(c.closed().await);

    let mut c = Client::tcp(&fx).await;
    c.send4(connect4("c4", Some("u"))).await;
    assert_eq!(
        c.next4().await,
        v4::Packet::ConnAck(v4::ConnAck::new(v4::ConnectReturnCode::Success, false))
    );
    c.send4(v4::Packet::Subscribe(v4::Subscribe::new_many([
        v4::SubscribeFilter::new("forbidden/#".to_owned(), QoS4::AtLeastOnce),
        v4::SubscribeFilter::new("x/#".to_owned(), QoS4::AtLeastOnce),
    ])))
    .await;
    let v4::Packet::SubAck(ack) = c.next4().await else {
        panic!("expected SUBACK")
    };
    assert_eq!(
        ack.return_codes,
        [
            v4::SubscribeReasonCode::Failure,
            v4::SubscribeReasonCode::Success(QoS4::AtLeastOnce)
        ]
    );
    let mut publish = v4::Publish::new("x/1", QoS4::AtLeastOnce, "p");
    publish.pkid = 5;
    c.send4(v4::Packet::Publish(publish)).await;
    assert_eq!(c.next4().await, v4::Packet::PubAck(v4::PubAck::new(5)));
    c.send4(v4::Packet::PingReq).await;
    // The routed copy comes after the PUBACK, then the PINGRESP.
    assert!(matches!(c.next4().await, v4::Packet::Publish(p) if p.topic == "x/1"));
    assert_eq!(c.next4().await, v4::Packet::PingResp);
    let connect = fx
        .packets()
        .into_iter()
        .find(|r| r.client_id.as_deref() == Some("c4"))
        .unwrap();
    assert_eq!(
        (connect.version, connect.username.as_deref()),
        (4, Some("u"))
    );
}

#[tokio::test]
async fn version_modes_answer_with_handwritten_frames() {
    let fx = spawn(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    });
    let mut c = Client::tcp(&fx).await;
    c.send5(connect5("v5", true)).await;
    assert_eq!(&c.frame().await.unwrap()[..], [0x20, 0x02, 0x00, 0x01]);
    assert!(c.closed().await);
    let mut c = Client::tcp(&fx).await;
    c.send4(connect4("v4", None)).await;
    assert!(
        matches!(c.next4().await, v4::Packet::ConnAck(a) if a.code == v4::ConnectReturnCode::Success)
    );

    let fx = spawn(MqttOptions {
        unsupported_v5: true,
        ..MqttOptions::default()
    });
    let mut c = Client::tcp(&fx).await;
    c.send5(connect5("v5", true)).await;
    assert_eq!(
        &c.frame().await.unwrap()[..],
        [0x20, 0x03, 0x00, 0x84, 0x00]
    );
    assert!(c.closed().await);

    let fx = spawn(MqttOptions {
        no_connack: true,
        ..MqttOptions::default()
    });
    let mut c = Client::tcp(&fx).await;
    c.send5(connect5("silent", true)).await;
    assert!(c.quiet().await);
    assert_eq!(names(&fx.packets()), ["CONNECT"]);

    let fx = spawn(MqttOptions {
        no_ping_resp: true,
        ..MqttOptions::default()
    });
    let mut c = Client::tcp(&fx).await;
    c.connect5(connect5("p", true)).await;
    c.send5(v5::Packet::PingReq(v5::PingReq)).await;
    assert!(c.quiet().await);
}

#[tokio::test]
async fn assigned_client_id_and_remembered_session() {
    let fx = spawn(MqttOptions::default());
    let mut c = Client::tcp(&fx).await;
    let ack = c.connect5(connect5("", true)).await;
    let assigned = ack.properties.and_then(|p| p.assigned_client_identifier);
    assert_eq!(assigned.as_deref(), Some("auto-1"));
    assert_eq!(fx.packets()[0].client_id.as_deref(), Some(""));

    let mut c = Client::tcp(&fx).await;
    assert!(
        !c.connect5(connect5_expiring("keep", false, 60))
            .await
            .session_present
    );
    c.subscribe5(1, &[("sensors/#", 0)]).await;
    c.publish5().await;
    c.write(&[0xE0, 0x00]).await;
    assert!(c.closed().await);

    let mut c = Client::tcp(&fx).await;
    assert!(c.connect5(connect5("keep", false)).await.session_present);
    c.write(&[0xE0, 0x00]).await;
    assert!(c.closed().await);

    // That connection set no expiry (0): its session ended with it.
    let mut c = Client::tcp(&fx).await;
    assert!(
        !c.connect5(connect5_expiring("keep", false, 60))
            .await
            .session_present
    );
    c.subscribe5(1, &[("sensors/#", 0)]).await;
    c.publish5().await;
    c.write(&[0xE0, 0x00]).await;
    assert!(c.closed().await);

    let mut c = Client::tcp(&fx).await;
    assert!(c.connect5(connect5("keep", false)).await.session_present);
    fx.publish("sensors/hum", b"1", 0, false);
    assert_eq!(&c.publish5().await.topic[..], b"sensors/hum");
    c.write(&[0xE0, 0x00]).await;
    assert!(c.closed().await);

    let mut c = Client::tcp(&fx).await;
    assert!(!c.connect5(connect5("keep", true)).await.session_present);
    fx.publish("sensors/hum", b"2", 0, false);
    assert!(c.quiet().await);
}

#[tokio::test]
async fn will_raw_bytes_server_disconnect_kill_and_restart() {
    let fx = spawn(MqttOptions::default());
    let mut watcher = Client::tcp(&fx).await;
    watcher.connect5(connect5("watcher", true)).await;
    watcher.subscribe5(1, &[("devices/#", 1)]).await;

    let mut dropped = Client::tcp(&fx).await;
    dropped
        .connect5(with_will(
            connect5("b", true),
            "devices/b/status",
            "offline",
            false,
        ))
        .await;
    drop(dropped);
    let will = watcher.publish5().await;
    assert_eq!(
        (&will.topic[..], &will.payload[..], will.retain),
        (&b"devices/b/status"[..], &b"offline"[..], false)
    );
    let wills = fx.wills();
    assert_eq!(wills.len(), 1);
    assert_eq!(
        (wills[0].topic.as_deref(), wills[0].client_id.as_deref()),
        (Some("devices/b/status"), Some("b"))
    );

    fx.send_raw(&[0xD0, 0x00]);
    assert_eq!(&watcher.frame().await.unwrap()[..], [0xD0, 0x00]);
    fx.server_disconnect();
    assert_eq!(&watcher.frame().await.unwrap()[..], [0xE0, 0x00]);
    assert!(watcher.closed().await);

    let mut killed = Client::tcp(&fx).await;
    killed
        .connect5(with_will(
            connect5("k", true),
            "devices/k/status",
            "gone",
            true,
        ))
        .await;
    fx.kill();
    assert!(killed.closed().await);
    assert!(TcpStream::connect(fx.addr).await.is_err());
    assert_eq!(fx.wills().len(), 2);
    assert_eq!(fx.retained("devices/k/status"), Some(b"gone".to_vec()));

    fx.restart();
    let mut again = Client::tcp(&fx).await;
    again.connect5(connect5("again", true)).await;
    assert_eq!(fx.retained("sensors/temp"), Some(b"21.5".to_vec()));
}

#[tokio::test]
async fn topic_alias_on_repeated_deliveries() {
    let fx = spawn(MqttOptions {
        alias: true,
        ..MqttOptions::default()
    });
    let mut c = Client::tcp(&fx).await;
    c.connect5(connect5("a", true)).await;
    c.subscribe5(1, &[("a/#", 0)]).await;
    fx.publish("a/x", b"1", 0, false);
    fx.publish("a/x", b"2", 0, false);
    let alias = |p: &v5::Publish| p.properties.as_ref().and_then(|p| p.topic_alias);
    let first = c.publish5().await;
    assert_eq!((&first.topic[..], alias(&first)), (&b"a/x"[..], Some(1)));
    let second = c.publish5().await;
    assert_eq!((&second.topic[..], alias(&second)), (&b""[..], Some(1)));
}

#[tokio::test]
async fn tls_records_the_client_certificate() {
    let fx = spawn(MqttOptions {
        tls: true,
        ..MqttOptions::default()
    });
    assert_eq!(fx.url(), format!("mqtts://localhost:{}", fx.addr.port()));
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(fx.ca_pem.as_deref().unwrap().as_bytes()).unwrap())
        .unwrap();
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "sendrook-client");
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_client_auth_cert(
            vec![cert.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .unwrap();
    let tcp = TcpStream::connect(fx.addr).await.unwrap();
    let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .unwrap();
    let mut c = Client::new(Link::Raw(Box::new(tls)));
    c.connect5(connect5("t", true)).await;
    assert_eq!(fx.client_certs(), ["sendrook-client"]);
}

async fn ws_client(fx: &MqttFixture, path: &str) -> Result<(Client, Option<String>), WsError> {
    let mut req = format!("ws://127.0.0.1:{}{path}", fx.addr.port())
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("sec-websocket-protocol", "mqtt".parse().unwrap());
    let io: Box<dyn Io> = Box::new(TcpStream::connect(fx.addr).await.unwrap());
    let (ws, resp) = tokio_tungstenite::client_async(req, io).await?;
    let protocol = resp
        .headers()
        .get("sec-websocket-protocol")
        .map(|v| v.to_str().unwrap().to_owned());
    Ok((Client::new(Link::Ws(Box::new(ws))), protocol))
}

#[tokio::test]
async fn websocket_binary_frames_and_text_count() {
    let fx = spawn(MqttOptions {
        ws: true,
        ..MqttOptions::default()
    });
    assert_eq!(fx.url(), format!("ws://127.0.0.1:{}/mqtt", fx.addr.port()));
    assert!(ws_client(&fx, "/other").await.is_err());
    let (mut c, protocol) = ws_client(&fx, "/mqtt").await.unwrap();
    assert_eq!(protocol.as_deref(), Some("mqtt"));
    let Link::Ws(ws) = &mut c.link else {
        unreachable!()
    };
    futures_util::SinkExt::send(ws.as_mut(), Message::text("hello"))
        .await
        .unwrap();
    c.connect5(connect5("w", true)).await;
    assert_eq!(fx.text_frames(), 1);
    let paths: Vec<String> = fx
        .handshakes()
        .into_iter()
        .map(|h| h.path_and_query)
        .collect();
    assert_eq!(paths, ["/other", "/mqtt"]);
}
