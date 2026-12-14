//! SOAP server for tests: serves the currency WSDL and answers `POST /currency.asmx`.
//!
//! A minimal HTTP/1.1 server on its own thread: one request per connection
//! (`Connection: close`), optional TLS for `localhost`, every request recorded.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, mpsc};

use base64::Engine as _;
use sendrook_soap::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD, WSDL2_SAMPLE};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_rustls::TlsAcceptor;

use super::Io;

#[cfg(test)]
mod tests;

const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";
const RESULT: &str = r#"<ConvertCurrencyResponse xmlns="http://example.test/currency"><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse>"#;
const FAULT_11: &str = "<soap:Fault><faultcode>soap:Client</faultcode><faultstring>Unknown currency XXX</faultstring><detail><code>E42</code></detail></soap:Fault>";
const FAULT_12: &str = r#"<soap:Fault><soap:Code><soap:Value>soap:Sender</soap:Value><soap:Subcode><soap:Value>m:UnknownCurrency</soap:Value></soap:Subcode></soap:Code><soap:Reason><soap:Text xml:lang="en">Unknown currency XXX</soap:Text></soap:Reason><soap:Detail><code>E42</code></soap:Detail></soap:Fault>"#;

#[derive(Debug, Clone, Copy, Default)]
pub struct SoapOptions {
    /// Serve HTTPS for `localhost` with a fresh CA ([`SoapFixture::ca_pem`]).
    pub tls: bool,
    /// Require these Basic credentials on every GET (401 otherwise).
    pub basic: Option<(&'static str, &'static str)>,
}

/// One request a client sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    /// Header names in lowercase, in request order.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// A running SOAP server. Dropping it stops the server.
pub struct SoapFixture {
    pub addr: SocketAddr,
    pub ca_pem: Option<String>,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SoapFixture {
    /// `http(s)://127.0.0.1|localhost:<port>`: TLS certificates name `localhost`.
    pub fn base(&self) -> String {
        base(self.ca_pem.is_some(), self.addr)
    }

    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for SoapFixture {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn base(tls: bool, addr: SocketAddr) -> String {
    match tls {
        true => format!("https://localhost:{}", addr.port()),
        false => format!("http://127.0.0.1:{}", addr.port()),
    }
}

struct Handler {
    acceptor: Option<TlsAcceptor>,
    /// Expected `Authorization` value of a GET.
    basic: Option<String>,
    base: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

pub fn spawn(options: SoapOptions) -> SoapFixture {
    let (ca_pem, acceptor) = match options.tls {
        true => {
            let (pem, acceptor) = super::tls_acceptor();
            (Some(pem), Some(acceptor))
        }
        false => (None, None),
    };
    let basic = options.basic.map(|(user, pass)| {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        format!("Basic {token}")
    });
    let requests = Arc::new(Mutex::default());
    let record = requests.clone();
    let tls = options.tls;
    let (addr_tx, addr_rx) = mpsc::channel();
    let (stop, stopped) = oneshot::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("soap-fixture".to_owned())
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
                let addr = listener.local_addr().expect("fixture addr");
                let handler = Arc::new(Handler {
                    acceptor,
                    basic,
                    base: base(tls, addr),
                    requests: record,
                });
                addr_tx.send(addr).unwrap();
                tokio::spawn(async move {
                    loop {
                        let Ok((tcp, _)) = listener.accept().await else {
                            continue;
                        };
                        tokio::spawn(serve(handler.clone(), tcp));
                    }
                });
                let _ = stopped.await;
            });
        })
        .expect("fixture thread");
    let addr = addr_rx.recv().expect("fixture listening");
    SoapFixture {
        addr,
        ca_pem,
        requests,
        stop: Some(stop),
        thread: Some(thread),
    }
}

async fn serve(handler: Arc<Handler>, tcp: TcpStream) {
    let io: Box<dyn Io> = match &handler.acceptor {
        Some(acceptor) => match acceptor.accept(tcp).await {
            Ok(tls) => Box::new(tls),
            Err(_) => return,
        },
        None => Box::new(tcp),
    };
    let mut io = BufReader::new(io);
    let Some(request) = read_request(&mut io).await else {
        return;
    };
    let (status, content_type, body) = respond(&handler, &request);
    handler.requests.lock().unwrap().push(request);
    let mut head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n",
        body.len()
    );
    if status.starts_with("401") {
        head.push_str("www-authenticate: Basic realm=\"fixture\"\r\n");
    }
    head.push_str("\r\n");
    let io = io.get_mut();
    let _ = io.write_all(head.as_bytes()).await;
    let _ = io.write_all(body.as_bytes()).await;
    let _ = io.shutdown().await;
}

/// Reads the request line, the headers and a `content-length` body.
async fn read_request(io: &mut BufReader<Box<dyn Io>>) -> Option<RecordedRequest> {
    let mut line = String::new();
    io.read_line(&mut line).await.ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = Vec::new();
    loop {
        line.clear();
        if io.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let header = line.trim_end_matches(['\r', '\n']);
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let length = header(&headers, "content-length").map_or(Some(0), |v| v.parse().ok())?;
    let mut body = vec![0; length];
    io.read_exact(&mut body).await.ok()?;
    Some(RecordedRequest {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// Status line, content type and body of the answer.
fn respond(handler: &Handler, request: &RecordedRequest) -> (&'static str, &'static str, String) {
    const XML: &str = "text/xml; charset=utf-8";
    const NOT_FOUND: (&str, &str, String) = ("404 Not Found", "text/plain", String::new());
    match request.method.as_str() {
        "GET" => {
            let document = match request.path.as_str() {
                "/currency.wsdl" => CURRENCY_WSDL,
                "/types.xsd" => TYPES_XSD,
                "/common.xsd" => COMMON_XSD,
                "/v2.wsdl" => WSDL2_SAMPLE,
                _ => return NOT_FOUND,
            };
            if let Some(expected) = &handler.basic
                && header(&request.headers, "authorization") != Some(expected.as_str())
            {
                return ("401 Unauthorized", "text/plain", String::new());
            }
            (
                "200 OK",
                XML,
                document.replace("{{address}}", &handler.base),
            )
        }
        "POST" if request.path == "/currency.asmx" => {
            let soap12 = header(&request.headers, "content-type")
                .is_some_and(|v| v.starts_with("application/soap+xml"));
            let fault = request.body.contains("From>XXX<");
            let (status, inner) = match fault {
                true => (
                    "500 Internal Server Error",
                    if soap12 { FAULT_12 } else { FAULT_11 },
                ),
                false => ("200 OK", RESULT),
            };
            let (content_type, ns, extra) = match soap12 {
                true => (
                    "application/soap+xml; charset=utf-8",
                    SOAP12_NS,
                    r#" xmlns:m="http://example.test/currency""#,
                ),
                false => (XML, SOAP11_NS, ""),
            };
            let body = format!(
                r#"<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="{ns}"{extra}><soap:Body>{inner}</soap:Body></soap:Envelope>"#
            );
            (status, content_type, body)
        }
        _ => NOT_FOUND,
    }
}
