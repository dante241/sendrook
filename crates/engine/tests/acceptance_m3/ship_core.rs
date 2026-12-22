//! Ship-stage edges for AC-02/05/06/07/08/10 not pinned by the go-stage suite:
//! exact overflow token at depth 11, symlink escape after interpolation, empty
//! value inside a header, IPC JSON spans, previews around real sends, the GUI
//! path with a non-default context, case-insensitive tombstones and user rows
//! replacing generated headers.

use std::sync::atomic::Ordering;

use sendrook_engine::CancellationToken;
use sendrook_model::{
    EnvironmentSelection, HeaderOriginKind, Item, SendContext, SentRequest, SnippetLang,
};

use crate::m3::common::{
    Fx, collection, counting_source, engine_with, environment, fixed_source, folder, kv, kv_off,
    raw_body, request, sent_header, sent_values, serve_ok, var, vars, with_code, with_headers,
    workspace,
};

fn chain_vars(depth: usize) -> Vec<sendrook_model::Variable> {
    (1..=depth)
        .map(|i| {
            if i == depth {
                var(&format!("v{i}"), "end")
            } else {
                var(&format!("v{i}"), &format!("{{{{v{}}}}}", i + 1))
            }
        })
        .collect()
}

#[tokio::test]
async fn ac05_g_depth_eleven_sends_exactly_the_overflow_token() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{v1}}")]);
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    ws.variables = chain_vars(11);
    let fx = Fx::open(&ws).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("{{v11}}"));
    let rec = with_code(&warnings, "template.recursion");
    assert_eq!(rec.len(), 1, "{warnings:?}");
    assert_eq!(rec[0].args["name"], "v11");
    assert_eq!(rec[0].args["field"], "header.value");
    assert!(with_code(&warnings, "template.undefined").is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn ac05_e_interpolated_path_through_symlink_out_of_root_is_path_outside() {
    use crate::m3::common::{err_code, write_file};
    use sendrook_model::{Body, Extra};
    let outside = tempfile::tempdir().unwrap();
    write_file(&outside.path().join("secret.txt"), b"SECRET");
    let server = serve_ok();
    let mut bin = request("Bin", "POST", &server.base);
    bin.body = Body::Binary {
        path: "files/{{name}}.txt".into(),
        extra: Extra::new(),
    };
    let id = bin.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(bin)])]);
    ws.variables = vec![var("name", "link")];
    let fx = Fx::open(&ws).await;
    std::fs::create_dir_all(fx.path("files")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret.txt"), fx.path("files/link.txt"))
        .unwrap();
    assert_eq!(err_code(fx.send(id).await), "workspace.path_outside");
    assert_eq!(server.count(), 0, "nothing sent");
}

#[tokio::test]
async fn ac02_d_empty_value_inside_a_header_sends_bearer_prefix_without_warning() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("Authorization", "Bearer {{token}}")],
    );
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    let dev = environment("Dev", vec![var("token", "")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    let (_, sent, warnings) = fx.ok(id).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    let wire = server.last().header("authorization").unwrap();
    assert_eq!(wire.trim_end(), "Bearer", "{wire:?}");
    assert!(!wire.contains("{{"), "{wire:?}");
    let h = sent_header(&sent, "authorization");
    assert!(h.value.starts_with("Bearer"), "{:?}", h.value);
}

#[tokio::test]
async fn ac06_b_variable_context_ipc_json_carries_utf16_spans() {
    let r = with_headers(
        request("R", "GET", "http://h/"),
        &[("X-A", "é {{missing}}"), ("X-B", "😀{{x}}")],
    );
    let id = r.id;
    let fx = Fx::open(&workspace(vec![collection("C", vec![Item::Request(r)])])).await;
    let ctx = fx.engine.variable_context(id).await.unwrap();
    let json = serde_json::to_value(&ctx).unwrap();
    let issues = json["issues"].as_array().unwrap();
    let spans: Vec<(u64, u64, String)> = issues
        .iter()
        .map(|i| {
            (
                i["start"].as_u64().unwrap(),
                i["end"].as_u64().unwrap(),
                i["diagnostic"]["args"]["name"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            )
        })
        .collect();
    assert_eq!(
        spans,
        [(2, 13, "missing".to_string()), (2, 7, "x".to_string())],
        "{json}"
    );
    for i in issues {
        assert_eq!(i["diagnostic"]["code"], "template.undefined");
    }
}

#[tokio::test]
async fn ac07_d_previews_stay_literal_around_real_sends_on_both_paths() {
    let server = serve_ok();
    let r = raw_body(
        with_headers(request("R", "POST", &server.base), &[("X-U", "{{$uuid}}")]),
        "{{$timestamp}}",
    );
    let id = r.id;
    let (source, calls) = counting_source();
    let fx = Fx::open_on(
        &workspace(vec![collection("C", vec![Item::Request(r)])]),
        engine_with(source),
    )
    .await;
    let previews = async || {
        let curl = fx
            .engine
            .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap()
            .text;
        assert!(curl.contains("{{$uuid}}"), "{curl}");
        assert!(curl.contains("{{$timestamp}}"), "{curl}");
        let auto = fx.engine.auto_headers(id).await.unwrap();
        let len = auto
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("content-length"))
            .and_then(|h| h.value.clone());
        assert_eq!(len.as_deref(), Some("14"), "literal body length");
        assert!(
            fx.engine
                .variable_context(id)
                .await
                .unwrap()
                .issues
                .is_empty()
        );
    };
    previews().await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    fx.ok(id).await;
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "execute: one per occurrence"
    );
    fx.engine
        .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .expect("not cancelled");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        4,
        "send_for_tab: one per occurrence"
    );

    previews().await;
    assert_eq!(calls.load(Ordering::SeqCst), 4, "previews after sends");
}

