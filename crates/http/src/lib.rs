//! Sendrook HTTP transport with exact wire control and timing.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod body;
mod connect;
mod cookies;
mod error;
mod h1;
mod h2;
mod proxy;
mod spill;
mod tls;

pub mod sse;
pub mod ws;

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use ring::rand::SecureRandom;
use sendrook_auth::digest::{self, Challenge, DigestCredentials};
use sendrook_auth::sigv4::{self, SigV4Input};
use sendrook_model::{
    AutoHeader, ClientCert, HeaderOrigin, HeaderOriginKind, HttpVersion, Redirect, ResolvedBody,
    ResolvedHeader, ResolvedRequest, Response, SentHeader, SentRequest, Size, Timing, WireAuth,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;
use url::{Position, Url};

pub use cookies::CookieJar;
pub use error::HttpError;
pub use proxy::{
    EnvProxyResolver, ProxyConfig, ProxyResolver, ProxyRoute, SystemProxyResolver, host_matches,
    no_proxy_matches, resolver,
};

/// Transport options that are not part of the request itself.
#[derive(Clone, Default)]
pub struct SendOptions {
    /// `None` = system resolver; `Some` = only these name servers (`Some(vec![])` = none).
    pub dns_servers: Option<Vec<SocketAddr>>,
    /// PEM bundles trusted in addition to the platform roots.
    pub extra_roots: Vec<PathBuf>,
    /// Cookie jar read and updated on every hop; `None` = no cookies.
    pub cookies: Option<Arc<CookieJar>>,
    /// Proxy routing; `None` = only the request's `settings.proxy`.
    pub proxy: Option<Arc<dyn ProxyResolver>>,
    /// Client certificates by host pattern; the request's `settings.client_cert` wins.
    pub client_certs: Vec<ResolvedClientCert>,
    /// Client certificate of hops with no `settings.client_cert` and no matching rule.
    pub default_client_cert: Option<ClientCert>,
    /// Digest cnonce source; `None` = `ring::rand::SystemRandom`.
    pub auth_cnonce: Option<HopEntropy>,
    /// Signing clock (SigV4); `None` = `SystemTime::now`.
    pub auth_clock: Option<HopClock>,
}

impl fmt::Debug for SendOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SendOptions")
            .field("dns_servers", &self.dns_servers)
            .field("extra_roots", &self.extra_roots)
            .field("cookies", &self.cookies)
            .field("proxy", &self.proxy)
            .field("client_certs", &self.client_certs)
            .field("default_client_cert", &self.default_client_cert)
            .field("auth_cnonce", &self.auth_cnonce)
            .field("auth_clock", &self.auth_clock)
            .finish()
    }
}

/// Per-hop random string source (Digest cnonce); injectable for deterministic tests.
#[derive(Clone)]
pub struct HopEntropy(pub Arc<dyn Fn() -> String + Send + Sync>);

impl fmt::Debug for HopEntropy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HopEntropy(..)")
    }
}

/// Per-hop clock (request signing); injectable for deterministic tests.
#[derive(Clone)]
pub struct HopClock(pub Arc<dyn Fn() -> SystemTime + Send + Sync>);

impl fmt::Debug for HopClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HopClock(..)")
    }
}

/// A client certificate for hosts matching `host` (see [`host_matches`]), with its
/// PKCS#12 passphrase already resolved from the secret store.
#[derive(Clone)]
pub struct ResolvedClientCert {
    /// Host pattern.
    pub host: String,
    pub cert_path: PathBuf,
    pub key_path: Option<PathBuf>,
    pub passphrase: Option<String>,
}

impl fmt::Debug for ResolvedClientCert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedClientCert")
            .field("host", &self.host)
            .field("cert_path", &self.cert_path)
            .field("key_path", &self.key_path)
            .field("passphrase", &self.passphrase.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Headers the transport adds to `req` on its own (as for HTTP/1.1), in wire order,
/// including the disabled and user-overridden ones (flagged). This is the same list `send`
/// writes; a `None` value is computed when the body is encoded at send time.
pub fn auto_headers(req: &ResolvedRequest) -> Vec<AutoHeader> {
    let host = request_url(req).ok().map(|url| host_header(&url));
    let body = (!matches!(req.body, ResolvedBody::None)).then(|| BodyFacts {
        length: body::declared_length(&req.body),
        content_type: body::declared_content_type(&req.body),
    });
    auto_rows(
        &req.method,
        host,
        body,
        &req.headers,
        &req.disabled_auto_headers,
        req.settings.decompress,
    )
}

// Returned once per request; boxing would only complicate the contract's pattern matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Completed {
        response: Response,
        sent: SentRequest,
    },
    Cancelled,
}

