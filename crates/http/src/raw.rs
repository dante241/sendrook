//! `stream_connect`: a bare byte stream (TCP or TLS, possibly through a proxy) for
//! protocols that frame their own messages (MQTT).

use sendrook_model::{EffectiveSettings, Timing, TlsInfo};
use tokio_util::sync::CancellationToken;
use url::{Position, Url};

use crate::{Alpn, HttpError, Io, SendOptions, bounded, connect, micros};

/// An open byte stream to `origin`.
pub struct StreamConn {
    pub io: Box<dyn Io>,
    /// `dns`, `connect` and `tls` only.
    pub timing: Timing,
    pub tls_info: Option<TlsInfo>,
    /// `mqtt://host:port` / `mqtts://host:port`: the URL's scheme, host and port (default
    /// 1883/8883 filled in), without userinfo.
    pub origin: Url,
}

/// Opens a byte stream: TCP for `mqtt` (default port 1883), TLS offering no ALPN for
/// `mqtts` (8883). Proxies, CA roots, TLS verification and client certificates apply as
/// for `http`/`https` to the same host and port; an HTTP proxy is always asked for a
/// `CONNECT` tunnel. `settings.timeout_ms` bounds the connect; cancelling drops the
/// attempt with `HttpError::Cancelled`.
pub async fn stream_connect(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<StreamConn, HttpError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(HttpError::Cancelled),
        result = bounded(settings.timeout_ms, open(url, settings, opts)) => result,
    }
}

async fn open(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<StreamConn, HttpError> {
    let (target, origin) = endpoints(url)?;
    let opened = connect::open(&target, settings, opts, Alpn::None).await?;
    Ok(StreamConn {
        io: opened.io,
        timing: Timing {
            dns: micros(opened.dns),
            connect: micros(opened.connect),
            tls: micros(opened.tls),
            ..Timing::default()
        },
        tls_info: opened.tls_info,
        origin,
    })
}

/// `url` as `http(s)://host:port/` (host parsing, IDN, proxy resolution and certificate
/// rules follow the special schemes; `mqtt`/`mqtts` are not special) and as its origin.
fn endpoints(url: &Url) -> Result<(Url, Url), HttpError> {
    let invalid = |reason: &str| HttpError::InvalidUrl {
        // Never echo credentials into error messages.
        url: format!(
            "{}{}",
            &url[..Position::BeforeUsername],
            &url[Position::BeforeHost..]
        ),
        reason: reason.to_owned(),
    };
    let (scheme, default_port) = match url.scheme() {
        "mqtt" => ("http", 1883),
        "mqtts" => ("https", 8883),
        other => return Err(invalid(&format!("unsupported scheme {other}"))),
    };
    if url.host_str().is_none_or(str::is_empty) {
        return Err(invalid("no host"));
    }
    let host = &url[Position::BeforeHost..Position::AfterHost];
    let port = url.port().unwrap_or(default_port);
    let target =
        Url::parse(&format!("{scheme}://{host}:{port}/")).map_err(|e| invalid(&e.to_string()))?;
    let host = target.host_str().ok_or_else(|| invalid("no host"))?;
    let origin = Url::parse(&format!("{}://{host}:{port}", url.scheme()))
        .map_err(|e| invalid(&e.to_string()))?;
    Ok((target, origin))
}
