//! AC-05: response bodies are kept up to `history.max_body_bytes` (flag `truncated`,
//! full length in `body_len`), a spilled body stays readable in its tab, request bodies
//! are kept by kind (text, form pairs, multipart names + paths, binary path + size).

use std::fs;

use sendrook_model::{
    Body, HistoryBody, Id, MultipartPart, PartValue, Request, ResponseSource, UserSettings,
};

use crate::m4b::common::*;

const BIG: usize = 12_000_000;

/// `/n/<len>` answers `len` bytes (`a`…`z` cycling, so a prefix is checkable).
fn sized(hit: &Hit) -> Reply {
    match hit.path().strip_prefix("/n/") {
        Some(n) => {
            let n: usize = n.parse().unwrap();
            let body: Vec<u8> = (0..n).map(|i| b'a' + (i % 26) as u8).collect();
            Reply::new(200, body).header("Content-Type", "text/plain")
        }
        None => fixture_route(hit),
    }
}

fn expected(n: usize) -> Vec<u8> {
    (0..n).map(|i| b'a' + (i % 26) as u8).collect()
}

fn get(n: usize) -> Request {
    request(
        &format!("Get {n}"),
        "GET",
        &format!("{{{{baseUrl}}}}/n/{n}"),
    )
}

/// Sends `id`, opens its entry in a fresh viewer; returns (tab, entry, viewer id, length
/// of the stored body). The stored length is what the viewer reports, and its last byte
/// is the matching byte of the original body.
async fn stored(fx: &Fx, id: Id) -> (String, sendrook_model::HistorySummary, String, u64) {
    let (tab, _) = fx.send(id).await;
    let e = fx.entry_of(id).await;
    let view_id = Id::new().to_string();
    let view = fx
        .engine
        .history_view(&view_id, e.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: e.id,
            truncated: e.truncated
        }
    );
    let n = view.body.len;
    if n > 0 {
        let last = fx.engine.response_bytes(&view_id, n - 1, 16).await.unwrap();
        assert_eq!(
            last,
            vec![b'a' + ((n - 1) % 26) as u8],
            "bytes past the stored body"
        );
    }
    (tab, e, view_id, n)
}

#[tokio::test]
async fn ac05_a_one_byte_over_the_limit_is_cut_and_flagged() {
    let srv = Server::with(sized);
    let r = get(MIB + 1);
    let id = r.id;
    let fx = Fx::open_extra(&srv.base, vec![r]).await;
    let (_, e, view_id, len) = stored(&fx, id).await;
    assert!(e.truncated);
    assert_eq!(e.body_len, (MIB + 1) as u64);
    assert_eq!(len, MIB as u64);
    let head = fx.engine.response_bytes(&view_id, 0, 64).await.unwrap();
    assert_eq!(head, expected(64));
}

#[tokio::test]
async fn ac05_b_exactly_the_limit_is_not_truncated() {
    let srv = Server::with(sized);
    let r = get(MIB);
    let id = r.id;
    let fx = Fx::open_extra(&srv.base, vec![r]).await;
    let (_, e, _, len) = stored(&fx, id).await;
    assert!(!e.truncated);
    assert_eq!(e.body_len, MIB as u64);
    assert_eq!(len, MIB as u64);
}

#[tokio::test]
async fn ac05_c_spilled_body_keeps_first_mib_and_tab_reads_all() {
    let srv = Server::with(sized);
    let r = get(BIG);
    let id = r.id;
    let fx = Fx::open_extra(&srv.base, vec![r]).await;
    let (tab, e, _, len) = stored(&fx, id).await;
    assert!(e.truncated);
    assert_eq!(e.body_len, BIG as u64);
    assert_eq!(len, MIB as u64);
    // The tab still reads the whole body from its spill file after the history write.
    let tail = fx
        .engine
        .response_bytes(&tab, (BIG - 26) as u64, 26)
        .await
        .unwrap();
    assert_eq!(tail, expected(BIG)[BIG - 26..].to_vec());
}

