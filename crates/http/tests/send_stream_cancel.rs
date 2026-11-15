//! AR-44 under cancellation: a body larger than `spill_bytes` is already on disk while it
//! is still arriving (bounded memory), and cancelling removes the spill file — both while
//! receiving and while decoding. Local servers only (AR-101).
//!
//! Spill files are random `sendrook-*` names in `std::env::temp_dir()`; the tests track
//! only files created after their own snapshot and run one at a time.

mod common;

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{keep_alive_server, resolved, scripted_server};
use sendrook_http::{HttpError, Outcome, SendOptions, send};
use sendrook_model::ResolvedRequest;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Serialises the tests in this file so each one sees only its own spill files.
static SERIAL: Mutex<()> = Mutex::const_new(());

fn spill_files() -> HashSet<PathBuf> {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("sendrook-"))
        .map(|e| e.path())
        .collect()
}

/// Waits for a spill file created after `before` to reach at least `min` bytes.
async fn new_spill_file(before: &HashSet<PathBuf>, min: u64) -> PathBuf {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let grown = spill_files()
            .into_iter()
            .find(|p| !before.contains(p) && std::fs::metadata(p).is_ok_and(|m| m.len() >= min));
        if let Some(path) = grown {
            return path;
        }
        assert!(
            Instant::now() < deadline,
            "no spill file reached {min} bytes"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn assert_removed(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while path.exists() {
        assert!(
            Instant::now() < deadline,
            "spill file {} left behind after cancel",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn spawn_send(
    req: ResolvedRequest,
    cancel: CancellationToken,
) -> JoinHandle<Result<Outcome, HttpError>> {
    tokio::spawn(async move { send(&req, &SendOptions::default(), cancel).await })
}

async fn assert_cancelled(task: JoinHandle<Result<Outcome, HttpError>>) {
    match task.await.unwrap() {
        Ok(Outcome::Cancelled) => {}
        Ok(Outcome::Completed { response, .. }) => {
            panic!("expected Cancelled, completed with {:?}", response.size)
        }
        Err(e) => panic!("expected Cancelled, got {}: {e}", e.code()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn receiving_body_is_on_disk_before_it_ends_and_cancel_removes_it() {
    const SPILL: u64 = 64 * 1024;
    let _serial = SERIAL.lock().await;
    let before = spill_files();

    // Read-to-close body of 2×SPILL, then the server holds the connection open: the body
    // never ends, so anything on disk was written while still receiving.
    let mut raw = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    raw.extend(std::iter::repeat_n(b'x', 2 * SPILL as usize));
    let addr = keep_alive_server(&raw).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = SPILL;

    let cancel = CancellationToken::new();
    let task = spawn_send(req, cancel.clone());
    let file = new_spill_file(&before, SPILL).await;
    assert!(!task.is_finished(), "body cannot have completed");
    cancel.cancel();
    assert_cancelled(task).await;
    assert_removed(&file).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_during_decode_stops_and_removes_the_spill_file() {
    const SPILL: u64 = 1024 * 1024;
    let _serial = SERIAL.lock().await;
    let before = spill_files();

    // 64 concatenated gzip members of 8 MiB zeros: ~512 KiB on the wire (stays in memory),
    // 512 MiB decoded — long enough to cancel mid-decode.
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&vec![0u8; 8 * 1024 * 1024]).unwrap();
    let member = enc.finish().unwrap();
    let compressed = member.repeat(64);
    assert!(
        (compressed.len() as u64) < SPILL,
        "test setup: wire must stay in memory"
    );
    let mut raw = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        compressed.len()
    )
    .into_bytes();
    raw.extend_from_slice(&compressed);
    let addr = scripted_server(&raw, Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = SPILL;

    let cancel = CancellationToken::new();
    let task = spawn_send(req, cancel.clone());
    // Only the decoded body can reach SPILL bytes on disk.
    let file = new_spill_file(&before, SPILL).await;
    cancel.cancel();
    assert_cancelled(task).await;
    assert_removed(&file).await;
}
