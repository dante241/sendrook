//! TLS via rustls (ring provider only): platform verifier (plus extra PEM roots) or, with
//! verification off, any certificate (handshake signatures are still checked); a client
//! certificate chosen per hop (tree cert > first matching host rule > none), PEM or
//! PKCS#12; ALPN as the caller asks ([`Alpn`]). Negotiated parameters and the peer chain
//! are reported after the handshake in both modes. Built configs are cached by their
//! inputs, files keyed by path + mtime + size so an edited file is reloaded.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::SystemTime;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, ProtocolVersion, SignatureScheme,
};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls_platform_verifier::Verifier;
use sendrook_model::{CertInfo, ClientCert, TlsInfo};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use x509_parser::extensions::GeneralName;

use crate::{Alpn, HttpError, SendOptions, host_matches};

/// Performs the handshake with `host:port` (`host` as `Url::host_str` gives it); returns
/// the stream, whether ALPN chose `h2`, and what was negotiated. The client certificate is
/// `tree_cert` (the request's `settings.client_cert`) when set, else the first of
/// `opts.client_certs` whose host pattern matches this hop, else
/// `opts.default_client_cert`, else none.
pub(crate) async fn handshake(
    tcp: TcpStream,
    host: &str,
    port: u16,
    verify: bool,
    tree_cert: Option<&ClientCert>,
    opts: &SendOptions,
    alpn: Alpn,
) -> Result<(FirstFlight<TlsStream<TcpStream>>, bool, TlsInfo), HttpError> {
    // IPv6 literals come bracketed; `ServerName` parses IP literals itself.
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let server_name =
        ServerName::try_from(name.to_owned()).map_err(|e| HttpError::Tls(e.to_string()))?;
    let identity = match tree_cert {
        Some(cc) => Some(Identity::pem(cc)),
        None => opts
            .client_certs
            .iter()
            .find(|rule| host_matches(&rule.host, host, port))
            .map(|rule| Identity {
                cert: &rule.cert_path,
                key: rule.key_path.as_deref(),
                passphrase: rule.passphrase.as_deref(),
            })
            .or_else(|| opts.default_client_cert.as_ref().map(Identity::pem)),
    };
    let config = config(&opts.tls, verify, identity, &opts.extra_roots, alpn)?;
    let stream = TlsConnector::from(config)
        .connect(server_name, tcp)
        .await
        .map_err(|e| {
            // A server without `h2` refuses an `h2`-only offer with this alert.
            let refused = matches!(
                e.get_ref()
                    .and_then(|inner| inner.downcast_ref::<rustls::Error>()),
                Some(rustls::Error::AlertReceived(
                    rustls::AlertDescription::NoApplicationProtocol
                ))
            );
            if refused && alpn == Alpn::H2 {
                HttpError::H2Required
            } else {
                HttpError::Tls(e.to_string())
            }
        })?;
    let conn = stream.get_ref().1;
    let h2 = conn.alpn_protocol() == Some(b"h2");
    let info = info(conn);
    let unanswered = conn.protocol_version() == Some(ProtocolVersion::TLSv1_3);
    Ok((
        FirstFlight {
            inner: stream,
            unanswered,
        },
        h2,
        info,
    ))
}

/// A TLS stream that reports a connection reset before the server's first application
/// byte as a TLS failure.
///
/// A TLS 1.3 client finishes the handshake before the server has judged the client's
/// last flight (its certificate, or the lack of one), so that verdict arrives afterwards
/// as an alert followed by a close. A reset discards received bytes that were not read
/// yet on Windows, so the alert is lost and only the reset is seen. In TLS 1.2 the
/// verdict is part of the handshake, so `unanswered` starts `false`.
pub(crate) struct FirstFlight<S> {
    inner: S,
    /// TLS 1.3 and no application byte from the server yet.
    unanswered: bool,
}

impl<S> FirstFlight<S> {
    fn rejected<T>(&self, result: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        match result {
            Poll::Ready(Err(e))
                if self.unanswered
                    && matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::BrokenPipe
                    ) =>
            {
                Poll::Ready(Err(io::Error::new(
                    e.kind(),
                    rustls::Error::General(format!(
                        "the server ended the connection right after the handshake, before \
                         sending any data (it may require a client certificate): {e}"
                    )),
                )))
            }
            other => other,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for FirstFlight<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let result = Pin::new(&mut self.inner).poll_read(cx, buf);
        if buf.filled().len() > before {
            self.unanswered = false;
        }
        self.rejected(result)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for FirstFlight<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.inner).poll_write(cx, buf);
        self.rejected(result)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.inner).poll_flush(cx);
        self.rejected(result)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.inner).poll_shutdown(cx);
        self.rejected(result)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.inner).poll_write_vectored(cx, bufs);
        self.rejected(result)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

/// The client certificate for one hop. `cert` ending in `.p12`/`.pfx` is a PKCS#12
/// archive opened with `passphrase`; otherwise PEM, with the key in `key` (or in `cert`).
struct Identity<'a> {
    cert: &'a Path,
    key: Option<&'a Path>,
    passphrase: Option<&'a str>,
}

