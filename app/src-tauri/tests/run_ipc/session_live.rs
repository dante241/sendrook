//! `graphql_schema` against a local GraphQL server and live sessions (`session_*`,
//! `session://<tab_id>`) against a local echoing WebSocket server, with workspace
//! `shop-api` open in `main`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::{Listener, Manager};
use tokio_tungstenite::tungstenite;

use crate::support::*;

// ---------------------------------------------------------------- live fixtures

/// Introspection result of the local GraphQL server: three types.
const SCHEMA: &str = r#"{"data":{"__schema":{"queryType":{"name":"Query"},"mutationType":null,"subscriptionType":null,"types":[{"kind":"OBJECT","name":"Query","fields":[{"name":"hello","args":[],"type":{"kind":"SCALAR","name":"String","ofType":null},"isDeprecated":false,"deprecationReason":null}],"inputFields":null,"interfaces":[],"enumValues":null,"possibleTypes":null},{"kind":"SCALAR","name":"String","fields":null,"inputFields":null,"interfaces":null,"enumValues":null,"possibleTypes":null},{"kind":"SCALAR","name":"Boolean","fields":null,"inputFields":null,"interfaces":null,"enumValues":null,"possibleTypes":null}],"directives":[]}}}"#;

/// A local HTTP server answering `POST /graphql` with [`SCHEMA`] and any other path
/// with 500; `hits` lists `<path> <body>` of every request.
struct Gql {
    base: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Gql {
    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

fn gql_server() -> Gql {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let gql = Gql {
        base: format!("http://{}", listener.local_addr().unwrap()),
        hits: Arc::default(),
    };
    let hits = gql.hits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let hits = hits.clone();
            thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let end = loop {
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                };
                let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                let length: usize = (head.lines())
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .map_or(0, |v| v.trim().parse().unwrap());
                while buf.len() < end + length {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                let body = String::from_utf8_lossy(&buf[end..]).into_owned();
                hits.lock().unwrap().push(format!("{path} {body}"));
                let (status, reply) = match path.as_str() {
                    "/graphql" => (200, SCHEMA),
                    _ => (500, r#"{"errors":[{"message":"boom"}]}"#),
                };
                let out = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = stream.write_all(out.as_bytes());
            });
        }
    });
    gql
}

/// A local WebSocket server echoing every text message; `log` lists `open`,
/// `text <t>` and `closed` of each connection, in order.
struct Echo {
    host: String,
    log: Arc<Mutex<Vec<String>>>,
}

impl Echo {
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    /// Waits until the server saw `n` connections end.
    fn wait_closed(&self, n: usize) {
        wait_until(|| self.log().iter().filter(|l| *l == "closed").count() >= n);
    }
}

