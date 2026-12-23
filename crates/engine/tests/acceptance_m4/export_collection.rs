//! AC-12.d, g, h, i: `export_items` / `export_items_to` — literal credentials masked,
//! a folder as its own collection, atomic write with a stable error, example bodies over
//! 1 MiB skipped with a warning.

use std::fs;

use sendrook_model::{ExportFormat, Item, ParentRef};
use serde_json::{Value, json};

use crate::m4::common::*;

async fn shop() -> (Fx, std::sync::Arc<sendrook_storage::MemoryStore>) {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    import(&fx, SHOP, ParentRef::Workspace).await;
    (fx, store)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn names(items: &Value) -> Vec<&str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn ac12_d_literal_header_masked_in_saved_file() {
    let r = with_headers(
        request("Me", "GET", "https://x.test/me"),
        &[("Authorization", "Bearer abc123")],
    );
    let fx = Fx::open(&workspace(vec![collection("Api", vec![Item::Request(r)])])).await;
    let api = id_of(&fx, "Api").await;
    let exported = fx
        .engine
        .export_items(api, ExportFormat::Postman)
        .await
        .unwrap();
    assert!(!exported.text.contains("abc123"), "{}", exported.text);
    assert!(exported.text.contains("***"), "{}", exported.text);
    assert!(
        exported
            .warnings
            .iter()
            .any(|w| w.code == "export.credential_masked"),
        "{:?}",
        exported.warnings
    );

    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("api.json");
    fx.engine
        .export_items_to(api, ExportFormat::Postman, path.clone())
        .await
        .unwrap();
    assert!(!text(&path).contains("abc123"));
}

#[tokio::test]
async fn ac12_g_folder_exported_as_collection_of_its_children() {
    let (fx, _store) = shop().await;
    let orders = id_of(&fx, "Orders").await;
    let v = parse(
        &fx.engine
            .export_items(orders, ExportFormat::Postman)
            .await
            .unwrap()
            .text,
    );
    assert_eq!(v["info"]["name"], "Orders");
    assert_eq!(
        names(&v["item"]),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );
}

#[tokio::test]
async fn ac12_h_atomic_write_and_stable_errors() {
    let (fx, _store) = shop().await;
    let shop_id = id_of(&fx, "Shop API").await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.postman_collection.json");

    let saved = fx
        .engine
        .export_items_to(shop_id, ExportFormat::Postman, path.clone())
        .await
        .unwrap();
    assert!(
        std::path::Path::new(&saved.path).is_absolute(),
        "{}",
        saved.path
    );
    assert_eq!(
        dunce::canonicalize(&saved.path).unwrap(),
        dunce::canonicalize(&path).unwrap()
    );
    assert_eq!(saved.bytes, fs::metadata(&path).unwrap().len());
    let exported = fx
        .engine
        .export_items(shop_id, ExportFormat::Postman)
        .await
        .unwrap();
    assert_eq!(text(&path), exported.text);
    let left: Vec<String> = fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        left,
        ["shop.postman_collection.json"],
        "temp file left behind"
    );

    let list = id_of(&fx, "List orders").await;
    assert_eq!(
        err_code(
            fx.engine
                .export_items_to(list, ExportFormat::Postman, out.path().join("r.json"))
                .await
        ),
        "export.not_a_container"
    );

    let blocker = out.path().join("blocker");
    fs::write(&blocker, "file").unwrap();
    let e = err_of(
        fx.engine
            .export_items_to(shop_id, ExportFormat::Postman, blocker.join("x.json"))
            .await,
    );
    assert_eq!(e.code(), "export.write");
    assert!(e.args().contains_key("path"), "{:?}", e.args());
}

#[tokio::test]
async fn ac12_i_example_body_over_1_mib_skipped_with_warning() {
    let huge = "x".repeat(1024 * 1024 + 10);
    let doc = json!({
        "info": {
            "name": "Big",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "R",
            "request": {"method": "GET", "url": {"raw": "https://x.test/r"}},
            "response": [
                {"name": "Huge", "code": 200, "status": "OK", "body": huge},
                {"name": "Small", "code": 200, "status": "OK", "body": "ok"}
            ]
        }]
    });
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("big.postman_collection.json");
    fs::write(&file, doc.to_string()).unwrap();

    let store = store();
    let (fx, _ws) = empty(&store).await;
    let batch = preview(&fx, file).await;
    assert_eq!(batch.sources[0].examples, 2);
    fx.engine
        .import_commit(
            batch.id,
            ParentRef::Workspace,
            keys(&batch),
            fx.revision().await,
        )
        .await
        .unwrap();

    let big = id_of(&fx, "Big").await;
    let exported = fx
        .engine
        .export_items(big, ExportFormat::Postman)
        .await
        .unwrap();
    let v = parse(&exported.text);
    let responses = v["item"][0]["response"].as_array().expect("response[]");
    let by_name = |n: &str| {
        responses
            .iter()
            .find(|r| r["name"] == n)
            .unwrap_or_else(|| panic!("no example {n}"))
    };
    let huge_body = by_name("Huge").get("body");
    assert!(
        huge_body.is_none_or(Value::is_null),
        "body over 1 MiB exported"
    );
    assert_eq!(by_name("Small")["body"], "ok");
    let skipped: Vec<_> = exported
        .warnings
        .iter()
        .filter(|w| w.code == "export.example_body_skipped")
        .collect();
    assert_eq!(skipped.len(), 1, "{:?}", exported.warnings);
    assert!(skipped[0].args.contains_key("location"), "{:?}", skipped[0]);
}
