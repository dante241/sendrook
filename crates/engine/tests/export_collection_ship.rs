//! T23 (AC-12.d / AR-83, AC-12.i) through the engine: examples are masked,
//! `export.credential_masked` only names headers that are in the output, and a
//! missing example body warns.

#[path = "acceptance_m3/common.rs"]
mod common;

use common::{Fx, collection, folder, kv, request, save_workspace, workspace, write_file};
use sendrook_model::{
    Collection, Example, ExampleBody, ExampleResponse, ExportFormat, Exported, Extra, HttpVersion,
    Id, Item,
};
use serde_json::json;

async fn open(ws: &sendrook_model::Workspace, files: &[(&str, &str)]) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), ws);
    for (rel, text) in files {
        write_file(&dir.path().join(rel), text.as_bytes());
    }
    let engine = common::engine();
    engine.open_workspace(dir.path()).await.unwrap();
    Fx { dir, engine }
}

async fn export(fx: &Fx, id: Id) -> Exported {
    fx.engine
        .export_items(id, ExportFormat::Postman)
        .await
        .unwrap()
}

fn example(request_id: Id, name: &str, body_path: &str, extra: Extra) -> Example {
    Example {
        id: Id::new(),
        request_id,
        name: name.into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "sid=s3cr3t".into()),
            ],
            body: ExampleBody::File {
                path: body_path.into(),
            },
            extra: Extra::new(),
        },
        extra,
    }
}

/// `Shop` / `Things` / `Get thing` with one example `Ok` whose `originalRequest`
/// carries `Authorization: Bearer abc123` and whose response sets `sid=s3cr3t`.
async fn shop_with_example(body_written: bool) -> (Fx, Id) {
    let r = request("Get thing", "GET", "https://x.test/thing");
    let rid = r.id;
    let shop = collection(
        "Shop",
        vec![Item::Folder(folder("Things", vec![Item::Request(r)]))],
    );
    let sid = shop.id;
    let mut extra = Extra::new();
    extra.insert(
        "originalRequest".into(),
        json!({
            "method": "GET",
            "header": [{"key": "Authorization", "value": "Bearer abc123"}],
            "url": {"raw": "https://x.test/thing"}
        }),
    );
    let e = example(rid, "Ok", "examples/ok.json", extra);
    let mut ws = workspace(vec![shop]);
    ws.examples.insert(e.id, e);
    let files: &[(&str, &str)] = if body_written {
        &[("examples/ok.json", r#"{"ok":true}"#)]
    } else {
        &[]
    };
    (open(&ws, files).await, sid)
}

// ---- AC-12.d / AR-83 ----

#[tokio::test]
async fn example_original_request_authorization_not_exported() {
    let (fx, shop) = shop_with_example(true).await;
    let out = export(&fx, shop).await;
    assert!(!out.text.contains("abc123"), "{}", out.text);
}

#[tokio::test]
async fn example_response_set_cookie_not_exported() {
    let (fx, shop) = shop_with_example(true).await;
    let out = export(&fx, shop).await;
    assert!(!out.text.contains("s3cr3t"), "{}", out.text);
}

fn masked(out: &Exported) -> bool {
    out.warnings
        .iter()
        .any(|w| w.code == "export.credential_masked")
}

async fn export_with_header_on(set: impl FnOnce(&mut Collection)) -> Exported {
    let mut shop = collection(
        "Shop",
        vec![Item::Folder(folder(
            "Things",
            vec![Item::Request(request(
                "Get thing",
                "GET",
                "https://x.test/thing",
            ))],
        ))],
    );
    set(&mut shop);
    let id = shop.id;
    let fx = open(&workspace(vec![shop]), &[]).await;
    export(&fx, id).await
}

#[tokio::test]
async fn collection_header_credential_masked_only_if_written() {
    let out = export_with_header_on(|c| {
        c.headers = vec![kv("Authorization", "Bearer abc123")];
    })
    .await;
    assert!(!out.text.contains("abc123"), "{}", out.text);
    assert!(
        !masked(&out) || out.text.contains("Authorization"),
        "credential_masked for a header not in the output: {:?}\n{}",
        out.warnings,
        out.text
    );
}

#[tokio::test]
async fn folder_header_credential_masked_only_if_written() {
    let out = export_with_header_on(|c| {
        if let Item::Folder(f) = &mut c.items[0] {
            f.headers = vec![kv("Authorization", "Bearer abc123")];
        }
    })
    .await;
    assert!(!out.text.contains("abc123"), "{}", out.text);
    assert!(
        !masked(&out) || out.text.contains("Authorization"),
        "credential_masked for a header not in the output: {:?}\n{}",
        out.warnings,
        out.text
    );
}

// ---- AC-12.i ----

#[tokio::test]
async fn missing_example_body_warns_example_body_skipped_with_location() {
    let (fx, shop) = shop_with_example(false).await;
    let out = export(&fx, shop).await;
    assert!(
        out.warnings
            .iter()
            .any(|w| w.code == "export.example_body_skipped"
                && w.args.get("location").is_some_and(|l| !l.is_empty())),
        "{:?}",
        out.warnings
    );
}

// ---- New warning codes registered (AR-120) ----

#[tokio::test]
async fn warning_codes_of_these_exports_are_registered() {
    let (fx, shop) = shop_with_example(false).await;
    let mut warnings = export(&fx, shop).await.warnings;
    let (fx, shop) = shop_with_example(true).await;
    warnings.extend(export(&fx, shop).await.warnings);
    assert!(
        !warnings.is_empty(),
        "expected a warning for the missing body"
    );
    let unregistered: Vec<&str> = warnings
        .iter()
        .map(|w| w.code.as_str())
        .filter(|c| !sendrook_engine::WARNING_CODES.contains(c))
        .collect();
    assert!(
        unregistered.is_empty(),
        "WARNING_CODES lacks {unregistered:?}"
    );
}