fn echo_server() -> Echo {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let echo = Echo {
        host: listener.local_addr().unwrap().to_string(),
        log: Arc::default(),
    };
    let log = echo.log.clone();
    thread::spawn(move || {
        for tcp in listener.incoming() {
            let Ok(tcp) = tcp else { return };
            let log = log.clone();
            thread::spawn(move || {
                let Ok(mut ws) = tungstenite::accept(tcp) else {
                    return;
                };
                log.lock().unwrap().push("open".into());
                loop {
                    match ws.read() {
                        Ok(tungstenite::Message::Text(t)) => {
                            log.lock().unwrap().push(format!("text {}", t.as_str()));
                            let _ = ws.send(tungstenite::Message::Text(t));
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                log.lock().unwrap().push("closed".into());
            });
        }
    });
    echo
}

/// `shop-api` open in `main` with three more requests in `Shop`: `Countries`
/// (`kind: graphql`, `POST <gql>/graphql`), `Broken schema` (`kind: graphql`,
/// `POST <gql>/graphql-500`), `Chat stream` (`kind: websocket`,
/// `ws://<echo>/ws/chat`), `Stuck` (a WebSocket whose server never answers the
/// handshake; `stuck_hits` counts its connections) and `Quiet` (a WebSocket whose
/// server never answers a close).
struct Live {
    h: Harness,
    ws: Shop,
    gql: Gql,
    echo: Echo,
    countries: Id,
    broken: Id,
    chat: Id,
    stuck: Id,
    stuck_hits: Arc<AtomicUsize>,
    quiet: Id,
}

/// A local server that keeps every connection it accepts: with `upgrade` it answers the
/// WebSocket handshake and then never reads (no reply to a close), otherwise it never
/// answers at all. Its host and the number of connections it accepted.
fn hold_server(upgrade: bool) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let accepted = Arc::new(AtomicUsize::new(0));
    let count = accepted.clone();
    thread::spawn(move || {
        let (mut raw, mut upgraded) = (Vec::new(), Vec::new());
        for tcp in listener.incoming() {
            let Ok(tcp) = tcp else { return };
            if upgrade {
                let Ok(ws) = tungstenite::accept(tcp) else {
                    continue;
                };
                upgraded.push(ws);
            } else {
                raw.push(tcp);
            }
            count.fetch_add(1, Ordering::SeqCst);
        }
    });
    (host, accepted)
}

fn add_request(ws: &Shop, file: &str, name: &str, rest: &str) -> Id {
    let id = Id::new();
    let path = ws.root().join(format!("collections/shop/{file}.req.yaml"));
    std::fs::write(path, format!("id: {id}\nname: {name}\n{rest}")).unwrap();
    id
}

fn live() -> Live {
    let (gql, echo) = (gql_server(), echo_server());
    let h = harness();
    let ws = shop(&server());
    let body = "body:\n  type: graphql\n  query: '{ hello }'\n";
    let graphql = |path: &str| {
        format!(
            "kind: graphql\nmethod: POST\nurl: '{}{path}'\n{body}",
            gql.base
        )
    };
    let countries = add_request(&ws, "countries", "Countries", &graphql("/graphql"));
    let broken = add_request(&ws, "broken", "Broken schema", &graphql("/graphql-500"));
    let chat_url = format!(
        "kind: websocket\nmethod: GET\nurl: 'ws://{}/ws/chat'\n",
        echo.host
    );
    let chat = add_request(&ws, "chat", "Chat stream", &chat_url);
    let ((stuck_host, stuck_hits), (quiet_host, _)) = (hold_server(false), hold_server(true));
    let websocket = |host: &str| format!("kind: websocket\nmethod: GET\nurl: 'ws://{host}/ws'\n");
    let stuck = add_request(&ws, "stuck", "Stuck", &websocket(&stuck_host));
    let quiet = add_request(&ws, "quiet", "Quiet", &websocket(&quiet_host));
    let path = ws.root().to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    Live {
        h,
        ws,
        gql,
        echo,
        countries,
        broken,
        chat,
        stuck,
        stuck_hits,
        quiet,
    }
}

fn open_args(tab: &str, id: &Id) -> Value {
    json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false })
}

/// Opens `Stuck` in `tab` of `main` on another thread and waits until its server
/// accepted the connection; receives what `session_open` answered.
fn open_stuck(fx: &Live, tab: &str) -> mpsc::Receiver<Result<Value, Value>> {
    let (tx, rx) = mpsc::channel();
    let (main, args) = (fx.h.main.clone(), open_args(tab, &fx.stuck));
    thread::spawn(move || tx.send(invoke(&main, "session_open", args)));
    wait_until(|| fx.stuck_hits.load(Ordering::SeqCst) >= 1);
    rx
}

/// Sends "hi" in `tab` of `main`, waits for the echo, closes the session and waits for
/// its `closed` event; the `seq` of the sent message.
fn chat_then_close(fx: &Live, tab: &str) -> Value {
    let events = open_chat(fx, tab);
    say(&fx.h.main, tab, "hi");
    wait_until(|| texts(&events).len() >= 2);
    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    closed_by(&events);
    texts(&events)[0]["seq"].clone()
}

/// Starts listening on `session://<tab>` of `main`, then opens `Chat stream` in `tab`
/// and waits for its `open` event; the recorded events.
fn open_chat(fx: &Live, tab: &str) -> Arc<Mutex<Vec<Value>>> {
    let events = record(&fx.h.main, &format!("session://{tab}"));
    let args = json!({ "tabId": tab, "id": fx.chat, "promptAnswers": {}, "remember": false });
    assert_eq!(ok(&fx.h.main, "session_open", args), Value::Null);
    wait_until(|| !of_type(&events, "open").is_empty());
    events
}

fn of_type(events: &Arc<Mutex<Vec<Value>>>, ty: &str) -> Vec<Value> {
    let all = events.lock().unwrap();
    all.iter().filter(|e| e["type"] == ty).cloned().collect()
}

