//! TLS via rustls (ring provider only, D9): platform verifier or, with verification off,
//! any certificate (handshake signatures are still checked); optional client certificate;
//! ALPN h2/http1.1.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls_platform_verifier::BuilderVerifierExt;
use sendrook_model::ClientCert;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use url::Host;

use crate::HttpError;

/// Performs the handshake; returns the stream and whether ALPN chose `h2`.
pub(crate) async fn handshake(
    tcp: TcpStream,
    host: Host<&str>,
    verify: bool,
    client_cert: Option<&ClientCert>,
) -> Result<(TlsStream<TcpStream>, bool), HttpError> {
    let server_name = match host {
        Host::Domain(name) => {
            ServerName::try_from(name.to_owned()).map_err(|e| HttpError::Tls(e.to_string()))?
        }
        Host::Ipv4(ip) => ServerName::from(std::net::IpAddr::from(ip)),
        Host::Ipv6(ip) => ServerName::from(std::net::IpAddr::from(ip)),
    };
    let stream = TlsConnector::from(Arc::new(config(verify, client_cert)?))
        .connect(server_name, tcp)
        .await
        .map_err(|e| HttpError::Tls(e.to_string()))?;
    let h2 = stream.get_ref().1.alpn_protocol() == Some(b"h2");
    Ok((stream, h2))
}

fn config(verify: bool, client_cert: Option<&ClientCert>) -> Result<ClientConfig, HttpError> {
    let tls = |e: rustls::Error| HttpError::Tls(e.to_string());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(tls)?;
    let builder = if verify {
        builder.with_platform_verifier().map_err(tls)?
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyCert(provider)))
    };
    let mut config = match client_cert {
        None => builder.with_no_client_auth(),
        Some(cc) => {
            let pem = |path: &str, e: rustls_pki_types::pem::Error| match e {
                rustls_pki_types::pem::Error::Io(source) => HttpError::ReadFile {
                    path: path.into(),
                    source,
                },
                other => HttpError::Tls(format!("invalid PEM in {path}: {other}")),
            };
            let certs = CertificateDer::pem_file_iter(&cc.cert_path)
                .map_err(|e| pem(&cc.cert_path, e))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| pem(&cc.cert_path, e))?;
            let key =
                PrivateKeyDer::from_pem_file(&cc.key_path).map_err(|e| pem(&cc.key_path, e))?;
            builder.with_client_auth_cert(certs, key).map_err(tls)?
        }
    };
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

/// `verify_tls = false`: trusts any certificate chain and name, but still verifies the
/// handshake signatures so the peer must hold the certificate's key.
#[derive(Debug)]
struct AcceptAnyCert(Arc<CryptoProvider>);

impl ServerCertVerifier for AcceptAnyCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
