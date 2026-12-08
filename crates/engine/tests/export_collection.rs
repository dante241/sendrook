//! T14: collections and folders exported through the engine (`export_items`,
//! `export_items_to`) — AC-12.d, g, h, i.

#[path = "acceptance_m3/common.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{
    Fx, Reply, collection, err_code, err_of, folder, request, serve, with_headers, workspace,
};
use sendrook_engine::CancellationToken;
use sendrook_model::{ExportFormat, Id, Item, ResponseRef};
use serde_json::Value;

const HUGE: usize = 1024 * 1024 + 10;

struct Shop {
    fx: Fx,
    shop: Id,
    orders: Id,
    login: Id,
}

/// "Shop API": `Auth/Login`, `Orders/List orders` (literal `Authorization` header) and
/// `Orders/Create order` with examples `Created` (201, `{"id":1}`) and `Huge` (body
/// over 1 MiB), each saved with `example_save` from a response of a local server.
async fn shop() -> Shop {
    let calls = Arc::new(AtomicUsize::new(0));
    let server = serve(move |_| {
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::new(201, r#"{"id":1}"#)
        } else {
            Reply::new(200, "x".repeat(HUGE))
        }
    });
    let login = request("Login", "POST", "https://x.test/login");
    let list = with_headers(
        request("List orders", "GET", "https://x.test/orders"),
        &[("Authorization", "Bearer abc123")],
    );
    let create = request("Create order", "POST", &format!("{}/orders", server.base));
    let (login_id, create_id) = (login.id, create.id);
    let orders = folder("Orders", vec![Item::Request(list), Item::Request(create)]);
    let orders_id = orders.id;
    let shop = collection(
        "Shop API",
        vec![
            Item::Folder(folder("Auth", vec![Item::Request(login)])),
            Item::Folder(orders),
        ],
    );
    let shop_id = shop.id;
    let fx = Fx::open(&workspace(vec![shop])).await;
    for name in ["Created", "Huge"] {
        let view = fx
            .engine
            .send_for_tab(
                name,
                create_id,
                Default::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("not cancelled");
        fx.engine
            .example_save(
                create_id,
                ResponseRef::Snapshot {
                    id: view.snapshot_id,
                },
                name.into(),
                false,
            )
            .await
            .unwrap();
    }
    Shop {
        fx,
        shop: shop_id,
        orders: orders_id,
        login: login_id,
    }
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("export is not JSON: {e}\n{text}"))
}

fn item<'a>(list: &'a Value, name: &str) -> &'a Value {
    list.as_array()
        .unwrap_or_else(|| panic!("not an item array: {list}"))
        .iter()
        .find(|i| i["name"] == name)
        .unwrap_or_else(|| panic!("no item {name} in {list}"))
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap_or_else(|| panic!("not an item array: {list}"))
        .iter()
        .map(|i| i["name"].as_str().unwrap_or_default())
        .collect()
}

fn dir_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn has_code(warnings: &[sendrook_model::Diagnostic], code: &str) -> bool {
    warnings.iter().any(|w| w.code == code)
}

// ---------- AC-12.d ----------

#[tokio::test]
async fn ac_12_d_literal_sensitive_header_masked_in_export() {
    let s = shop().await;
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    assert!(!exported.text.contains("abc123"), "{}", exported.text);
    let v = json(&exported.text);
    let headers = &item(&item(&v["item"], "Orders")["item"], "List orders")["request"]["header"];
    let auth = headers
        .as_array()
        .and_then(|h| h.iter().find(|h| h["key"] == "Authorization"))
        .unwrap_or_else(|| panic!("no Authorization header in {headers}"));
    assert!(
        auth["value"].as_str().is_some_and(|v| v.contains("***")),
        "{auth}"
    );
}

#[tokio::test]
async fn ac_12_d_masked_header_warns_credential_masked() {
    let s = shop().await;
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    assert!(
        has_code(&exported.warnings, "export.credential_masked"),
        "{:?}",
        exported.warnings
    );
}

#[tokio::test]
async fn ac_12_d_literal_header_masked_in_written_file() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.json");
    s.fx.engine
        .export_items_to(s.shop, ExportFormat::Postman, path.clone())
        .await
        .unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("abc123"), "{text}");
}

// ---------- AC-12.g ----------

#[tokio::test]
async fn ac_12_g_folder_exported_as_collection_named_after_it() {
    let s = shop().await;
    let v = json(
        &s.fx
            .engine
            .export_items(s.orders, ExportFormat::Postman)
            .await
            .unwrap()
            .text,
    );
    assert_eq!(v["info"]["name"], "Orders");
}

#[tokio::test]
async fn ac_12_g_folder_export_holds_exactly_its_requests() {
    let s = shop().await;
    let v = json(
        &s.fx
            .engine
            .export_items(s.orders, ExportFormat::Postman)
            .await
            .unwrap()
            .text,
    );
    assert_eq!(names(&v["item"]), ["List orders", "Create order"]);
}