/// `message` events of kind `text`.
fn texts(events: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
    let all = of_type(events, "message");
    all.into_iter().filter(|e| e["kind"] == "text").collect()
}

fn say(w: &Window, tab: &str, text: &str) {
    let message = json!({ "format": "text", "text": text });
    ok(
        w,
        "session_send",
        json!({ "tabId": tab, "message": message }),
    );
}

/// Waits for the `closed` event and returns its `by`.
fn closed_by(events: &Arc<Mutex<Vec<Value>>>) -> Value {
    wait_until(|| !of_type(events, "closed").is_empty());
    of_type(events, "closed")[0]["by"].clone()
}

/// Payloads of `event` emitted to any target, captured by an app-level listener that
/// outlives every window.
fn capture_any(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let events = sink.clone();
    w.app_handle().listen_any(event.to_string(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap();
        events.lock().unwrap().push(v);
    });
    sink
}

/// A second main window of `main`'s engine, opened on `Chat stream`.
fn second_window(fx: &Live) -> Window {
    let target = json!({ "type": "request", "request_id": fx.chat });
    let receipt = ok(&fx.h.main, "window_open", json!({ "target": target }));
    let label = receipt["label"].as_str().unwrap();
    fx.h.main.app_handle().get_webview_window(label).unwrap()
}

fn tab_state(tab: &str, request: &Id) -> Value {
    json!({
        "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
        "active_tab": tab,
        "secondary_tab": null,
        "focused_pane": "primary"
    })
}

// ---------------------------------------------------------------- graphql_schema

#[test]
fn ac06_h_graphql_schema_over_ipc_returns_the_schema_info_and_reuses_it() {
    let fx = live();
    let args = json!({ "id": fx.countries, "refresh": false });
    let info = ok(&fx.h.main, "graphql_schema", args.clone());
    assert_eq!(info["type_count"], 3, "{info}");
    assert!(
        info["fetched_unix_ms"].as_u64().is_some_and(|t| t > 0),
        "{info}"
    );
    let schema: Value = serde_json::from_str(info["schema_json"].as_str().unwrap()).unwrap();
    assert!(schema.get("queryType").is_some(), "{schema}");
    let hits = fx.gql.hits();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].starts_with("/graphql ") && hits[0].contains("__schema"));

    assert_eq!(ok(&fx.h.main, "graphql_schema", args), info);
    assert_eq!(fx.gql.hits().len(), 1, "second call hit the server");
    ok(
        &fx.h.main,
        "graphql_schema",
        json!({ "id": fx.countries, "refresh": true }),
    );
    assert_eq!(fx.gql.hits().len(), 2, "refresh did not refetch");
}

#[test]
fn ac06_h_failed_introspection_is_an_error_info_with_detail_status() {
    let fx = live();
    let e = err(
        &fx.h.main,
        "graphql_schema",
        json!({ "id": fx.broken, "refresh": false }),
    );
    assert_eq!(e["code"], "graphql.introspection_failed", "{e}");
    let status = &e["detail"]["status"];
    assert!(*status == json!("500") || *status == json!(500), "{e}");
}

// ---------------------------------------------------------------- sessions

#[test]
fn ac18_a_session_open_is_ok_and_the_open_event_reaches_the_calling_window() {
    let fx = live();
    let tab = run_id();
    let events = open_chat(&fx, &tab);
    assert_eq!(events.lock().unwrap()[0]["type"], "open");
    assert_eq!(fx.echo.log(), ["open"]);
}

#[test]
fn ac18_b_send_logs_sent_then_received_and_session_message_returns_the_body() {
    let fx = live();
    let tab = run_id();
    let events = open_chat(&fx, &tab);
    say(&fx.h.main, &tab, "hi");
    wait_until(|| texts(&events).len() >= 2);
    let rows = texts(&events);
    let dirs: Vec<&Value> = rows.iter().map(|m| &m["dir"]).collect();
    assert_eq!(dirs, [&json!("sent"), &json!("received")], "{rows:?}");
    assert!(rows.iter().all(|m| m["preview"] == "hi"), "{rows:?}");
    assert!(fx.echo.log().contains(&"text hi".to_string()));
    let body = ok(
        &fx.h.main,
        "session_message",
        json!({ "tabId": tab, "seq": rows[1]["seq"] }),
    );
    assert_eq!(
        body,
        json!({ "format": "text", "data": "hi", "size": 2, "truncated": false })
    );
}

