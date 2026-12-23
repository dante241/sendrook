//! MQTT sessions at their edges: a saved filter that is not one, the session expiry a
//! v5 CONNECT asks for, a broker closing the WebSocket, and a command whose write fails.
//!
//! The broker is `fixture::mqtt`; a v5 session with expiry 0 ends with its connection.
//! The failed write uses a bare TCP listener that answers CONNECT and then never reads.

use std::time::Duration;

use sendrook_model::{MessageFormat, MqttPublish, MqttSubscription, OutgoingMessage, SessionEvent};
use sendrook_test_support::mqtt::{MqttOptions, MqttRecord};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::mqtt_connect::{broker, connects, err_of, eventually, lab, sensors, sensors_311, spec};

fn subscribes(fx: &sendrook_test_support::mqtt::MqttFixture) -> Vec<MqttRecord> {
    (fx.packets().into_iter())
        .filter(|p| p.packet == "SUBSCRIBE")
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_filter_that_is_not_a_filter_fails_the_open_before_the_network() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).subscriptions = vec![MqttSubscription {
        filter: "sens+ors".into(),
        qos: 1,
    }];
    let lab = lab(vec![r], None).await;
    let (opened, _rx, _cancel) = lab.try_open("t", 0).await;
    let e = err_of(opened);
    assert_eq!(e.code(), "mqtt.filter_invalid");
    assert_eq!(e.args()["filter"], "sens+ors");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.packets().is_empty(), "{:?}", fx.packets());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_session_expiry_goes_in_the_v5_connect_and_the_broker_honours_it() {
    // No clean start and no expiry: the session never expires.
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).clean_start = Some(false);
    let kept = lab(vec![r], None).await;
    let mut live = kept.open("t", 0).await;
    live.opened().await;
    assert_eq!(connects(&fx)[0].session_expiry, Some(u32::MAX));

    // Expiry 0: the broker drops the session with the connection, so the reconnect
    // finds none and subscribes again.
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).clean_start = Some(false);
    spec(&mut r).session_expiry_s = Some(0);
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert_eq!(connects(&fx)[0].session_expiry, Some(0));
    eventually("SUBSCRIBE", || subscribes(&fx).len() == 1).await;
    fx.kill();
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    fx.restart();
    live.opened().await;
    eventually("second SUBSCRIBE", || subscribes(&fx).len() == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broker_closing_the_websocket_is_a_lost_connection_that_reconnects() {
    let fx = broker(MqttOptions {
        ws: true,
        ..MqttOptions::default()
    });
    // 3.1.1 has no DISCONNECT from the broker: the fixture closes the WebSocket.
    let lab = lab(vec![sensors_311(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    fx.server_disconnect();
    let e = live
        .until(|e| {
            matches!(
                e,
                SessionEvent::Reconnecting { .. } | SessionEvent::Closed { .. }
            )
        })
        .await;
    assert!(
        matches!(e, SessionEvent::Reconnecting { attempt: 1, .. }),
        "{e:?}"
    );
    live.opened().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_publish_whose_write_fails_returns_an_error() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("mqtt://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut io, _) = listener.accept().await.unwrap();
        let mut buf = [0; 1024];
        let _ = io.read(&mut buf).await.unwrap();
        // v5 CONNACK, success; then nothing is read again.
        io.write_all(&[0x20, 0x03, 0x00, 0x00, 0x00]).await.unwrap();
        io
    });
    let mut r = sensors(&url);
    spec(&mut r).subscriptions.clear();
    spec(&mut r).keep_alive_s = Some(0);
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let io = server.await.unwrap();

    // More than the socket buffers hold: the write blocks until the broker resets.
    let big = MqttPublish {
        topic: "sensors/big".into(),
        payload: OutgoingMessage {
            format: MessageFormat::Text,
            text: "x".repeat(15 * 1024 * 1024),
        },
        qos: 0,
        retain: false,
    };
    let reset = async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        // Closing with unread bytes resets the connection.
        drop(io);
    };
    let (published, ()) = tokio::join!(live.handle.publish(big.clone()), reset);
    #[cfg(not(windows))]
    let e = published.expect_err("a publish that was never written reported Ok");
    // Windows takes a send of any size into its own buffers at once, so the publish
    // racing the reset is written; one after the reset is the write that fails.
    #[cfg(windows)]
    let e = match published {
        Err(e) => e,
        Ok(()) => {
            let mut tries = 0;
            loop {
                match live.handle.publish(big.clone()).await {
                    Err(e) => break e,
                    Ok(()) => {
                        tries += 1;
                        assert!(tries < 10, "publishes after the reset keep reporting Ok");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        }
    };
    assert_eq!(e.code(), "session.not_open");
}
