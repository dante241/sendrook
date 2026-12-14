//! AC-02: `format_version` 7 on save; AC-03: changing the request kind.

use std::fs;
use std::path::Path;

use sendrook_model::{
    Body, CURRENT_FORMAT_VERSION, Extra, Item, NewItem, ParentRef, RawLang, RealtimeSpec, Request,
    RequestEdit, RequestKind,
};
use serde_json::{Value, json};

use super::model::{selftest_copy, snapshot};
use super::support::*;

fn manifest_version(dir: &Path) -> u64 {
    let text = fs::read_to_string(dir.join("sendrook.yaml")).unwrap();
    let v: Value = sendrook_model::from_yaml(&text).unwrap();
    v["format_version"].as_u64().unwrap()
}

/// Opens `dir`, lets `edit` change the model, saves it all.
fn edit_and_save(dir: &Path, edit: impl FnOnce(&mut sendrook_model::Workspace)) {
    let mut opened = sendrook_workspace::open(dir).unwrap();
    edit(&mut opened.workspace);
    sendrook_workspace::save(&opened.workspace, dir, &mut opened.file_index).unwrap();
}

fn push(ws: &mut sendrook_model::Workspace, r: Request) {
    ws.collections[0].items.push(Item::Request(r));
}

#[test]
fn ac02_a_http_only_workspace_stays_at_6() {
    let (_tmp, dir) = selftest_copy();
    assert_eq!(manifest_version(&dir), 6);
    edit_and_save(&dir, |ws| ws.collections[0].name.push_str(" 2"));
    assert_eq!(manifest_version(&dir), 6);
}

#[test]
fn ac02_b_protocol_request_raises_to_7_and_never_lowers() {
    for make in [countries as fn() -> Request, chat_stream, live_prices] {
        let (_tmp, dir) = selftest_copy();
        let r = make();
        let id = r.id;
        edit_and_save(&dir, |ws| push(ws, r));
        assert_eq!(manifest_version(&dir), 7);
        edit_and_save(&dir, |ws| {
            ws.collections[0]
                .items
                .retain(|i| !matches!(i, Item::Request(r) if r.id == id));
        });
        assert_eq!(manifest_version(&dir), 7);
    }
    assert!(sendrook_workspace::uses_protocols(
        &proto_model("a", "b", "c").0
    ));
    assert_eq!(sendrook_workspace::PROTOCOLS_FORMAT_VERSION, 7);
}