#[test]
fn ac18_c_second_open_is_busy_and_send_without_a_session_is_not_open() {
    let fx = live();
    let tab = run_id();
    open_chat(&fx, &tab);
    let again = json!({ "tabId": tab, "id": fx.chat, "promptAnswers": {}, "remember": false });
    assert_eq!(
        err(&fx.h.main, "session_open", again)["code"],
        "session.busy"
    );
    let message = json!({ "format": "text", "text": "hi" });
    let idle = json!({ "tabId": run_id(), "message": message });
    assert_eq!(
        err(&fx.h.main, "session_send", idle)["code"],
        "session.not_open"
    );
}

#[test]
fn ac18_d_a_tab_with_a_live_session_cannot_be_detached_until_closed() {
    let fx = live();
    let tab = run_id();
    let state = tab_state(&tab, &fx.chat);
    ok(&fx.h.main, "workspace_local_set", json!({ "state": state }));
    let other = second_window(&fx);
    let elsewhere = record(&other, &format!("session://{tab}"));
    let events = open_chat(&fx, &tab);
    let app = fx.h.main.app_handle();
    let windows = app.webview_windows().len();
    let e = err(&fx.h.main, "window_detach", json!({ "tabId": tab }));
    assert_eq!(e["code"], "window.transfer_failed", "{e}");
    assert_eq!(app.webview_windows().len(), windows, "a window was created");

    // `main` still owns the tab: the other window is refused, `main` is not.
    let cancel = json!({ "tabId": tab });
    let refused = err(&other, "request_cancel", cancel.clone());
    assert_eq!(refused["code"], "window.tab_not_owned", "{refused}");
    ok(&fx.h.main, "request_cancel", cancel);

    say(&fx.h.main, &tab, "still here");
    wait_until(|| texts(&events).iter().any(|m| m["dir"] == "received"));
    let stray = elsewhere.lock().unwrap().clone();
    assert!(
        stray.is_empty(),
        "events reached the other window: {stray:?}"
    );

    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    closed_by(&events);
    let receipt = ok(&fx.h.main, "window_detach", json!({ "tabId": tab }));
    assert!(receipt["label"].is_string(), "{receipt}");
}

