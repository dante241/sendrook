//! TLS via rustls (ring provider only): platform verifier (plus extra PEM roots) or, with
//! verification off, any certificate (handshake signatures are still checked); optional
//! client certificate; ALPN h2/http1.1. Negotiated parameters and the peer chain are
//! reported after the handshake in both modes.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, ProtocolVersion, SignatureScheme,
};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls_platform_verifier::Verifier;
use sendrook_model::{CertInfo, ClientCert, TlsInfo};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use x509_parser::extensions::GeneralName;

use crate::{HttpError, ResolvedClientCert};

/// Performs the handshake with `host` (as `Url::host_str` gives it); returns the stream,
/// whether ALPN chose `h2`, and what was negotiated. `tree_cert` (the request's
/// `settings.client_cert`) is presented when set.
pub(crate) async fn handshake(
    tcp: TcpStream,
    host: &str,
    _port: u16,
    verify: bool,
    tree_cert: Option<&ClientCert>,
    _rules: &[ResolvedClientCert],
    extra_roots: &[PathBuf],
) -> Result<(TlsStream<TcpStream>, bool, TlsInfo), HttpError> {
    // IPv6 literals come bracketed; `ServerName` parses IP literals itself.
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let server_name =
        ServerName::try_from(name.to_owned()).map_err(|e| HttpError::Tls(e.to_string()))?;
    let config = config(verify, tree_cert, extra_roots)?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(server_name, tcp)
        .await
        .map_err(|e| HttpError::Tls(e.to_string()))?;
    let conn = stream.get_ref().1;
    let h2 = conn.alpn_protocol() == Some(b"h2");
    let info = info(conn);
    Ok((stream, h2, info))
}

fn info(conn: &ClientConnection) -> TlsInfo {
    let version = match conn.protocol_version() {
        Some(ProtocolVersion::TLSv1_3) => "TLSv1.3".to_owned(),
        Some(ProtocolVersion::TLSv1_2) => "TLSv1.2".to_owned(),
        Some(other) => format!("{other:?}"),
        None => String::new(),
    };
    let cipher = conn
        .negotiated_cipher_suite()
        .map(|s| s.suite())
        .map(|s| s.as_str().map_or_else(|| format!("{s:?}"), str::to_owned))
        .unwrap_or_default();
    TlsInfo {
        version,
        cipher,
        alpn: conn
            .alpn_protocol()
            .map(|p| String::from_utf8_lossy(p).into_owned()),
        peer_certs: conn
            .peer_certificates()
            .unwrap_or_default()
            .iter()
            .filter_map(cert_info)
            .collect(),
    }
}

/// `None` for a certificate x509-parser cannot read (the handshake already accepted it).
fn cert_info(der: &CertificateDer<'_>) -> Option<CertInfo> {
    let (_, cert) = x509_parser::parse_x509_certificate(der).ok()?;
    let sans = match cert.subject_alternative_name() {
        Ok(Some(ext)) => ext.value.general_names.iter().map(san).collect(),
        _ => Vec::new(),
    };
    Some(CertInfo {
        subject: cert.subject().to_string(),
        issuer: cert.issuer().to_string(),
        not_before: cert.validity().not_before.timestamp(),
        not_after: cert.validity().not_after.timestamp(),
        serial_hex: hex(cert.raw_serial()),
        sans,
        sha256_hex: sha256_hex(der),
    })
}

fn san(name: &GeneralName<'_>) -> String {
    match name {
        GeneralName::DNSName(s) | GeneralName::RFC822Name(s) | GeneralName::URI(s) => {
            (*s).to_owned()
        }
        GeneralName::IPAddress(bytes) => match <[u8; 4]>::try_from(*bytes) {
            Ok(v4) => IpAddr::from(v4).to_string(),
            Err(_) => match <[u8; 16]>::try_from(*bytes) {
                Ok(v6) => IpAddr::from(v6).to_string(),
                Err(_) => hex(bytes),
            },
        },
        other => other.to_string(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 through the ring provider's hash (the only hash implementation linked in).
fn sha256_hex(der: &[u8]) -> String {
    match rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256.tls13() {
        Some(suite) => hex(suite.common.hash_provider.hash(der).as_ref()),
        None => String::new(),
    }
}

fn pem_error(path: &Path, e: rustls_pki_types::pem::Error) -> HttpError {
    match e {
        rustls_pki_types::pem::Error::Io(source) => HttpError::ReadFile {
            path: path.to_path_buf(),
            source,
        },
        other => HttpError::Tls(format!("invalid PEM in {}: {other}", path.display())),
    }
}

/// Every certificate in the PEM file at `path`; a file without any is not PEM.
fn pem_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>, HttpError> {
    let certs = CertificateDer::pem_file_iter(path)
        .map_err(|e| pem_error(path, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| pem_error(path, e))?;
    if certs.is_empty() {
        return Err(HttpError::Tls(format!(
            "no PEM certificate in {}",
            path.display()
        )));
    }
    Ok(certs)
}

fn config(
    verify: bool,
    client_cert: Option<&ClientCert>,
    extra_roots: &[PathBuf],
) -> Result<ClientConfig, HttpError> {
    let tls = |e: rustls::Error| HttpError::Tls(e.to_string());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(tls)?;
    let verifier: Arc<dyn ServerCertVerifier> = if !verify {
        Arc::new(AcceptAnyCert(provider))
    } else if extra_roots.is_empty() {
        Arc::new(Verifier::new(provider).map_err(tls)?)
    } else {
        let mut roots = Vec::new();
        for path in extra_roots {
            roots.extend(pem_certs(path)?);
        }
        Arc::new(Verifier::new_with_extra_roots(roots, provider).map_err(tls)?)
    };
    let builder = builder
        .dangerous()
        .with_custom_certificate_verifier(verifier);
    let mut config = match client_cert {
        None => builder.with_no_client_auth(),
        Some(cc) => {
            let certs = pem_certs(Path::new(&cc.cert_path))?;
            let key = PrivateKeyDer::from_pem_file(&cc.key_path)
                .map_err(|e| pem_error(Path::new(&cc.key_path), e))?;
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