/// Method, URL, version, (name, value, origin) per header, body size.
type WireShape = (String, String, String, Vec<(String, String, String)>, u64);

fn shape(s: &SentRequest) -> WireShape {
    (
        s.method.clone(),
        s.url.clone(),
        format!("{:?}", s.version),
        s.headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone(), format!("{:?}", h.origin)))
            .collect(),
        s.body_size,
    )
}

#[tokio::test]
async fn ac08_c_both_paths_honour_the_same_explicit_context() {
    let server = serve_ok();
    let r = raw_body(
        with_headers(
            request("R", "POST", &format!("{}/{{{{p}}}}", server.base)),
            &[("X-Who", "{{who}}"), ("X-Id", "{{$uuid}}")],
        ),
        "{{who}}-{{$randomInt}}",
    );
    let id = r.id;
    let mut f = folder("F", vec![Item::Request(r)]);
    f.headers = vec![kv("X-F", "{{who}}")];
    let mut ws = workspace(vec![collection("C", vec![Item::Folder(f)])]);
    let dev = environment("Dev", vec![var("who", "dev"), var("p", "dev")]);
    let prod = environment("Prod", vec![var("who", "prod"), var("p", "prod")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    let fx = Fx::open_on(&ws, engine_with(fixed_source())).await;
    fx.select(dev_id).await;
    let ctx = || SendContext {
        environment: EnvironmentSelection::Id(prod_id),
        overrides: vars(&[("p", "cli")]),
        ..SendContext::default()
    };

    let (_, a, wa) = fx.ok_ctx(id, ctx()).await;
    let view = fx
        .engine
        .send_for_tab("tab", id, ctx(), CancellationToken::new())
        .await
        .unwrap()
        .expect("not cancelled");
    let b = view.sent.clone().expect("sent");
    assert_eq!(shape(&a), shape(&b));
    assert_eq!(wa, view.warnings);
    assert!(a.url.ends_with("/cli"), "{}", a.url);
    assert_eq!(sent_values(&a, "x-who"), ["prod"]);
    assert_eq!(sent_values(&a, "x-f"), ["prod"]);
    assert_eq!(server.last().body_text(), "prod-7");
}

async fn tombstone_tree() -> (Fx, crate::m3::common::Server, sendrook_model::Id) {
    let server = serve_ok();
    let mut r = request("R", "GET", &server.base);
    r.headers = vec![kv_off("accept-language", "")];
    let id = r.id;
    let mut c = collection("C", vec![Item::Request(r)]);
    c.headers = vec![kv("Accept-Language", "vi"), kv("X-Keep", "k")];
    (Fx::open(&workspace(vec![c])).await, server, id)
}

#[tokio::test]
async fn ac10_c_tombstone_matches_names_case_insensitively() {
    let (fx, server, id) = tombstone_tree().await;
    let (_, sent, _) = fx.ok(id).await;
    assert!(
        sent_values(&sent, "accept-language").is_empty(),
        "{:?}",
        sent.headers
    );
    assert!(server.last().header("accept-language").is_none());
    assert_eq!(sent_values(&sent, "x-keep"), ["k"]);
}

#[tokio::test]
async fn ac10_g_user_row_replacing_a_generated_header_keeps_request_origin() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("User-Agent", "mine/1")],
    );
    let id = r.id;
    let fx = Fx::open(&workspace(vec![collection("C", vec![Item::Request(r)])])).await;
    let (_, sent, _) = fx.ok(id).await;
    assert_eq!(sent_values(&sent, "user-agent"), ["mine/1"]);
    let h = sent_header(&sent, "user-agent");
    assert!(
        matches!(h.origin.kind, HeaderOriginKind::Request),
        "{:?}",
        h.origin
    );
    assert_eq!(h.origin.id, Some(id));
    assert_eq!(server.last().header_all("user-agent"), ["mine/1"]);
}
