//! The HTTP/1.1 server loop of a running mock.

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_MAX_AGE, ACCESS_CONTROL_REQUEST_HEADERS,
    ACCESS_CONTROL_REQUEST_METHOD, HeaderName, HeaderValue,
};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sendrook_model::{MockEvent, MockHit, MockHitSource};
use sendrook_spec::mock::{MockReply, MockRequest};
use tokio::net::TcpListener;
use tokio::sync::broadcast;

use sendrook_engine::EngineError;

use super::Running;

const ALLOW_METHODS: &str = "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS";
/// A connection that sends no full request head within this time is closed.
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Listens on `127.0.0.1:<port>` (`0` = any free port).
pub(crate) fn bind(port: u16) -> Result<std::net::TcpListener, EngineError> {
    let failed = |e: io::Error| match e.kind() {
        io::ErrorKind::AddrInUse => EngineError::MockPortInUse { port },
        _ => EngineError::MockBindFailed {
            port,
            message: e.to_string(),
        },
    };
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    Ok(listener)
}

/// Serves `running` on `listener` until its stop token is cancelled; open connections
/// are dropped then.
pub(crate) async fn run(
    listener: TcpListener,
    running: Arc<Running>,
    events: broadcast::Sender<MockEvent>,
) {
    let stop = running.stop.clone();
    let mut http = hyper::server::conn::http1::Builder::new();
    // Without a timer hyper keeps no header-read timeout.
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT);
    loop {
        let stream = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => continue,
            },
        };
        let running = Arc::clone(&running);
        let events = events.clone();
        let stop = stop.clone();
        let http = http.clone();
        tokio::spawn(async move {
            let service = service_fn(|req| {
                let running = Arc::clone(&running);
                let events = events.clone();
                async move { Ok::<_, Infallible>(answer(&running, &events, req).await) }
            });
            let conn = http.serve_connection(TokioIo::new(stream), service);
            tokio::select! {
                _ = conn => {}
                () = stop.cancelled() => {}
            }
        });
    }
}

/// Answers one request and records its hit.
async fn answer(
    running: &Running,
    events: &broadcast::Sender<MockEvent>,
    req: Request<Incoming>,
) -> Response<Full<Bytes>> {
    let started = Instant::now();
    let (parts, mut body) = req.into_parts();
    while let Some(frame) = body.frame().await {
        if frame.is_err() {
            break;
        }
    }
    let method = parts.method.as_str().to_owned();
    let target = parts
        .uri
        .path_and_query()
        .map_or("/", |p| p.as_str())
        .to_owned();
    let reply = if parts.method == Method::OPTIONS
        && parts.headers.contains_key(ACCESS_CONTROL_REQUEST_METHOD)
    {
        let allow = parts
            .headers
            .get(ACCESS_CONTROL_REQUEST_HEADERS)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("*");
        MockReply {
            status: 204,
            headers: vec![
                (
                    ACCESS_CONTROL_ALLOW_METHODS.to_string(),
                    ALLOW_METHODS.into(),
                ),
                (ACCESS_CONTROL_ALLOW_HEADERS.to_string(), allow.into()),
                (ACCESS_CONTROL_MAX_AGE.to_string(), "600".into()),
            ],
            body: Vec::new(),
            source: MockHitSource::Preflight,
            operation: None,
            delay_ms: 0,
        }
    } else {
        let draw = running.live.draw();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let request = MockRequest {
            method: method.clone(),
            path: path.to_owned(),
            query: query
                .split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    (k.to_owned(), v.to_owned())
                })
                .collect(),
            headers: parts
                .headers
                .iter()
                .map(|(k, v)| {
                    let v = String::from_utf8_lossy(v.as_bytes()).into_owned();
                    (k.as_str().to_owned(), v)
                })
                .collect(),
        };
        let table = Arc::clone(&running.table.read().unwrap_or_else(PoisonError::into_inner));
        let reply = table.respond(&request, &running.live.knobs(), draw);
        tokio::time::sleep(Duration::from_millis(reply.delay_ms.into())).await;
        reply
    };
    let mut response = Response::new(Full::new(Bytes::from(reply.body)));
    *response.status_mut() =
        StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    for (k, v) in &reply.headers {
        if let (Ok(k), Ok(v)) = (HeaderName::try_from(k.as_str()), HeaderValue::try_from(v)) {
            headers.append(k, v);
        }
    }
    // `insert` drops every value of the same name the reply carried.
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("*"));
    let hit = MockHit {
        mock: running.def.id,
        seq: 0,
        at_ms: 0,
        method,
        path: target,
        status: response.status().as_u16(),
        ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        source: reply.source,
        operation: reply.operation,
    };
    if !running.live.record(running.def.id, events, hit) {
        // Stopped, so the stop's cancel already ended this connection: the answer, whose
        // hit can no longer be sent, never leaves.
        std::future::pending::<()>().await;
    }
    response
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, RwLock};
    use std::time::Duration;

    use sendrook_model::{Id, MockDef, MockKnobs, MockSource};
    use sendrook_spec::mock::MockTable;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::broadcast;
    use tokio::time::{Instant, timeout};

    use super::super::{Running, live::Live};
    use sendrook_engine::CancellationToken;

    use super::{HEADER_READ_TIMEOUT, run};

    // A client that never ends its request head does not hold the connection.
    // Paused time: the clock jumps to each timer once the runtime idles.
    #[tokio::test(start_paused = true)]
    async fn a_connection_without_a_full_head_closes_after_the_header_read_timeout() {
        let def = MockDef {
            id: Id::new(),
            name: "m".into(),
            source: MockSource::Spec {
                path: "api.yaml".into(),
            },
            port: 0,
            knobs: MockKnobs::default(),
            seed: None,
            collection: None,
        };
        let running = Arc::new(Running {
            live: Arc::new(Live::new(&def)),
            def,
            port: 0,
            table: RwLock::new(Arc::new(MockTable::build(None, Vec::new()))),
            error: Mutex::default(),
            warnings: Mutex::default(),
            stop: CancellationToken::new(),
            task: Mutex::default(),
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(run(listener, Arc::clone(&running), broadcast::channel(8).0));
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
        let started = Instant::now();
        let mut rest = Vec::new();
        timeout(HEADER_READ_TIMEOUT * 2, stream.read_to_end(&mut rest))
            .await
            .expect("closed by the header-read timeout")
            .unwrap();
        assert!(
            started.elapsed() >= HEADER_READ_TIMEOUT,
            "{:?}",
            started.elapsed()
        );
        assert_eq!(HEADER_READ_TIMEOUT, Duration::from_secs(30));
        running.stop.cancel();
    }
}
