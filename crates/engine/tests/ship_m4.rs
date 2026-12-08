//! Ship-time gap tests for M4 clauses the phase suites assert only loosely.

#[path = "acceptance_m3/common.rs"]
mod common;

use common::{Fx, collection, request, workspace};
use sendrook_import::curl;
use sendrook_model::{ExportFormat, Item};

/// AC-05.e: `--limit-rate 1k` → `import.curl_unsupported_option {option: "--limit-rate",
/// position}` where `position` points at the option in the command; the request is still made.
#[test]
fn ac05_e_unsupported_option_position_points_at_the_option() {
    for input in [
        "curl --limit-rate 1k https://x.test",
        "curl -X GET https://x.test --limit-rate 1k",
    ] {
        let (req, warnings) = curl::parse_request(input).expect("request still made");
        assert_eq!(req.url, "https://x.test");
        let w = warnings
            .iter()
            .find(|w| w.code == "import.curl_unsupported_option")
            .unwrap_or_else(|| panic!("no warning in {warnings:?}"));
        assert_eq!(
            w.args.get("option").map(String::as_str),
            Some("--limit-rate")
        );
        let pos: usize = w.args["position"].parse().expect("numeric position");
        assert!(
            input[pos..].starts_with("--limit-rate"),
            "position {pos} does not point at the option in {input:?}"
        );
    }
}

/// AC-12.h: `export_items_to(id, Postman, path)` → `ExportSaved {path, bytes: <file size>}`;
/// names outside ASCII make the byte size differ from the character count.
#[tokio::test]
async fn ac12_h_saved_bytes_is_file_size_for_non_ascii_names() {
    let r = request("Đơn hàng — 注文", "GET", "https://x.test/đơn");
    let c = collection("Cửa hàng", vec![Item::Request(r)]);
    let id = c.id;
    let fx = Fx::open(&workspace(vec![c])).await;
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("shop.json");
    let saved = fx
        .engine
        .export_items_to(id, ExportFormat::Postman, path.clone())
        .await
        .unwrap();
    assert_eq!(saved.bytes, std::fs::metadata(&path).unwrap().len());
}
