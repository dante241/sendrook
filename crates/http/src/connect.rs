//! Opening a connection to the request's origin: name resolution, TCP, optional proxy
//! (HTTP absolute-form / CONNECT, SOCKS5) and TLS, with per-phase durations.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use hickory_resolver::Resolver;
use hickory_resolver::config::{ConnectionConfig, NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use sendrook_model::{EffectiveSettings, TlsInfo};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_socks::tcp::Socks5Stream;
use url::{Host, Url};

use crate::proxy::{self, ProxyRoute};
use crate::{Alpn, HttpError, Io, SendOptions, http_url, tls};

/// A ready-to-use connection for one exchange.
pub(crate) struct Opened {
    pub io: Box<dyn Io>,
    /// ALPN negotiated HTTP/2.
    pub h2: bool,
    /// Requests must use the absolute-form target (plain HTTP through an HTTP proxy).
    pub absolute_form: bool,
    pub dns: Duration,
    pub connect: Duration,
    pub tls: Duration,
    /// Negotiated TLS parameters; `None` for plain HTTP.
    pub tls_info: Option<TlsInfo>,
    /// `Proxy-Authorization` for absolute-form requests (from the proxy URL's userinfo).
    pub proxy_auth: Option<String>,
}

/// `https`/`wss` get TLS offering `alpn`; through an HTTP proxy, `https`, `ws` and `wss`
/// get a `CONNECT` tunnel (an upgrade cannot pass a forwarding proxy), `http` the
/// absolute form, except with `Alpn::H2` (HTTP/2 only, also cleartext) or `Alpn::None`
/// (raw streams): a tunnel too.
pub(crate) async fn open(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
    alpn: Alpn,
) -> Result<Opened, HttpError> {
    let invalid = |reason: &str| HttpError::InvalidUrl {
        url: without_userinfo(url).to_string(),
        reason: reason.to_owned(),
    };
    let host = url.host().ok_or_else(|| invalid("no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| invalid("no port"))?;
    let https = matches!(url.scheme(), "https" | "wss");
    let tunnel = url.scheme() != "http" || matches!(alpn, Alpn::H2 | Alpn::None);

    // An explicit `settings.proxy` wins over the resolver; `direct` skips the proxy.
    // Resolvers (env, PAC) see `ws`/`wss` as `http`/`https`, as browsers do.
    let routes = match settings.proxy.as_deref() {
        Some(raw) if raw.trim().eq_ignore_ascii_case("direct") => vec![ProxyRoute::Direct],
        Some(raw) => vec![proxy::proxy_route(raw, None)?],
        None => match &opts.proxy {
            Some(resolver) => resolver.route(&http_url(url)).await?,
            None => vec![ProxyRoute::Direct],
        },
    };
    let reached = first_reachable(&routes, &host, port, tunnel, opts).await?;
    let (stream, dns, connect) = (reached.stream, reached.dns, reached.connect);

    if !https {
        return Ok(Opened {
            io: Box::new(stream),
            h2: false,
            absolute_form: reached.absolute_form,
            dns,
            connect,
            tls: Duration::ZERO,
            tls_info: None,
            proxy_auth: reached.proxy_auth,
        });
    }
    let started = Instant::now();
    let (stream, h2, info) = tls::handshake(
        stream,
        url.host_str().unwrap_or_default(),
        port,
        settings.verify_tls,
        settings.client_cert.as_ref(),
        opts,
        alpn,
    )
    .await?;
    Ok(Opened {
        io: Box::new(stream),
        h2,
        absolute_form: false,
        dns,
        connect,
        tls: started.elapsed(),
        tls_info: Some(info),
        proxy_auth: None,
    })
}

/// A TCP stream to the origin, directly or through a proxy.
struct Reached {
    stream: TcpStream,
    dns: Duration,
    /// Proxy handshake included.
    connect: Duration,
    /// Requests must use the absolute-form target (plain HTTP through an HTTP proxy).
    absolute_form: bool,
    proxy_auth: Option<String>,
}

/// Tries `routes` in order, moving on when one fails, except when a proxy rejects the
/// credentials. Returns the last route's error.
async fn first_reachable(
    routes: &[ProxyRoute],
    host: &Host<&str>,
    port: u16,
    tunnel: bool,
    opts: &SendOptions,
) -> Result<Reached, HttpError> {
    let mut last = HttpError::Proxy("no route to try".into());
    for route in routes {
        let result = match route {
            ProxyRoute::Direct => tcp(host.clone(), port, opts).await.map(|conn| Reached {
                stream: conn.stream,
                dns: conn.dns,
                connect: conn.connect,
                absolute_form: false,
                proxy_auth: None,
            }),
            ProxyRoute::Http(proxy) => via_proxy(proxy, false, host, port, tunnel, opts).await,
            ProxyRoute::Socks5(proxy) => via_proxy(proxy, true, host, port, tunnel, opts).await,
        };
        match result {
            Ok(reached) => return Ok(reached),
            Err(HttpError::ProxyAuth) => return Err(HttpError::ProxyAuth),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Connects to the proxy and, when `tunnel` (or SOCKS), asks it for a tunnel to `host:port`.
async fn via_proxy(
    proxy_url: &Url,
    socks: bool,
    host: &Host<&str>,
    port: u16,
    tunnel: bool,
    opts: &SendOptions,
) -> Result<Reached, HttpError> {
    // Never echo proxy credentials into error messages.
    let shown = without_userinfo(proxy_url);
    let proxy_err = |message: String| HttpError::Proxy(format!("{shown}: {message}"));
    let proxy_host = proxy_url
        .host()
        .ok_or_else(|| proxy_err("no host".into()))?;
    let proxy_port = proxy_url
        .port_or_known_default()
        .unwrap_or(if socks { 1080 } else { 80 });
    let conn = tcp(proxy_host, proxy_port, opts)
        .await
        .map_err(|e| proxy_err(e.to_string()))?;
    let has_credentials = !proxy_url.username().is_empty();
    let user = percent_decoded(proxy_url.username());
    let pass = percent_decoded(proxy_url.password().unwrap_or_default());

    let started = Instant::now();
    let mut stream = conn.stream;
    let mut proxy_auth = None;
    if socks {
        let socks_err = |e: tokio_socks::Error| proxy_err(e.to_string());
        let target = match host {
            Host::Domain(name) => tokio_socks::TargetAddr::Domain((*name).into(), port),
            Host::Ipv4(ip) => tokio_socks::TargetAddr::Ip(SocketAddr::new((*ip).into(), port)),
            Host::Ipv6(ip) => tokio_socks::TargetAddr::Ip(SocketAddr::new((*ip).into(), port)),
        };
        stream = if has_credentials {
            let user = String::from_utf8_lossy(&user);
            let pass = String::from_utf8_lossy(&pass);
            Socks5Stream::connect_with_password_and_socket(stream, target, &user, &pass).await
        } else {
            Socks5Stream::connect_with_socket(stream, target).await
        }
        .map_err(socks_err)?
        .into_inner();
    } else {
        let credentials = has_credentials.then(|| {
            let mut raw = user;
            raw.push(b':');
            raw.extend_from_slice(&pass);
            format!("Basic {}", base64(&raw))
        });
        if tunnel {
            connect_tunnel(
                &mut stream,
                &format!("{host}:{port}"),
                credentials.as_deref(),
            )
            .await
            .map_err(|e| match e {
                HttpError::ProxyAuth => HttpError::ProxyAuth,
                HttpError::Proxy(m) => proxy_err(m),
                other => proxy_err(other.to_string()),
            })?;
        } else {
            proxy_auth = credentials;
        }
    }
    Ok(Reached {
        stream,
        dns: conn.dns,
        connect: conn.connect + started.elapsed(),
        absolute_form: !socks && !tunnel,
        proxy_auth,
    })
}

/// `%XX` escapes decoded (URL userinfo is stored percent-encoded).
fn percent_decoded(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    out
}

/// Standard base64 with padding.
fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `url` with any `user:password@` removed.
pub(crate) fn without_userinfo(url: &Url) -> Url {
    let mut clean = url.clone();
    // Only fails for URLs that cannot carry userinfo, which then have none.
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    clean
}

/// `CONNECT authority` on an HTTP proxy; succeeds on a 2xx reply, 407 = `ProxyAuth`.
async fn connect_tunnel(
    stream: &mut TcpStream,
    authority: &str,
    credentials: Option<&str>,
) -> Result<(), HttpError> {
    let auth = credentials
        .map(|value| format!("Proxy-Authorization: {value}\r\n"))
        .unwrap_or_default();
    stream
        .write_all(
            format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n{auth}\r\n").as_bytes(),
        )
        .await?;
    // Read byte-wise so nothing after the reply head (the tunnel's data) is consumed.
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            return Err(HttpError::Proxy("CONNECT reply head too large".into()));
        }
        head.push(stream.read_u8().await?);
    }
    let mut slots = [httparse::EMPTY_HEADER; 64];
    let mut reply = httparse::Response::new(&mut slots);
    reply
        .parse(&head)
        .map_err(|e| HttpError::Proxy(format!("bad CONNECT reply: {e}")))?;
    match reply.code {
        Some(code) if (200..300).contains(&code) => Ok(()),
        Some(407) => Err(HttpError::ProxyAuth),
        code => Err(HttpError::Proxy(format!(
            "CONNECT refused with status {}",
            code.unwrap_or(0)
        ))),
    }
}

pub(crate) struct Connected {
    pub stream: TcpStream,
    pub dns: Duration,
    pub connect: Duration,
}

/// Resolves `host` (no DNS for IP literals) and connects to the first address that accepts.
pub(crate) async fn tcp(
    host: Host<&str>,
    port: u16,
    opts: &SendOptions,
) -> Result<Connected, HttpError> {
    let started = Instant::now();
    let addrs = match host {
        Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Domain(name) => resolve(name, port, opts).await?,
    };
    let dns = started.elapsed();

    let started = Instant::now();
    let mut last_err = None;
    for addr in &addrs {
        match TcpStream::connect(addr).await {
            Ok(stream) => {
                stream.set_nodelay(true)?;
                return Ok(Connected {
                    stream,
                    dns,
                    connect: started.elapsed(),
                });
            }
            Err(e) => last_err = Some((addr, e)),
        }
    }
    Err(match last_err {
        Some((addr, source)) => HttpError::Connect {
            addr: addr.to_string(),
            source,
        },
        None => dns_error(host.to_string(), "no addresses"),
    })
}

async fn resolve(name: &str, port: u16, opts: &SendOptions) -> Result<Vec<SocketAddr>, HttpError> {
    let addrs: Vec<SocketAddr> = match &opts.dns_servers {
        // System resolver: honours hosts file, split DNS, mDNS.
        None => tokio::net::lookup_host((name, port))
            .await
            .map_err(|e| dns_error(name, e))?
            .collect(),
        Some(servers) => resolve_with(servers, name)
            .await?
            .into_iter()
            .map(|ip| SocketAddr::new(ip, port))
            .collect(),
    };
    if addrs.is_empty() {
        return Err(dns_error(name, "no addresses"));
    }
    Ok(addrs)
}

async fn resolve_with(servers: &[SocketAddr], name: &str) -> Result<Vec<IpAddr>, HttpError> {
    let name_servers = servers
        .iter()
        .map(|server| {
            let mut udp = ConnectionConfig::udp();
            udp.port = server.port();
            let mut tcp = ConnectionConfig::tcp();
            tcp.port = server.port();
            NameServerConfig::new(server.ip(), true, vec![udp, tcp])
        })
        .collect();
    let resolver = Resolver::builder_with_config(
        ResolverConfig::from_name_servers(name_servers),
        TokioRuntimeProvider::default(),
    )
    .build()
    .map_err(|e| dns_error(name, e))?;
    let lookup = resolver
        .lookup_ip(name)
        .await
        .map_err(|e| dns_error(name, e))?;
    Ok(lookup.iter().collect())
}

fn dns_error(host: impl Into<String>, message: impl ToString) -> HttpError {
    HttpError::Dns {
        host: host.into(),
        message: message.to_string(),
    }
}
