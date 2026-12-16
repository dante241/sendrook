//! A response diff counts the changed header names whatever part it compares, so a
//! Body comparison reports the same `changed_headers` as a Headers one.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    DiffPart, Id, NewItem, ParentRef, RequestEdit, ResponseRef, WorkspaceTemplate,
};

/// `/text` answers `text/plain` "a\nb\n", anything else `application/json` "{}": the
/// two differ in Content-Type and Content-Length.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let text = String::from_utf8_lossy(&buf[..n]).contains("GET /text ");
            let (mime, body) = if text {
                ("text/plain", "a\nb\n")
            } else {
                ("application/json", "{}")
            };
            let reply = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(reply.as_bytes());
        }
    });
    base
}

#[tokio::test(flavor = "multi_thread")]
async fn body_diff_counts_changed_headers_like_a_headers_diff() {
    let e = Engine::with_shared(
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    e.create_workspace(dir.path(), "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (coll, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "C", None)
        .await
        .unwrap();
    let (req, _) = e
        .create_item(ParentRef::Collection(coll), NewItem::Request, "R", None)
        .await
        .unwrap();
    let (base, tab) = (serve(), Id::new().to_string());
    let mut views = Vec::new();
    for path in ["/text", "/json"] {
        e.edit_request(req, RequestEdit::Url(format!("{base}{path}")))
            .await
            .unwrap();
        let sent = e.send_for_tab(&tab, req, Default::default(), CancellationToken::new());
        views.push(sent.await.unwrap().expect("completed"));
    }
    let current = ResponseRef::Snapshot {
        id: views[1].snapshot_id,
    };
    let baseline = ResponseRef::Snapshot {
        id: views[0].snapshot_id,
    };
    let diff = |part| e.response_diff(Id::new(), current, baseline, part);
    let headers = diff(DiffPart::Headers)
        .await
        .unwrap()
        .expect("not cancelled");
    let body = diff(DiffPart::Body).await.unwrap().expect("not cancelled");
    assert_eq!(headers.changed_headers, Some(2));
    assert_eq!(
        body.changed_headers,
        Some(2),
        "the Body diff counts headers too"
    );
}