// ---------- AC-12.h ----------

#[tokio::test]
async fn ac_12_h_saved_path_is_absolute_written_file() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.postman_collection.json");
    let saved =
        s.fx.engine
            .export_items_to(s.shop, ExportFormat::Postman, path.clone())
            .await
            .unwrap();
    assert!(Path::new(&saved.path).is_absolute(), "{}", saved.path);
    assert_eq!(
        fs::canonicalize(&saved.path).unwrap(),
        fs::canonicalize(&path).unwrap()
    );
}

#[tokio::test]
async fn ac_12_h_saved_bytes_is_file_size() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.json");
    let saved =
        s.fx.engine
            .export_items_to(s.shop, ExportFormat::Postman, path.clone())
            .await
            .unwrap();
    assert_eq!(saved.bytes, fs::metadata(&path).unwrap().len());
}

#[tokio::test]
async fn ac_12_h_written_file_is_the_export() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.json");
    s.fx.engine
        .export_items_to(s.shop, ExportFormat::Postman, path.clone())
        .await
        .unwrap();
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), exported.text);
}

#[tokio::test]
async fn ac_12_h_saved_warnings_are_the_export_warnings() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let saved =
        s.fx.engine
            .export_items_to(s.shop, ExportFormat::Postman, out.path().join("shop.json"))
            .await
            .unwrap();
    assert!(
        has_code(&saved.warnings, "export.credential_masked"),
        "{:?}",
        saved.warnings
    );
}

#[tokio::test]
async fn ac_12_h_atomic_write_leaves_no_temp_file() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    s.fx.engine
        .export_items_to(s.shop, ExportFormat::Postman, out.path().join("shop.json"))
        .await
        .unwrap();
    assert_eq!(dir_names(out.path()), ["shop.json"]);
}

#[tokio::test]
async fn ac_12_h_request_id_is_not_a_container_for_export_items_to() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("login.json");
    assert_eq!(
        err_code(
            s.fx.engine
                .export_items_to(s.login, ExportFormat::Postman, path.clone())
                .await
        ),
        "export.not_a_container"
    );
    assert!(!path.exists(), "nothing written for a request id");
}

#[tokio::test]
async fn ac_12_h_request_id_is_not_a_container_for_export_items() {
    let s = shop().await;
    assert_eq!(
        err_code(
            s.fx.engine
                .export_items(s.login, ExportFormat::Postman)
                .await
        ),
        "export.not_a_container"
    );
}

#[tokio::test]
async fn ac_12_h_unwritable_destination_is_export_write_with_path() {
    let s = shop().await;
    let out = tempfile::tempdir().unwrap();
    let blocker = out.path().join("blocker");
    fs::write(&blocker, "a file, not a directory").unwrap();
    let e = err_of(
        s.fx.engine
            .export_items_to(s.shop, ExportFormat::Postman, blocker.join("shop.json"))
            .await,
    );
    assert_eq!(e.code(), "export.write");
    assert!(
        e.args().get("path").is_some_and(|p| !p.is_empty()),
        "{:?}",
        e.args()
    );
    assert_eq!(dir_names(out.path()), ["blocker"]);
}

// ---------- AC-12.i ----------

fn responses(v: &Value) -> BTreeMap<String, Value> {
    item(&item(&v["item"], "Orders")["item"], "Create order")["response"]
        .as_array()
        .unwrap_or_else(|| panic!("no response[] in {v}"))
        .iter()
        .map(|r| (r["name"].as_str().unwrap_or_default().to_owned(), r.clone()))
        .collect()
}

#[tokio::test]
async fn ac_12_i_example_body_over_1_mib_left_out() {
    let s = shop().await;
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    let responses = responses(&json(&exported.text));
    let huge = responses
        .get("Huge")
        .unwrap_or_else(|| panic!("no Huge in {responses:?}"));
    assert!(huge.get("body").is_none(), "huge body exported");
}

#[tokio::test]
async fn ac_12_i_skipped_body_warns_with_location() {
    let s = shop().await;
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    assert!(
        exported
            .warnings
            .iter()
            .any(|w| w.code == "export.example_body_skipped"
                && w.args.get("location").is_some_and(|l| !l.is_empty())),
        "{:?}",
        exported.warnings
    );
}

#[tokio::test]
async fn ac_12_i_other_example_keeps_body() {
    let s = shop().await;
    let exported =
        s.fx.engine
            .export_items(s.shop, ExportFormat::Postman)
            .await
            .unwrap();
    let responses = responses(&json(&exported.text));
    let created = responses
        .get("Created")
        .unwrap_or_else(|| panic!("no Created in {responses:?}"));
    assert_eq!(created["body"], r#"{"id":1}"#);
}