#[test]
fn ac02_c_http_kind_with_graphql_body_is_7() {
    let (_tmp, dir) = selftest_copy();
    let mut r = get_json();
    r.body = graphql_body("{ a }", "", None);
    edit_and_save(&dir, |ws| push(ws, r));
    assert_eq!(manifest_version(&dir), 7);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_d_newer_manifest_is_read_only_and_save_refused() {
    let fx = proto().await;
    let manifest = fx.root.join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    let newer = CURRENT_FORMAT_VERSION + 1;
    let text: String = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!("format_version: {newer}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    fs::write(&manifest, &text).unwrap();
    let before = snapshot(&fx.root);

    let engine = sendrook_engine::Engine::with_shared(fx.shared.clone());
    let snap = engine.open_workspace(&fx.root).await.unwrap();
    assert!(snap.tree.read_only);
    assert!(
        codes(&snap.warnings).contains(&"workspace.format_too_new".to_string()),
        "{:?}",
        snap.warnings
    );
    let _ = engine
        .edit_request(fx.ids.get_json, RequestEdit::Name("Renamed".into()))
        .await;
    assert!(engine.save_request(fx.ids.get_json).await.is_err());
    assert_eq!(snapshot(&fx.root), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_e_unknown_kind_or_body_type_warns_for_that_file_only() {
    for (target, from, to) in [
        ("countries", "kind: graphql", "kind: carrier_pigeon"),
        ("get_json", "type: none", "type: soap"),
    ] {
        let fx = proto_with(|ws, ids| {
            if target == "get_json" {
                req_mut(ws, ids.get_json).body = Body::Raw {
                    lang: RawLang::Text,
                    text: "x".into(),
                    extra: Extra::new(),
                };
            }
        })
        .await;
        let id = if target == "countries" {
            fx.ids.countries
        } else {
            fx.ids.get_json
        };
        let file = fx.file(id);
        let text = fs::read_to_string(&file).unwrap();
        let (from, to) = if target == "get_json" {
            ("type: raw", to)
        } else {
            (from, to)
        };
        assert!(text.contains(from), "{text}");
        fs::write(&file, text.replace(from, to)).unwrap();

        let engine = sendrook_engine::Engine::with_shared(fx.shared.clone());
        let snap = engine.open_workspace(&fx.root).await.unwrap();
        let parse = with_code(&snap.warnings, "workspace.parse");
        assert_eq!(parse.len(), 1, "{:?}", snap.warnings);
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            parse[0].args.get("path").is_some_and(|p| p.contains(&name)),
            "{:?}",
            parse[0]
        );
        let all = [
            fx.ids.countries,
            fx.ids.chat,
            fx.ids.prices,
            fx.ids.get_json,
        ];
        for other in all.into_iter().filter(|o| *o != id) {
            engine.request(other).await.unwrap();
        }
    }
}

fn raw_json(text: &str) -> Body {
    Body::Raw {
        lang: RawLang::Json,
        text: text.into(),
        extra: Extra::new(),
    }
}

fn http(method: &str, body: Body) -> Request {
    let mut r = request("R", RequestKind::Http, method, "http://h/");
    r.body = body;
    r.headers = vec![kv("X-A", "1")];
    r
}

#[test]
fn ac03_a_raw_json_query_becomes_graphql_body() {
    let mut r = http(
        "POST",
        raw_json(r#"{"query":"{ a }","variables":{"x":1},"operationName":"Q"}"#),
    );
    r.apply(RequestEdit::Kind(RequestKind::Graphql));
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(r.method, "POST");
    assert_eq!(r.body, graphql_body("{ a }", "{\n  \"x\": 1\n}", Some("Q")));
}

#[test]
fn ac03_b_other_body_gives_empty_graphql_and_post() {
    let mut r = http(
        "GET",
        Body::Raw {
            lang: RawLang::Text,
            text: "hello".into(),
            extra: Extra::new(),
        },
    );
    r.apply(RequestEdit::Kind(RequestKind::Graphql));
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(r.method, "POST");
    assert_eq!(r.body, graphql_body("", "", None));
}

#[test]
fn ac03_c_graphql_to_http_gives_pretty_raw_json() {
    let mut r = http("POST", graphql_body("{ a }", "{\"x\":1}", Some("Q")));
    r.kind = RequestKind::Graphql;
    let headers = r.headers.clone();
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    assert_eq!(r.headers, headers);
    let Body::Raw { lang, text, .. } = &r.body else {
        panic!("not raw: {:?}", r.body)
    };
    assert_eq!(*lang, RawLang::Json);
    assert!(text.contains('\n'), "not pretty: {text}");
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        v,
        json!({"query": "{ a }", "variables": {"x": 1}, "operationName": "Q"})
    );
    assert_eq!(key_order(text), ["query", "variables", "operationName"]);

    let mut bare = http("POST", graphql_body("{ b }", "", None));
    bare.kind = RequestKind::Graphql;
    bare.apply(RequestEdit::Kind(RequestKind::Http));
    let Body::Raw { text, .. } = &bare.body else {
        panic!("not raw: {:?}", bare.body)
    };
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(v, json!({"query": "{ b }"}));
}

#[test]
fn ac03_d_realtime_kinds_keep_body_and_realtime() {
    let body = raw_json(r#"{"k":1}"#);
    let mut r = http("POST", body.clone());
    r.apply(RequestEdit::Kind(RequestKind::Websocket));
    assert_eq!(r.kind, RequestKind::Websocket);
    assert_eq!(r.body, body);
    assert_eq!(r.realtime, Some(RealtimeSpec::default()));

    let spec = RealtimeSpec {
        ping_interval_s: Some(5),
        ..RealtimeSpec::default()
    };
    r.realtime = Some(spec.clone());
    r.apply(RequestEdit::Kind(RequestKind::Sse));
    assert_eq!(r.kind, RequestKind::Sse);
    assert_eq!(r.realtime, Some(spec));
    assert_eq!(r.body, body);

    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    assert_eq!(r.body, body);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_same_kind_changes_nothing() {
    for r in [countries(), chat_stream(), live_prices(), get_json()] {
        let mut after = r.clone();
        after.apply(RequestEdit::Kind(r.kind));
        assert_eq!(after, r);
    }
    let fx = proto().await;
    let before = fx.engine.request(fx.ids.countries).await.unwrap();
    let draft = fx
        .engine
        .edit_request(fx.ids.countries, RequestEdit::Kind(RequestKind::Graphql))
        .await
        .unwrap();
    assert_eq!(draft.request, before.request);
    assert!(!draft.dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_hand_written_graphql_with_raw_body_not_rewritten() {
    let fx = proto_with(|ws, ids| {
        req_mut(ws, ids.countries).body = raw_json(r#"{"query":"{ hand }"}"#);
    })
    .await;
    let file = fx.file(fx.ids.countries);
    let before = fs::read(&file).unwrap();
    let engine = sendrook_engine::Engine::with_shared(fx.shared.clone());
    engine.open_workspace(&fx.root).await.unwrap();
    let r = engine.request(fx.ids.countries).await.unwrap();
    assert_eq!(r.request.kind, RequestKind::Graphql);
    assert!(matches!(r.request.body, Body::Raw { .. }));
    assert!(!r.dirty);
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_g_create_request_of_each_kind() {
    let fx = proto().await;
    let parent = ParentRef::Collection(fx.ids.protocols);
    let (id, _) = fx
        .engine
        .create_request(parent, "G", None, RequestKind::Graphql)
        .await
        .unwrap();
    let r = fx.engine.request(id).await.unwrap().request;
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(r.method, "POST");
    assert_eq!(r.body, graphql_body("", "", None));

    for kind in [RequestKind::Websocket, RequestKind::Sse] {
        let (id, _) = fx
            .engine
            .create_request(parent, "S", None, kind)
            .await
            .unwrap();
        let r = fx.engine.request(id).await.unwrap().request;
        assert_eq!(r.kind, kind);
        assert_eq!(r.method, "GET");
        assert_eq!(r.realtime, Some(RealtimeSpec::default()));
    }

    let (id, _) = fx
        .engine
        .create_item(parent, NewItem::Request, "H", None)
        .await
        .unwrap();
    let r = fx.engine.request(id).await.unwrap().request;
    assert_eq!(r.kind, RequestKind::Http);
    assert_eq!(r.method, "GET");
    assert_eq!(r.realtime, None);
}
