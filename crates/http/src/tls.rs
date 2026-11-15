//! TLS via rustls (ring provider only, D9) with the platform verifier and ALPN h2/http1.1.

use std::sync::Arc;

use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use url::Host;

use crate::HttpError;

/// Performs the handshake; returns the stream and whether ALPN chose `h2`.
pub(crate) async fn handshake(
    tcp: TcpStream,
    host: Host<&str>,
) -> Result<(TlsStream<TcpStream>, bool), HttpError> {
    let server_name = match host {
        Host::Domain(name) => {
            ServerName::try_from(name.to_owned()).map_err(|e| HttpError::Tls(e.to_string()))?
        }
        Host::Ipv4(ip) => ServerName::from(std::net::IpAddr::from(ip)),
        Host::Ipv6(ip) => ServerName::from(std::net::IpAddr::from(ip)),
    };
    let stream = TlsConnector::from(Arc::new(config()?))
        .connect(server_name, tcp)
        .await
        .map_err(|e| HttpError::Tls(e.to_string()))?;
    let h2 = stream.get_ref().1.alpn_protocol() == Some(b"h2");
    Ok((stream, h2))
}

fn config() -> Result<ClientConfig, HttpError> {
    let tls = |e: rustls::Error| HttpError::Tls(e.to_string());
    let mut config =
        ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
            .with_safe_default_protocol_versions()
            .map_err(tls)?
            .with_platform_verifier()
            .map_err(tls)?
            .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}
