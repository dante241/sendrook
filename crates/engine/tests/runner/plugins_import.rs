//! Importer plugins (M11B).
//! When `sendrook_import::detect` cannot read an import, the importers of enabled
//! plugins whose extensions fit the file name (every importer for pasted text) are
//! asked; the highest score above 0 parses it (a tie goes to the smaller plugin id),
//! and nobody above 0 keeps the original detect error. Applies to `import_preview`,
//! `import_preview_text` and each file of `import_preview_paths`.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-28.a | `ac28_a_thunder_reads_what_detect_cannot` |
//! | AC-28.a | `ac28_a_each_file_of_preview_paths_asks_the_importer` |
//! | AC-28.b | `ac28_b_valid_postman_stays_postman_without_plugin` |
//! | AC-28.c | `ac28_c_yaml_keeps_the_original_detect_error` |
//! | AC-28.c | `ac28_c_pasted_text_asks_every_importer` |
//! | AC-28.d | `ac28_d_disabled_importer_keeps_the_original_error` |
//! | AC-28.d | `ac28_d_wrongly_typed_parse_output_is_plugin_abi` |
//! | AC-28.d | `ac28_d_non_utf8_or_oversized_bytes_keep_the_original_error` |
//! | D23     | `d23_tie_goes_to_the_smaller_plugin_id` |

use std::collections::BTreeMap;
use std::fs;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{ImportBatch, ImportFormat, ImportSource, PluginRef};
use serde_json::json;

use crate::plugins_support::{ALL, W, workspace_w};

/// The bytes only the `import_const` importer (`thunder`) claims.
const TC: &[u8] = b"{\"tc\":1}";

/// Code and args of the error an import preview came to: the error of the call or
/// of its only source; panics when it read a format.
type Coded = (String, BTreeMap<String, String>);

fn error_of(r: Result<ImportBatch, EngineError>) -> Coded {
    let batch = match r {
        Err(e) => return (e.code().to_owned(), e.args()),
        Ok(b) => b,
    };
    let source = &batch.sources[0];
    match &source.error {
        Some(e) => (e.code.clone(), e.detail.clone()),
        None => panic!("preview unexpectedly read a format: {source:?}"),
    }
}

/// The only source of a preview that must succeed.
fn source_of(r: Result<ImportBatch, EngineError>) -> ImportSource {
    let mut batch = r.unwrap_or_else(|e| panic!("preview failed: {} {:?}", e.code(), e.args()));
    assert_eq!(batch.sources.len(), 1, "{:?}", batch.sources);
    batch.sources.remove(0)
}

async fn preview(engine: &Engine, bytes: &[u8], name: &str) -> Result<ImportBatch, EngineError> {
    engine.import_preview(bytes.to_vec(), name.into()).await
}

fn thunder() -> PluginRef {
    PluginRef {
        id: "thunder".into(),
        label: "Thunder Client".into(),
    }
}

/// AC-28.a: `format "plugin"`, `plugin {id:"thunder", label:"Thunder Client"}`, one
/// collection item `Thunder` with 1 request (`Ping`).
fn assert_read_by_thunder(source: &ImportSource) {
    assert_eq!(source.error, None, "{source:?}");
    assert_eq!(source.format, Some(ImportFormat::Plugin), "{source:?}");
    assert_eq!(source.plugin, Some(thunder()), "{source:?}");
    assert_eq!(source.items.len(), 1, "{:?}", source.items);
    assert_eq!(source.items[0].name, "Thunder");
    assert_eq!(source.items[0].requests, 1);
}