#[tokio::test]
async fn ac05_d_request_bodies_by_kind() {
    let srv = Server::fixture();
    let mut raw = request("Raw", "POST", "{{baseUrl}}/raw");
    raw.body = Body::raw(sendrook_model::RawLang::Text, "plain words");
    let mut form = request("Form", "POST", "{{baseUrl}}/form");
    form.body = Body::form_urlencoded(vec![kv("city", "Hanoi"), kv("password", "{{password}}")]);
    let mut multi = request("Multi", "POST", "{{baseUrl}}/multi");
    multi.body = Body::multipart(vec![
        MultipartPart::new(
            "note",
            PartValue::Text {
                value: "hi".into(),
                extra: Default::default(),
            },
        ),
        MultipartPart::new(
            "doc",
            PartValue::File {
                path: "files/doc.txt".into(),
                content_type: None,
                extra: Default::default(),
            },
        ),
    ]);
    let mut bin = request("Bin", "POST", "{{baseUrl}}/bin");
    bin.body = Body::binary("files/blob.bin");
    let ids = [raw.id, form.id, multi.id, bin.id];
    let fx = Fx::open_extra(&srv.base, vec![raw, form, multi, bin]).await;
    fs::create_dir_all(fx.root().join("files")).unwrap();
    fs::write(fx.root().join("files/doc.txt"), "DOC-CONTENT-42").unwrap();
    fs::write(fx.root().join("files/blob.bin"), vec![7u8; 4321]).unwrap();
    for id in ids {
        fx.send(id).await;
    }

    match fx.full(ids[0]).await.request_body {
        HistoryBody::Text { text, truncated } => {
            assert_eq!(text, "plain words");
            assert!(!truncated);
        }
        other => panic!("raw body kept as {other:?}"),
    }
    match fx.full(ids[1]).await.request_body {
        HistoryBody::Form { fields } => assert_eq!(
            fields,
            vec![
                ("city".to_string(), "Hanoi".to_string()),
                ("password".to_string(), "***".to_string())
            ]
        ),
        other => panic!("form body kept as {other:?}"),
    }
    match fx.full(ids[2]).await.request_body {
        HistoryBody::Multipart { parts } => {
            let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, ["note", "doc"]);
            let doc = &parts[1];
            assert!(
                doc.file.as_deref().unwrap_or("").ends_with("doc.txt"),
                "{doc:?}"
            );
        }
        other => panic!("multipart body kept as {other:?}"),
    }
    match fx.full(ids[3]).await.request_body {
        HistoryBody::File { path, size } => {
            assert!(path.ends_with("blob.bin"), "{path}");
            assert_eq!(size, 4321);
        }
        other => panic!("binary body kept as {other:?}"),
    }
    for (name, bytes) in db_bytes(fx.data.path()) {
        assert!(
            !contains(&bytes, b"DOC-CONTENT-42"),
            "file bytes copied into {name}"
        );
        assert!(!contains(&bytes, PASSWORD.as_bytes()), "password in {name}");
    }
}

#[tokio::test]
async fn ac05_e_lower_limit_cuts_at_that_size() {
    let srv = Server::with(sized);
    let r = get(5_000);
    let id = r.id;
    let fx = Fx::open_extra(&srv.base, vec![r]).await;
    let snap = fx.engine.user_settings_snapshot();
    let mut settings: UserSettings = snap.settings;
    settings.history.max_body_bytes = 2_048;
    fx.engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    let (_, e, _, len) = stored(&fx, id).await;
    assert!(e.truncated);
    assert_eq!(e.body_len, 5_000);
    assert_eq!(len, 2_048);
}

#[tokio::test]
async fn ac05_f_empty_body() {
    let srv = Server::with(sized);
    let r = get(0);
    let id = r.id;
    let fx = Fx::open_extra(&srv.base, vec![r]).await;
    fx.send(id).await;
    let e = fx.entry_of(id).await;
    assert_eq!(e.body_len, 0);
    assert!(!e.truncated);
}