/// Sends one request. Cancellation yields `Outcome::Cancelled`, not an error;
/// `settings.timeout_ms` bounds the whole exchange (0 = no limit).
pub async fn send(
    req: &ResolvedRequest,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<Outcome, HttpError> {
    let timeout_ms = req.settings.timeout_ms;
    let bounded = async {
        let exchange = exchange(req, opts);
        if timeout_ms == 0 {
            return exchange.await;
        }
        tokio::time::timeout(Duration::from_millis(timeout_ms), exchange)
            .await
            .map_err(|_| HttpError::Timeout(timeout_ms))?
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Ok(Outcome::Cancelled),
        result = bounded => result.map(|(response, sent)| Outcome::Completed { response, sent }),
    }
}

/// The host the request's own URL names, as the transport resolves and verifies it
/// (`None` when the URL is invalid).
pub fn request_host(req: &ResolvedRequest) -> Option<String> {
    request_url(req).ok()?.host_str().map(str::to_owned)
}

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// What a protocol codec (h1/h2) reports back for one exchange.
pub(crate) struct Exchanged {
    pub version: HttpVersion,
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub header_bytes: u64,
    /// Wire body (after transfer framing, before Content-Encoding decode).
    pub body: spill::SpillWriter,
    pub sent_headers: Vec<(String, String)>,
    pub body_size: u64,
    pub ttfb: Duration,
    pub download: Duration,
}

/// The request as sent on one hop; redirects rewrite it (RFC 9110 §15.4, Fetch).
struct Hop {
    method: String,
    url: Url,
    /// User headers, minus those dropped by earlier redirects.
    headers: Vec<ResolvedHeader>,
    body: Option<body::Encoded>,
    /// Per-hop auth; cleared by a cross-origin redirect.
    auth: WireAuth,
    /// The Digest challenge being answered and the last nonce count sent for it.
    digest: Option<(Challenge, u32)>,
}

/// Request headers that describe the body; dropped when a redirect turns it into a GET.
const BODY_HEADERS: [&str; 5] = [
    "content-type",
    "content-length",
    "content-encoding",
    "content-language",
    "content-location",
];
/// Never forwarded to a different origin (`Host` is recomputed by the auto header).
const CROSS_ORIGIN_DROPPED: [&str; 4] = ["authorization", "cookie", "proxy-authorization", "host"];

fn named(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

impl Hop {
    fn follow(&mut self, next: Url, status: u16) {
        let to_get = match status {
            301 | 302 => self.method.eq_ignore_ascii_case("POST"),
            303 => !self.method.eq_ignore_ascii_case("HEAD"),
            _ => false,
        };
        if to_get {
            self.method = "GET".to_owned();
            self.body = None;
            self.headers.retain(|h| !named(&BODY_HEADERS, &h.name));
        }
        if next.origin() != self.url.origin() {
            self.headers.retain(|h| {
                !named(&CROSS_ORIGIN_DROPPED, &h.name) && h.origin.kind != HeaderOriginKind::Auth
            });
            self.auth = WireAuth::None;
            self.digest = None;
        }
        self.url = next;
    }

    /// Adds this hop's wire auth rows (SigV4 signs `rows` as they stand) and returns the
    /// URL to send, which carries the SigV4 query pairs for `add_to: query`.
    fn authorize(
        &mut self,
        rows: &mut Vec<SentHeader>,
        opts: &SendOptions,
    ) -> Result<Url, HttpError> {
        let mut url = self.url.clone();
        let body = self.body.as_ref().map_or(&[][..], |b| b.bytes.as_slice());
        match &self.auth {
            WireAuth::None => {}
            WireAuth::Digest {
                username, password, ..
            } => {
                if let Some((challenge, nc)) = &mut self.digest {
                    *nc += 1;
                    let cred = DigestCredentials {
                        username: username.clone(),
                        password: password.clone(),
                    };
                    let uri = &url[Position::BeforePath..Position::AfterQuery];
                    let value = digest::respond(
                        challenge,
                        &cred,
                        &self.method,
                        uri,
                        body,
                        &cnonce(opts)?,
                        *nc,
                    )?;
                    rows.push(auth_row("Authorization", value));
                }
            }
            WireAuth::AwsSigV4 {
                access_key,
                secret_key,
                session_token,
                region,
                service,
                add_to,
            } => {
                let input = SigV4Input {
                    method: self.method.clone(),
                    url: url.clone(),
                    headers: rows
                        .iter()
                        .map(|h| (h.name.clone(), h.value.clone()))
                        .collect(),
                    body_sha256: hex(ring::digest::digest(&ring::digest::SHA256, body).as_ref()),
                    access_key: access_key.clone(),
                    secret_key: secret_key.clone(),
                    session_token: session_token.clone(),
                    region: region.clone(),
                    service: service.clone(),
                    add_to: *add_to,
                };
                let now = opts
                    .auth_clock
                    .as_ref()
                    .map_or_else(SystemTime::now, |clock| (clock.0)());
                let signed = sigv4::sign(&input, now)?;
                rows.extend(signed.headers.into_iter().map(|(n, v)| auth_row(&n, v)));
                if !signed.query.is_empty() {
                    let mut query = url.query().unwrap_or_default().to_owned();
                    for (key, value) in &signed.query {
                        if !query.is_empty() {
                            query.push('&');
                        }
                        percent_encode(key, &mut query);
                        query.push('=');
                        percent_encode(value, &mut query);
                    }
                    url.set_query(Some(&query));
                }
            }
        }
        Ok(url)
    }

    /// The Digest challenge to answer after the 401 `ex`, if one more try is allowed:
    /// one retry per hop, plus one more when the server marks the nonce `stale`.
    fn digest_retry(&self, ex: &Exchanged, retries: u32) -> Result<Option<Challenge>, HttpError> {
        let WireAuth::Digest { algorithm, qop, .. } = &self.auth else {
            return Ok(None);
        };
        if ex.status != 401 || retries >= 2 {
            return Ok(None);
        }
        let mut challenges = Vec::new();
        for (_, value) in
            (ex.headers.iter()).filter(|(n, _)| n.eq_ignore_ascii_case("www-authenticate"))
        {
            challenges.extend(digest::parse_challenges(value)?);
        }
        let Some(mut challenge) = challenges
            .into_iter()
            .find(|c| algorithm.is_none_or(|a| a == c.algorithm))
        else {
            return Ok(None);
        };
        if retries == 1 && !challenge.stale {
            return Ok(None);
        }
        if let Some(qop) = qop
            && challenge.qop.iter().any(|o| o.eq_ignore_ascii_case(qop))
        {
            challenge.qop = vec![qop.clone()];
        }
        Ok(Some(challenge))
    }
}

fn auth_row(name: &str, value: String) -> SentHeader {
    SentHeader {
        name: name.to_owned(),
        value,
        origin: HeaderOrigin {
            kind: HeaderOriginKind::Auth,
            id: None,
            name: None,
        },
    }
}

/// Digest cnonce: injected, or 16 random bytes in hex.
fn cnonce(opts: &SendOptions) -> Result<String, HttpError> {
    if let Some(entropy) = &opts.auth_cnonce {
        return Ok((entropy.0)());
    }
    let mut bytes = [0u8; 16];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| HttpError::Protocol("no system randomness for the Digest cnonce".into()))?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `Set-Cookie` values of a response head.
fn set_cookies(headers: &[(String, String)]) -> Vec<String> {
    headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| v.clone())
        .collect()
}

async fn exchange(
    req: &ResolvedRequest,
    opts: &SendOptions,
) -> Result<(Response, SentRequest), HttpError> {
    let started = Instant::now();
    validate(req)?;
    let mut hop = Hop {
        method: req.method.clone(),
        url: request_url(req)?,
        headers: req.headers.clone(),
        body: body::encode(&req.body).await?,
        auth: req.auth.clone(),
        digest: None,
    };
    let mut redirects = Vec::new();
    let mut followed = 0u32;
    // Digest retries on the current hop.
    let mut retries = 0u32;
    loop {
        let conn = connect::open(&hop.url, &req.settings, opts).await?;
        let spill = req.settings.spill_bytes;
        let host = (!conn.h2).then(|| host_header(&hop.url));
        let mut rows = request_headers(&hop, host, req);
        if let Some(jar) = &opts.cookies
            && !hop
                .headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("cookie"))
            && let Some(value) = jar.header_value(&hop.url)
        {
            rows.push(SentHeader {
                name: "Cookie".to_owned(),
                value,
                origin: HeaderOrigin::cookie_jar(),
            });
        }
        let url = hop.authorize(&mut rows, opts)?;
        let body = hop.body.as_ref().map(|b| b.bytes.as_slice());
        let (headers, origins): (Vec<_>, Vec<_>) = rows
            .into_iter()
            .map(|h| ((h.name, h.value), h.origin))
            .unzip();
        let ex = if conn.h2 {
            h2::exchange(conn.io, &hop.method, &url, headers, body, spill).await?
        } else {
            let absolute;
            let mut headers = headers;
            let target = if conn.absolute_form {
                absolute = connect::without_userinfo(&url);
                // Last, past `origins`: proxy credentials stay out of `SentRequest`.
                headers.extend(
                    conn.proxy_auth
                        .map(|v| ("Proxy-Authorization".to_owned(), v)),
                );
                absolute.as_str()
            } else {
                &url[Position::BeforePath..Position::AfterQuery]
            };
            let ex = h1::exchange(conn.io, &hop.method, target, headers, body, spill).await?;
            if conn.absolute_form && ex.status == 407 {
                return Err(HttpError::ProxyAuth);
            }
            ex
        };
        // Stored before following a redirect, so a login 302 keeps its cookies.
        if let Some(jar) = &opts.cookies {
            jar.store(&hop.url, &set_cookies(&ex.headers));
        }

        if let Some(challenge) = hop.digest_retry(&ex, retries)? {
            retries += 1;
            redirects.push(Redirect {
                url: hop.url.to_string(),
                status: ex.status,
            });
            hop.digest = Some((challenge, 0));
            continue;
        }
        if let Some(next) = redirect_target(req, &hop.url, &ex)? {
            if followed >= req.settings.max_redirects {
                return Err(HttpError::TooManyRedirects(req.settings.max_redirects));
            }
            followed += 1;
            retries = 0;
            redirects.push(Redirect {
                url: hop.url.to_string(),
                status: ex.status,
            });
            hop.follow(next, ex.status);
            continue;
        }

        let micros = |d: Duration| u64::try_from(d.as_micros()).unwrap_or(u64::MAX);
        let wire = ex.body.len();
        let decoded = body::finish(&ex.headers, ex.body, spill, req.settings.decompress).await?;
        let response = Response {
            status: ex.status,
            reason: ex.reason,
            version: ex.version,
            url: hop.url.to_string(),
            headers: ex.headers,
            body: decoded.body,
            encoding: decoded.encoding,
            size: Size {
                headers: ex.header_bytes,
                wire,
                body: decoded.size,
            },
            // Phases of the last hop; `total` spans the whole redirect chain.
            timing: Timing {
                dns: micros(conn.dns),
                connect: micros(conn.connect),
                tls: micros(conn.tls),
                ttfb: micros(ex.ttfb),
                download: micros(ex.download),
                total: micros(started.elapsed()),
            },
            redirects,
            tls: conn.tls_info,
            wire_body: decoded.wire,
        };
        let sent = SentRequest {
            method: hop.method,
            // As sent: includes the SigV4 query pairs.
            url: url.to_string(),
            version: ex.version,
            // The codecs write `headers` in order (h2 lowercases names), so origins line up.
            headers: (ex.sent_headers.into_iter().zip(origins))
                .map(|((name, value), origin)| SentHeader {
                    name,
                    value,
                    origin,
                })
                .collect(),
            body_size: ex.body_size,
        };
        return Ok((response, sent));
    }
}