/// W with `import_const` (plugin `thunder`) installed and approved, `__PARSE__` = `vars`.
async fn w_thunder(vars: &[(&str, &str)]) -> W {
    let w = workspace_w().await;
    w.m.install("import_const", "import_const", vars).await;
    w
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_a_thunder_reads_what_detect_cannot() {
    let w = w_thunder(&[]).await;
    let source = source_of(preview(w.engine(), TC, "x.json").await);
    assert_read_by_thunder(&source);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_a_each_file_of_preview_paths_asks_the_importer() {
    let w = w_thunder(&[]).await;
    let path = w.m.base.join("in/x.json");
    fs::write(&path, TC).unwrap();
    let source = source_of(w.engine().import_preview_paths(vec![path]).await);
    assert_read_by_thunder(&source);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_b_valid_postman_stays_postman_without_plugin() {
    let w = w_thunder(&[]).await;
    let postman = json!({
        "info": {
            "name": "P",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": []
    })
    .to_string();
    let source = source_of(preview(w.engine(), postman.as_bytes(), "x.json").await);
    assert_eq!(source.format, Some(ImportFormat::PostmanCollection));
    assert_eq!(source.plugin, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_c_yaml_keeps_the_original_detect_error() {
    let w = workspace_w().await;
    let before = error_of(preview(w.engine(), TC, "x.yaml").await);
    w.m.install("import_const", "import_const", &[]).await;
    let after = error_of(preview(w.engine(), TC, "x.yaml").await);
    assert_eq!(after.0, before.0, "{after:?} vs {before:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_c_pasted_text_asks_every_importer() {
    let w = w_thunder(&[]).await;
    let text = String::from_utf8(TC.to_vec()).unwrap();
    let source = source_of(w.engine().import_preview_text(text).await);
    assert_eq!(source.format, Some(ImportFormat::Plugin), "{source:?}");
    assert_eq!(source.plugin, Some(thunder()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_d_disabled_importer_keeps_the_original_error() {
    let w = workspace_w().await;
    let before = error_of(preview(w.engine(), TC, "x.json").await);
    w.m.install("import_const", "import_const", &[]).await;
    w.engine()
        .plugin_set_enabled("thunder", false)
        .await
        .unwrap();
    let after = error_of(preview(w.engine(), TC, "x.json").await);
    assert_eq!(after.0, before.0, "{after:?} vs {before:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_d_wrongly_typed_parse_output_is_plugin_abi() {
    let w = w_thunder(&[("__PARSE__", r#"{"collections":7}"#)]).await;
    let (code, args) = error_of(preview(w.engine(), TC, "x.json").await);
    assert_eq!(code, "plugin.abi", "{args:?}");
    assert_eq!(args.get("plugin").map(String::as_str), Some("thunder"));
    assert!(args.contains_key("reason"), "{args:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac28_d_non_utf8_or_oversized_bytes_keep_the_original_error() {
    let w = workspace_w().await;
    let latin1: &[u8] = b"{\"tc\":\"\xe9\"}";
    let mut big = TC.to_vec();
    big.resize(8_388_609, b' ');
    let before_latin1 = error_of(preview(w.engine(), latin1, "x.json").await);
    let before_big = error_of(preview(w.engine(), &big, "x.json").await);
    w.m.install("import_const", "import_const", &[]).await;
    let after_latin1 = error_of(preview(w.engine(), latin1, "x.json").await);
    let after_big = error_of(preview(w.engine(), &big, "x.json").await);
    assert_eq!(after_latin1.0, before_latin1.0, "{after_latin1:?}");
    assert_eq!(after_big.0, before_big.0, "{after_big:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn d23_tie_goes_to_the_smaller_plugin_id() {
    let w = w_thunder(&[]).await;
    // Same module (score 80 for every file), manifest id `alpha` < `thunder`.
    let manifest = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "alpha",
        "name": "Alpha Importer",
        "version": "1.0.0",
        "provides": {"importers": [{"label": "Alpha", "extensions": [".json"]}]},
        "permissions": {}
    });
    let dir = w.m.folder("alpha", &manifest, "import_const", &[]);
    let info = w.engine().plugin_install(dir, false).await.unwrap();
    w.engine()
        .plugin_approve(&info.manifest.id, ALL)
        .await
        .unwrap();
    let source = source_of(preview(w.engine(), TC, "x.json").await);
    assert_eq!(source.format, Some(ImportFormat::Plugin), "{source:?}");
    assert_eq!(
        source.plugin,
        Some(PluginRef {
            id: "alpha".into(),
            label: "Alpha".into(),
        })
    );
}
