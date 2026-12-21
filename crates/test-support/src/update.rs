//! Updater fixtures: a one-shot minisign key, `latest.json` in the format the Tauri
//! updater reads, and a local release server that records every request.
//!
//! The key is generated per test and lives only in memory; nothing it signs is a release.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use minisign::{KeyAlgorithm, KeyPair};
use serde_json::{Map, Value, json};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

/// A minisign Ed25519 key pair generated for one test.
pub struct UpdateKey {
    pair: KeyPair,
}

impl UpdateKey {
    pub fn generate() -> UpdateKey {
        UpdateKey {
            pair: KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)
                .expect("minisign key"),
        }
    }

    /// The `.key.pub` text, base64-encoded: the updater's `pubkey` setting.
    pub fn pubkey(&self) -> String {
        let text = self
            .pair
            .pk
            .to_box()
            .expect("minisign pubkey")
            .into_string();
        STANDARD.encode(text)
    }

    /// The `.sig` text of `bytes`, base64-encoded: a `latest.json` `signature`.
    pub fn sign(&self, bytes: &[u8]) -> String {
        let sig = minisign::sign(Some(&self.pair.pk), &self.pair.sk, bytes, None, None)
            .expect("minisign sign");
        STANDARD.encode(sig.into_string())
    }
}

/// The `platforms` key the updater looks up for this machine: `{os}-{arch}`.
pub fn platform_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86" => "i686",
        "arm" => "armv7",
        other => other,
    };
    format!("{os}-{arch}")
}

/// A static update manifest announcing `version` for [`platform_key`].
pub fn latest_json(version: &str, notes: Option<&str>, url: &str, signature: &str) -> Value {
    let mut platforms = Map::new();
    platforms.insert(
        platform_key(),
        json!({ "signature": signature, "url": url }),
    );
    let mut latest = json!({
        "version": version,
        "pub_date": "2026-01-01T00:00:00Z",
        "platforms": platforms,
    });
    if let Some(notes) = notes {
        latest["notes"] = Value::String(notes.to_owned());
    }
    latest
}

/// One request the [`UpdateServer`] received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    /// Header names lower-case, in arrival order.
    pub headers: Vec<(String, String)>,
    pub body_len: usize,
}

type Routes = Arc<Mutex<HashMap<String, (u16, Bytes)>>>;

/// HTTP/1.1 on `127.0.0.1` on its own thread and runtime, answering each path with
/// what [`UpdateServer::set`] gave it (404 otherwise). Dropping it stops it.
pub struct UpdateServer {
    addr: SocketAddr,
    routes: Routes,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl UpdateServer {
    pub async fn start() -> UpdateServer {
        let routes: Routes = Arc::default();
        let requests: Arc<Mutex<Vec<RecordedRequest>>> = Arc::default();
        let (addr_tx, addr_rx) = oneshot::channel();
        let (stop, stopped) = oneshot::channel::<()>();
        let state = (Arc::clone(&routes), Arc::clone(&requests));
        let thread = std::thread::Builder::new()
            .name("update-server".to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("fixture runtime");
                runtime.block_on(async move {
                    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
                        .await
                        .expect("fixture bind");
                    addr_tx
                        .send(listener.local_addr().expect("fixture addr"))
                        .unwrap();
                    tokio::spawn(accept(listener, state.0, state.1));
                    let _ = stopped.await;
                });
            })
            .expect("fixture thread");
        UpdateServer {
            addr: addr_rx.await.expect("fixture listening"),
            routes,
            requests,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    /// Answers `path` (leading `/` optional) with `status` and `body`.
    pub fn set(&self, path: &str, status: u16, body: Vec<u8>) {
        self.routes
            .lock()
            .unwrap()
            .insert(normalize(path), (status, Bytes::from(body)));
    }

    /// `http://127.0.0.1:<port>/<path>`.
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.addr.port(), normalize(path))
    }

    /// Requests received so far, oldest first.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for UpdateServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn normalize(path: &str) -> String {
    format!("/{}", path.trim_start_matches('/'))
}

async fn accept(listener: TcpListener, routes: Routes, requests: Arc<Mutex<Vec<RecordedRequest>>>) {
    loop {
        let Ok((tcp, _)) = listener.accept().await else {
            continue;
        };
        let routes = Arc::clone(&routes);
        let requests = Arc::clone(&requests);
        tokio::spawn(async move {
            let service = service_fn(move |req| {
                let routes = Arc::clone(&routes);
                let requests = Arc::clone(&requests);
                async move { Ok::<_, Infallible>(serve(req, &routes, &requests).await) }
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(tcp), service)
                .await;
        });
    }
}

async fn serve(
    req: Request<Incoming>,
    routes: &Routes,
    requests: &Mutex<Vec<RecordedRequest>>,
) -> Response<Full<Bytes>> {
    let (parts, body) = req.into_parts();
    let body_len = body
        .collect()
        .await
        .map(|b| b.to_bytes().len())
        .unwrap_or(0);
    let path = parts.uri.path().to_owned();
    requests.lock().unwrap().push(RecordedRequest {
        method: parts.method.to_string(),
        path: path.clone(),
        query: parts.uri.query().map(str::to_owned),
        headers: parts
            .headers
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_ascii_lowercase(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect(),
        body_len,
    });
    let route = routes.lock().unwrap().get(&path).cloned();
    let (status, body) = route.unwrap_or((404, Bytes::new()));
    let mut resp = Response::new(Full::new(body));
    *resp.status_mut() = StatusCode::from_u16(status).expect("status code");
    resp
}

#[cfg(test)]
mod tests;
