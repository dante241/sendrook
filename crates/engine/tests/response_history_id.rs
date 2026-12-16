//! A live `ResponseView` names the history entry its send is recorded as, and
//! nothing when history is off.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    HistoryQuery, Id, NewItem, ParentRef, RequestEdit, ResponseView, WorkspaceTemplate,
};

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let _ = s.read(&mut [0u8; 4096]);
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok");
        }
    });
    base
}

/// An engine with `data_dir` (`None` = history off), its request and one send's view.
async fn send(data_dir: Option<PathBuf>) -> (Engine, Id, ResponseView, tempfile::TempDir) {
    let opts = SharedOptions {
        data_dir,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let e = Engine::with_shared(EngineShared::new(opts).unwrap());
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
    e.edit_request(req, RequestEdit::Url(serve()))
        .await
        .unwrap();
    let tab = Id::new().to_string();
    let sent = e.send_for_tab(&tab, req, Default::default(), CancellationToken::new());
    let view = sent.await.unwrap().expect("completed");
    (e, req, view, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn live_view_names_the_entry_its_send_is_recorded_as() {
    let data = tempfile::tempdir().unwrap();
    let (e, req, view, _dir) = send(Some(data.path().to_path_buf())).await;
    e.history_idle().await;
    let query = HistoryQuery {
        text: None,
        request_id: Some(req),
        before: None,
        limit: 1,
    };
    let newest = e.history_list(query).await.unwrap().entries.remove(0);
    assert_eq!(view.history_id, Some(newest.id));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_history_the_view_names_no_entry() {
    let (_e, _req, view, _dir) = send(None).await;
    assert_eq!(view.history_id, None);
}
