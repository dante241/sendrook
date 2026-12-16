//! Spilled response bodies of an app that quits: the process drops nothing, so
//! `EngineShared::remove_response_files` deletes the files of every response still
//! kept, by every engine over that state. Spill files go to a temp dir private to
//! this test binary, so tests running elsewhere never show up in its counts.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{NewItem, ParentRef, RequestEdit, RequestSettings, WorkspaceTemplate};

/// The temp dir of this process, private to it.
fn temp_dir() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        tempfile::env::override_temp_dir(dir.path()).unwrap();
        dir
    })
    .path()
}

fn spill_files() -> Vec<PathBuf> {
    std::fs::read_dir(temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("sendrook-"))
        .map(|e| e.path())
        .collect()
}

/// Answers every connection with a body well past the spill limit used below.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut head = Vec::new();
            let mut chunk = [0u8; 4096];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&chunk[..n]),
                }
            }
            let body = vec![b'x'; 64 * 1024];
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
    base
}

/// An engine over `shared` with a workspace in `dir` holding one request to `url`
/// whose body spills past 1 KiB.
async fn engine_with_request(
    shared: &std::sync::Arc<EngineShared>,
    dir: &Path,
    url: &str,
) -> (Engine, sendrook_model::Id) {
    let engine = Engine::with_shared(shared.clone());
    engine
        .create_workspace(dir, "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (coll, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "C", None)
        .await
        .unwrap();
    let (request, _) = engine
        .create_item(ParentRef::Collection(coll), NewItem::Request, "R", None)
        .await
        .unwrap();
    engine
        .edit_request(request, RequestEdit::Url(url.to_owned()))
        .await
        .unwrap();
    let settings = RequestSettings {
        spill_bytes: Some(1024),
        ..RequestSettings::default()
    };
    engine
        .edit_request(request, RequestEdit::Settings(settings))
        .await
        .unwrap();
    (engine, request)
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_deletes_the_spilled_bodies_every_engine_still_keeps() {
    temp_dir();
    let base = serve();
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, req_a) = engine_with_request(&shared, dir_a.path(), &base).await;
    let (b, req_b) = engine_with_request(&shared, dir_b.path(), &base).await;
    for (engine, request, tab) in [(&a, req_a, "a1"), (&a, req_a, "a2"), (&b, req_b, "b1")] {
        let view = engine
            .send_for_tab(tab, request, Default::default(), CancellationToken::new())
            .await
            .unwrap()
            .expect("not cancelled");
        assert_eq!(view.body.len, 64 * 1024);
    }
    // A second send in a tab keeps both responses (current and previous).
    a.send_for_tab("a1", req_a, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(spill_files().len(), 4, "one spilled body per kept response");

    shared.remove_response_files();
    assert_eq!(spill_files(), Vec::<PathBuf>::new());

    // Dropping the engines after the cleanup is harmless; new responses spill again
    // and go with their engine.
    drop(b);
    a.send_for_tab("a3", req_a, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(spill_files().len(), 1);
    drop(a);
    assert_eq!(spill_files(), Vec::<PathBuf>::new());
}
