use std::collections::VecDeque;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};

use super::{FirstFlight, config};
use crate::{Alpn, HttpError, SendOptions, TlsConfigs};

/// Reads hand out `reads` in order (`Ok` = these bytes, `Err` = this failure); every
/// write fails with `write`.
struct Scripted {
    reads: VecDeque<Result<&'static [u8], io::ErrorKind>>,
    write: io::ErrorKind,
}

impl AsyncRead for Scripted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Poll::Ready(match self.reads.pop_front() {
            Some(Ok(bytes)) => {
                buf.put_slice(bytes);
                Ok(())
            }
            Some(Err(kind)) => Err(kind.into()),
            None => Ok(()),
        })
    }
}

impl AsyncWrite for Scripted {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Ready(Err(self.write.into()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn first_flight(
    reads: impl IntoIterator<Item = Result<&'static [u8], io::ErrorKind>>,
    tls13: bool,
) -> FirstFlight<Scripted> {
    FirstFlight {
        inner: Scripted {
            reads: reads.into_iter().collect(),
            write: io::ErrorKind::ConnectionAborted,
        },
        unanswered: tls13,
    }
}

#[tokio::test]
async fn a_reset_before_the_first_tls13_byte_is_a_tls_error() {
    let mut buf = [0; 8];
    let mut read = first_flight([Err(io::ErrorKind::ConnectionReset)], true);
    let e = read.read(&mut buf).await.unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::ConnectionReset);
    assert_eq!(HttpError::from(e).code(), "http.tls");

    let mut write = first_flight([], true);
    let e = write
        .write_all(b"GET / HTTP/1.1\r\n\r\n")
        .await
        .unwrap_err();
    assert_eq!(HttpError::from(e).code(), "http.tls");
}

#[tokio::test]
async fn a_reset_once_the_server_answered_or_in_tls12_stays_an_io_error() {
    let mut buf = [0; 8];
    let mut answered = first_flight(
        [Ok(&b"HTTP"[..]), Err(io::ErrorKind::ConnectionReset)],
        true,
    );
    assert_eq!(answered.read(&mut buf).await.unwrap(), 4);
    let e = answered.read(&mut buf).await.unwrap_err();
    assert_eq!(HttpError::from(e).code(), "http.io");
    let e = answered.write_all(b"x").await.unwrap_err();
    assert_eq!(HttpError::from(e).code(), "http.io");

    let mut tls12 = first_flight([Err(io::ErrorKind::ConnectionReset)], false);
    let e = tls12.read(&mut buf).await.unwrap_err();
    assert_eq!(HttpError::from(e).code(), "http.io");

    let mut timed_out = first_flight([Err(io::ErrorKind::TimedOut)], true);
    let e = timed_out.read(&mut buf).await.unwrap_err();
    assert_eq!(HttpError::from(e).code(), "http.io");
}

fn cached(configs: &TlsConfigs) -> usize {
    configs.0.lock().unwrap().len()
}

#[test]
fn two_tls_caches_are_independent() {
    let a = TlsConfigs::default();
    let b = TlsConfigs::default();

    let first = config(&a, false, None, &[], Alpn::H2H1).unwrap();
    let again = config(&a, false, None, &[], Alpn::H2H1).unwrap();
    assert!(
        Arc::ptr_eq(&first, &again),
        "same cache, same inputs: reused"
    );
    assert_eq!(cached(&a), 1);
    assert_eq!(cached(&b), 0, "b must not see a's entry");

    let other = config(&b, false, None, &[], Alpn::H2H1).unwrap();
    assert!(
        !Arc::ptr_eq(&first, &other),
        "b builds its own config instead of reusing a's"
    );
    assert_eq!(cached(&a), 1);
    assert_eq!(cached(&b), 1);
}

#[test]
fn tls_cache_stays_within_32_entries() {
    let dir = std::env::temp_dir().join(format!("sendrook-tls-cap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let configs = TlsConfigs::default();
    let mut peak = 0;
    for i in 0..33 {
        let cert = rcgen::generate_simple_self_signed(vec![format!("host{i}.test")]).unwrap();
        let path = dir.join(format!("root{i}.pem"));
        std::fs::write(&path, cert.cert.pem()).unwrap();
        config(&configs, true, None, &[path], Alpn::H2H1).unwrap();
        let len = cached(&configs);
        assert!(len <= 32, "cache grew to {len} entries");
        peak = peak.max(len);
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(peak, 32, "up to 32 distinct configs are kept");
}

#[test]
fn send_options_carry_a_tls_cache_hidden_from_debug() {
    let opts = SendOptions::default();
    let tls: &Arc<TlsConfigs> = &opts.tls;
    assert_eq!(cached(tls), 0);
    assert!(!format!("{opts:?}").contains("tls"));
}
