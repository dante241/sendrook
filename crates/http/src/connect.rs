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

use crate::{HttpError, Io, SendOptions, tls};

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
}

pub(crate) async fn open(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<Opened, HttpError> {
    let invalid = |reason: &str| HttpError::InvalidUrl {
        url: without_userinfo(url).to_string(),
        reason: reason.to_owned(),
    };
    let host = url.host().ok_or_else(|| invalid("no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| invalid("no port"))?;
    let https = url.scheme() == "https";

    let (stream, dns, connect, absolute_form) = match &settings.proxy {
        None => {
            let conn = tcp(host.clone(), port, opts).await?;
            (conn.stream, conn.dns, conn.connect, false)
        }
        Some(proxy) => via_proxy(proxy, &host, port, https, opts).await?,
    };

    if !https {
        return Ok(Opened {
            io: Box::new(stream),
            h2: false,
            absolute_form,
            dns,
            connect,
            tls: Duration::ZERO,
            tls_info: None,
        });
    }
    let started = Instant::now();
    let (stream, h2, info) = tls::handshake(
        stream,
        url.host_str().unwrap_or_default(),
        port,
        settings.verify_tls,
        settings.client_cert.as_ref(),
        &opts.client_certs,
        &opts.extra_roots,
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
    })
}

/// Connects to the proxy and, where needed, asks it for a tunnel to `host:port`.
/// Returns the stream, dns + connect durations (proxy handshake included in connect)
/// and whether requests must be sent in absolute form.
async fn via_proxy(
    proxy: &str,
    host: &Host<&str>,
    port: u16,
    https: bool,
    opts: &SendOptions,
) -> Result<(TcpStream, Duration, Duration, bool), HttpError> {
    let proxy_url =
        Url::parse(proxy).map_err(|e| HttpError::Proxy(format!("invalid proxy URL: {e}")))?;
    // Never echo proxy credentials into error messages.
    let shown = without_userinfo(&proxy_url);
    let proxy_err = |message: String| HttpError::Proxy(format!("{shown}: {message}"));
    if !proxy_url.username().is_empty() || proxy_url.password().is_some() {
        return Err(proxy_err("proxy credentials are not supported yet".into()));
    }
    let socks = match proxy_url.scheme() {
        "http" => false,
        "socks5" | "socks5h" => true,
        other => return Err(proxy_err(format!("unsupported proxy scheme {other}"))),
    };
    let proxy_host = proxy_url
        .host()
        .ok_or_else(|| proxy_err("no host".into()))?;
    let proxy_port = proxy_url
        .port_or_known_default()
        .unwrap_or(if socks { 1080 } else { 80 });
    let conn = tcp(proxy_host, proxy_port, opts)
        .await
        .map_err(|e| proxy_err(e.to_string()))?;

    let started = Instant::now();
    let mut stream = conn.stream;
    if socks {
        let socks_err = |e: tokio_socks::Error| proxy_err(e.to_string());
        stream = match host {
            Host::Domain(name) => Socks5Stream::connect_with_socket(stream, (*name, port)).await,
            Host::Ipv4(ip) => Socks5Stream::connect_with_socket(stream, (*ip, port)).await,
            Host::Ipv6(ip) => Socks5Stream::connect_with_socket(stream, (*ip, port)).await,
        }
        .map_err(socks_err)?
        .into_inner();
    } else if https {
        connect_tunnel(&mut stream, &format!("{host}:{port}"))
            .await
            .map_err(|e| match e {
                HttpError::Proxy(m) => proxy_err(m),
                other => proxy_err(other.to_string()),
            })?;
    }
    let absolute_form = !socks && !https;
    Ok((
        stream,
        conn.dns,
        conn.connect + started.elapsed(),
        absolute_form,
    ))
}

/// `url` with any `user:password@` removed.
pub(crate) fn without_userinfo(url: &Url) -> Url {
    let mut clean = url.clone();
    // Only fails for URLs that cannot carry userinfo, which then have none.
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    clean
}

/// `CONNECT authority` on an HTTP proxy; succeeds on a 2xx reply.
async fn connect_tunnel(stream: &mut TcpStream, authority: &str) -> Result<(), HttpError> {
    stream
        .write_all(format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes())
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