#[test]
fn ac18_e_closing_the_tab_cancels_the_session_and_forgets_its_log() {
    let fx = live();
    let tab = run_id();
    let events = open_chat(&fx, &tab);
    say(&fx.h.main, &tab, "hi");
    wait_until(|| texts(&events).len() >= 2);
    let seq = texts(&events)[0]["seq"].clone();
    ok(&fx.h.main, "response_close", json!({ "tabId": tab }));
    assert_eq!(closed_by(&events), json!({ "kind": "cancelled" }));
    fx.echo.wait_closed(1);
    let e = err(
        &fx.h.main,
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(e["code"], "session.not_open", "{e}");
}

#[test]
fn ac18_e_switching_the_workspace_of_the_window_cancels_the_session() {
    let fx = live();
    let tab = run_id();
    let events = open_chat(&fx, &tab);
    say(&fx.h.main, &tab, "hi");
    wait_until(|| texts(&events).len() >= 2);
    let seq = texts(&events)[0]["seq"].clone();
    let other = shop(&server());
    let path = other.root().to_string_lossy().into_owned();
    ok(&fx.h.main, "workspace_open", json!({ "path": path }));
    assert_eq!(closed_by(&events), json!({ "kind": "cancelled" }));
    fx.echo.wait_closed(1);
    let e = err(
        &fx.h.main,
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(e["code"], "session.not_open", "{e}");
}

#[test]
fn ac18_e_closing_the_window_closes_its_sessions() {
    let fx = live();
    let other = second_window(&fx);
    let tab = run_id();
    let any = capture_any(&fx.h.main, &format!("session://{tab}"));
    let events = open_chat(&fx, &tab);
    say(&fx.h.main, &tab, "hi");
    wait_until(|| texts(&events).len() >= 2);
    let seq = texts(&events)[0]["seq"].clone();

    ok(&fx.h.main, "window_close", json!({}));
    assert_eq!(closed_by(&any), json!({ "kind": "cancelled" }));
    fx.echo.wait_closed(1);
    let e = err(
        &other,
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(e["code"], "session.not_open", "{e}");
    // No session is left for the tab: opening it again is not `session.busy`.
    let again = json!({ "tabId": tab, "id": fx.chat, "promptAnswers": {}, "remember": false });
    assert_eq!(ok(&other, "session_open", again), Value::Null);
}

#[test]
fn ac18_f_session_close_is_by_client_and_request_cancel_leaves_the_session_open() {
    let fx = live();
    let tab = run_id();
    let events = open_chat(&fx, &tab);
    ok(&fx.h.main, "request_cancel", json!({ "tabId": tab }));
    say(&fx.h.main, &tab, "after cancel");
    wait_until(|| texts(&events).iter().any(|m| m["dir"] == "received"));
    assert!(
        of_type(&events, "closed").is_empty(),
        "request_cancel closed the session"
    );

    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    assert_eq!(closed_by(&events), json!({ "kind": "client" }));
    fx.echo.wait_closed(1);
}

#[test]
fn ac18_f_disconnect_during_the_handshake_cancels_it() {
    let fx = live();
    let tab = run_id();
    let opening = open_stuck(&fx, &tab);
    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    let opened = opening.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(opened.is_err(), "{opened:?}");
    // The tab is free again.
    open_chat(&fx, &tab);
}

#[test]
fn ac18_f_connect_right_after_disconnect_is_not_busy() {
    let fx = live();
    let tab = run_id();
    let events = record(&fx.h.main, &format!("session://{tab}"));
    ok(&fx.h.main, "session_open", open_args(&tab, &fx.quiet));
    wait_until(|| !of_type(&events, "open").is_empty());
    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    assert_eq!(
        ok(&fx.h.main, "session_open", open_args(&tab, &fx.quiet)),
        Value::Null
    );
}

#[test]
fn ac18_d_a_session_opened_while_a_detach_is_pending_fails_the_transfer() {
    let fx = live();
    let tab = run_id();
    let state = tab_state(&tab, &fx.chat);
    ok(&fx.h.main, "workspace_local_set", json!({ "state": state }));
    let receipt = ok(&fx.h.main, "window_detach", json!({ "tabId": tab }));
    let app = fx.h.main.app_handle();
    let label = receipt["label"].as_str().unwrap();
    wait_until(|| app.get_webview_window(label).is_some());
    let target = app.get_webview_window(label).unwrap();
    let events = open_chat(&fx, &tab);

    let ready = json!({ "transferId": receipt["transfer_id"] });
    let e = err(&target, "window_ready", ready);
    assert_eq!(e["code"], "window.transfer_failed", "{e}");
    say(&fx.h.main, &tab, "still mine");
    wait_until(|| texts(&events).iter().any(|m| m["dir"] == "received"));
}

#[test]
fn ac18_e_switching_the_workspace_during_the_handshake_cancels_it() {
    let fx = live();
    let tab = run_id();
    let opening = open_stuck(&fx, &tab);
    let other = shop(&server());
    let path = other.root().to_string_lossy().into_owned();
    ok(&fx.h.main, "workspace_open", json!({ "path": path }));
    let opened = opening.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(opened.is_err(), "{opened:?}");
}

#[test]
fn ac18_e_closing_the_window_forgets_the_logs_of_its_ended_sessions() {
    let fx = live();
    let other = second_window(&fx);
    let tab = run_id();
    let seq = chat_then_close(&fx, &tab);
    ok(&fx.h.main, "window_close", json!({}));
    let e = err(
        &other,
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(e["code"], "session.not_open", "{e}");
}

#[test]
fn ac18_e_switching_the_workspace_forgets_the_logs_of_ended_sessions() {
    let fx = live();
    // Keeps the workspace's engine while `main` shows another one.
    let _other = second_window(&fx);
    let tab = run_id();
    let seq = chat_then_close(&fx, &tab);
    let elsewhere = shop(&server());
    let away = elsewhere.root().to_string_lossy().into_owned();
    ok(&fx.h.main, "workspace_open", json!({ "path": away }));
    let back = fx.ws.root().to_string_lossy().into_owned();
    ok(&fx.h.main, "workspace_open", json!({ "path": back }));
    let e = err(
        &fx.h.main,
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(e["code"], "session.not_open", "{e}");
}
