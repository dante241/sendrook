//! Name resolution and TCP connect, with per-phase durations.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use hickory_resolver::Resolver;
use hickory_resolver::config::{ConnectionConfig, NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use tokio::net::TcpStream;
use url::Host;

use crate::{HttpError, SendOptions};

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