impl<'a> Identity<'a> {
    fn pem(cc: &'a ClientCert) -> Self {
        Identity {
            cert: Path::new(&cc.cert_path),
            key: Some(Path::new(&cc.key_path)).filter(|p| !p.as_os_str().is_empty()),
            passphrase: None,
        }
    }
}

impl Identity<'_> {
    fn is_pkcs12(&self) -> bool {
        self.cert
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|ext| ext.eq_ignore_ascii_case("p12") || ext.eq_ignore_ascii_case("pfx"))
    }

    fn load(&self) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), HttpError> {
        if self.is_pkcs12() {
            return pkcs12(self.cert, self.passphrase.unwrap_or_default());
        }
        let certs = pem_certs(self.cert)?;
        let key_path = self.key.unwrap_or(self.cert);
        let key = PrivateKeyDer::from_pem_file(key_path).map_err(|e| pem_error(key_path, e))?;
        Ok((certs, key))
    }
}

/// The first key + chain in the PKCS#12 archive at `path`. Errors never carry the
/// passphrase.
fn pkcs12(
    path: &Path,
    passphrase: &str,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), HttpError> {
    let data = std::fs::read(path).map_err(|source| HttpError::ReadFile {
        path: path.to_path_buf(),
        source,
    })?;
    let invalid =
        |reason: &str| HttpError::Tls(format!("cannot open PKCS#12 {}: {reason}", path.display()));
    let store = p12_keystore::KeyStore::from_pkcs12(
        &data,
        passphrase,
        p12_keystore::Pkcs12ImportPolicy::Strict,
    )
    .map_err(|e| invalid(&e.to_string()))?;
    let (_, chain) = store
        .private_key_chain()
        .ok_or_else(|| invalid("no private key"))?;
    let certs: Vec<CertificateDer<'static>> = chain
        .certs()
        .iter()
        .map(|cert| CertificateDer::from(cert.as_der().to_vec()))
        .collect();
    if certs.is_empty() {
        return Err(invalid("no certificate for the private key"));
    }
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(chain.key().as_der().to_vec()));
    Ok((certs, key))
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

/// A file a config was built from, as it was then: path, mtime, size.
type FileStamp = (PathBuf, SystemTime, u64);

fn stamp(path: &Path) -> Result<FileStamp, HttpError> {
    let read_error = |source| HttpError::ReadFile {
        path: path.to_path_buf(),
        source,
    };
    let meta = std::fs::metadata(path).map_err(read_error)?;
    let modified = meta.modified().map_err(read_error)?;
    Ok((path.to_path_buf(), modified, meta.len()))
}

#[derive(PartialEq, Eq, Hash)]
struct ConfigKey {
    verify: bool,
    roots: Vec<FileStamp>,
    cert: Vec<FileStamp>,
    passphrase: Option<String>,
    alpn: Alpn,
}

/// Bound on cached configs; the cache is simply emptied when full.
const MAX_CONFIGS: usize = 32;

/// Built client configs by their inputs; owned by whoever sends (one per engine state)
/// and handed to every hop through [`SendOptions::tls`].
#[derive(Default)]
pub struct TlsConfigs(Mutex<HashMap<ConfigKey, Arc<ClientConfig>>>);

/// The client config for these inputs, built once per (verify, cert files, root files,
/// ALPN) in `configs`.
fn config(
    configs: &TlsConfigs,
    verify: bool,
    identity: Option<Identity<'_>>,
    extra_roots: &[PathBuf],
    alpn: Alpn,
) -> Result<Arc<ClientConfig>, HttpError> {
    let roots = if verify {
        extra_roots
            .iter()
            .map(|path| stamp(path))
            .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };
    let cert = match &identity {
        None => Vec::new(),
        Some(id) => std::iter::once(id.cert)
            .chain(id.key)
            .map(stamp)
            .collect::<Result<_, _>>()?,
    };
    let key = ConfigKey {
        verify,
        roots,
        cert,
        passphrase: identity
            .as_ref()
            .and_then(|id| id.passphrase)
            .map(str::to_owned),
        alpn,
    };
    if let Some(config) = configs
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
    {
        return Ok(config.clone());
    }
    let config = Arc::new(build_config(verify, identity.as_ref(), extra_roots, alpn)?);
    let mut cache = configs.0.lock().unwrap_or_else(PoisonError::into_inner);
    if cache.len() >= MAX_CONFIGS {
        cache.clear();
    }
    cache.insert(key, config.clone());
    Ok(config)
}

fn build_config(
    verify: bool,
    identity: Option<&Identity<'_>>,
    extra_roots: &[PathBuf],
    alpn: Alpn,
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
    let mut config = match identity {
        None => builder.with_no_client_auth(),
        Some(id) => {
            let (certs, key) = id.load()?;
            builder.with_client_auth_cert(certs, key).map_err(tls)?
        }
    };
    config.alpn_protocols = match alpn {
        Alpn::H2H1 => vec![b"h2".to_vec(), b"http/1.1".to_vec()],
        Alpn::Http1 => vec![b"http/1.1".to_vec()],
        Alpn::H2 => vec![b"h2".to_vec()],
        Alpn::None => vec![],
    };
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

#[cfg(test)]
mod tests;