/// Where to go next when `ex` is a redirect that should be followed.
fn redirect_target(
    req: &ResolvedRequest,
    current: &Url,
    ex: &Exchanged,
) -> Result<Option<Url>, HttpError> {
    if !req.settings.follow_redirects || !matches!(ex.status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some((_, location)) = ex
        .headers
        .iter()
        .rev()
        .find(|(n, _)| n.eq_ignore_ascii_case("location"))
    else {
        return Ok(None);
    };
    let invalid = |reason: String| HttpError::InvalidUrl {
        url: location.clone(),
        reason,
    };
    let mut next = current
        .join(location.trim())
        .map_err(|e| invalid(e.to_string()))?;
    if !matches!(next.scheme(), "http" | "https") {
        return Err(invalid(format!("unsupported scheme {}", next.scheme())));
    }
    next.set_fragment(None);
    Ok(Some(next))
}

/// Rejects what cannot be written as an HTTP message (RFC 9110 §5.1, §5.5, §9.1) before
/// any connection is made, so nothing malformed — e.g. an injected header — hits the wire.
fn validate(req: &ResolvedRequest) -> Result<(), HttpError> {
    let invalid = |reason: String| Err(HttpError::InvalidRequest { reason });
    if !is_token(&req.method) {
        return invalid(format!("method {:?} is not a valid token", req.method));
    }
    for ResolvedHeader { name, value, .. } in &req.headers {
        if !is_token(name) {
            return invalid(format!("header name {name:?} is not a valid token"));
        }
        if value.contains(['\r', '\n', '\0']) {
            return invalid(format!("header {name:?} value contains CR, LF or NUL"));
        }
    }
    Ok(())
}

/// RFC 9110 `token`: one or more `tchar`.
fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// `req.url` with `req.params` appended (RFC 3986 percent-encoding) and no fragment.
fn request_url(req: &ResolvedRequest) -> Result<Url, HttpError> {
    let invalid = |reason: String| HttpError::InvalidUrl {
        url: req.url.clone(),
        reason,
    };
    let mut url = Url::parse(&req.url).map_err(|e| invalid(e.to_string()))?;
    // The reason stays free of URL parts: callers may swap `url` for a form without
    // the values the request was built from.
    if !matches!(url.scheme(), "http" | "https") {
        return Err(invalid("unsupported scheme".to_owned()));
    }
    url.set_fragment(None);
    if !req.params.is_empty() {
        let mut query = url.query().unwrap_or_default().to_owned();
        for (key, value) in &req.params {
            if !query.is_empty() {
                query.push('&');
            }
            percent_encode(key, &mut query);
            query.push('=');
            percent_encode(value, &mut query);
        }
        url.set_query(Some(&query));
    }
    Ok(url)
}

fn percent_encode(s: &str, out: &mut String) {
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
}

fn host_header(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// What the auto headers need to know about a request body; `None` fields are only known
/// once the body is encoded at send time.
struct BodyFacts {
    length: Option<String>,
    /// `None` = no Content-Type header at all.
    content_type: Option<Option<String>>,
}

/// The auto header rows, in wire order, flagged disabled (by name in `disabled`) or
/// overridden (the user sets the same name). A row whose value is `None` is sent with the
/// value computed at send time. Without `decompress` no encoding is asked for.
fn auto_rows(
    method: &str,
    host: Option<String>,
    body: Option<BodyFacts>,
    user: &[ResolvedHeader],
    disabled: &[String],
    decompress: bool,
) -> Vec<AutoHeader> {
    let (content_length, content_type) = match body {
        Some(body) => (Some(body.length), body.content_type),
        // Methods that normally carry a body announce an empty one (RFC 9110 §8.6).
        None => (
            named(&["POST", "PUT", "PATCH"], method).then(|| Some("0".to_owned())),
            None,
        ),
    };
    let rows: [(&str, Option<Option<String>>); 6] = [
        ("Host", host.map(Some)),
        (
            "User-Agent",
            Some(Some(
                concat!("sendrook/", env!("CARGO_PKG_VERSION")).to_owned(),
            )),
        ),
        ("Accept", Some(Some("*/*".to_owned()))),
        (
            "Accept-Encoding",
            decompress.then(|| Some("gzip, deflate, br".to_owned())),
        ),
        ("Content-Length", content_length),
        ("Content-Type", content_type),
    ];
    rows.into_iter()
        .filter_map(|(name, value)| {
            Some(AutoHeader {
                name: name.to_owned(),
                value: value?,
                disabled: disabled.iter().any(|d| d.eq_ignore_ascii_case(name)),
                overridden: user.iter().any(|h| h.name.eq_ignore_ascii_case(name)),
            })
        })
        .collect()
}

/// Headers to send, in order: the active auto headers (neither disabled nor overridden,
/// origin `auto`), then the user's headers exactly as entered, with their origin.
fn request_headers(hop: &Hop, host: Option<String>, req: &ResolvedRequest) -> Vec<SentHeader> {
    let body = hop.body.as_ref().map(|b| BodyFacts {
        length: Some(b.bytes.len().to_string()),
        content_type: b.content_type.clone().map(Some),
    });
    let (disabled, decompress) = (&req.disabled_auto_headers, req.settings.decompress);
    let auto = auto_rows(&hop.method, host, body, &hop.headers, disabled, decompress)
        .into_iter()
        .filter(|row| !row.disabled && !row.overridden)
        .filter_map(|row| {
            Some(SentHeader {
                name: row.name,
                value: row.value?,
                origin: HeaderOrigin::auto(),
            })
        });
    let user = hop.headers.iter().map(|h| SentHeader {
        name: h.name.clone(),
        value: h.value.clone(),
        origin: h.origin.clone(),
    });
    auto.chain(user).collect()
}
