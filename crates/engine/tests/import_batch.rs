//! Batch import preview over paths and text: sources, items, keys, renames, secret
//! names, replacement of the pending batch, masked HAR example headers.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-07.a | drop_folder_is_three_sources_in_path_order |
//! | AC-07.b | bruno_source_counts_bru_files_collection_and_environment |
//! | AC-07.c | har_item_not_included_by_default_swagger_is |
//! | AC-07.d | unknown_file_is_one_batch_warning_hidden_dirs_ignored |
//! | AC-07.e | unknown_explicit_file_is_source_error |
//! | AC-07.i | lone_bru_file_is_one_bruno_request |
//! | AC-07.j | keys_unique_and_kind_serde_names |
//! | AC-07.k | existing_environment_name_renamed_at_preview |
//! | AC-07.l | secret_names_from_valued_secrets_once |
//! | AC-07.m | pasted_text_is_one_source_without_path |
//! | AC-07.n | new_batch_replaces_the_pending_one |
//! | AC-07.s | har_example_sensitive_header_masked_at_preview |

use crate::import_batch_support;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use import_batch_support::*;
use sendrook_model::{ImportFormat, ImportItemKind, ParentRef};

#[tokio::test]
async fn drop_folder_is_three_sources_in_path_order() {
    let (_tmp, _fx, batch) = drop_batch().await;
    assert_eq!(batch.inputs, 1);
    let names: Vec<&str> = batch.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["auth", "checkout.har", "swagger.json"]);
    let formats: Vec<Option<ImportFormat>> = batch.sources.iter().map(|s| s.format).collect();
    let want = [
        ImportFormat::Bruno,
        ImportFormat::Har,
        ImportFormat::Swagger2,
    ];
    assert_eq!(formats, want.map(Some));
    for s in &batch.sources {
        assert!(Path::new(&s.path).is_absolute(), "{}", s.path);
    }
}

#[tokio::test]
async fn bruno_source_counts_bru_files_collection_and_environment() {
    let (_tmp, _fx, batch) = drop_batch().await;
    let auth = source(&batch, "auth");
    assert_eq!(auth.files, 5);
    let c = item(auth, ImportItemKind::Collection, "Auth");
    assert_eq!((c.folders, c.requests, c.included_default), (1, 2, true));
    let env = item(auth, ImportItemKind::Environment, "Local");
    assert_eq!((env.variables, env.included_default), (2, true));
}

#[tokio::test]
async fn har_item_not_included_by_default_swagger_is() {
    let (_tmp, _fx, batch) = drop_batch().await;
    let har = source(&batch, "checkout.har");
    assert_eq!(har.items.len(), 1);
    let c = item(har, ImportItemKind::Collection, "checkout");
    assert_eq!((c.requests, c.included_default), (3, false));
    let swagger = source(&batch, "swagger.json");
    assert_eq!(swagger.items.len(), 1);
    let p = item(swagger, ImportItemKind::Collection, "Petstore");
    assert_eq!((p.requests, p.included_default), (3, true));
}

#[tokio::test]
async fn unknown_file_is_one_batch_warning_hidden_dirs_ignored() {
    let (_tmp, _fx, batch) = drop_batch().await;
    let skips = skipped(&batch.warnings);
    assert_eq!(skips, pairs(&[("notes.txt", "unknown_format")]));
    let all = format!("{batch:?}");
    assert!(!all.contains(".git"), "{all}");
}

#[tokio::test]
async fn unknown_explicit_file_is_source_error() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop.join("notes.txt"), drop.join("swagger.json")]).await;
    assert_eq!((batch.inputs, batch.sources.len()), (2, 2));
    let bad = &batch.sources[0];
    let code = bad.error.as_ref().map(|e| e.code.as_str());
    assert_eq!(code, Some("import.unknown_format"));
    assert_eq!(bad.format, None);
    assert!(bad.items.is_empty());
    let ok = &batch.sources[1];
    assert_eq!(ok.format, Some(ImportFormat::Swagger2));
    assert!(ok.error.is_none());
}

#[tokio::test]
async fn lone_bru_file_is_one_bruno_request() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("login.bru");
    fs::write(&file, LOGIN_BRU).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[file]).await;
    assert_eq!(batch.sources.len(), 1);
    let s = &batch.sources[0];
    assert_eq!(s.format, Some(ImportFormat::Bruno));
    assert_eq!(s.items.iter().map(|i| i.requests).sum::<u32>(), 1);
}

#[tokio::test]
async fn keys_unique_and_kind_serde_names() {
    let (_tmp, _fx, batch) = drop_batch().await;
    let keys = all_keys(&batch);
    let unique: BTreeSet<&String> = keys.iter().collect();
    assert_eq!(unique.len(), keys.len(), "{keys:?}");
    let name = |k: ImportItemKind| serde_json::to_string(&k).unwrap();
    assert_eq!(name(ImportItemKind::Collection), r#""collection""#);
    assert_eq!(name(ImportItemKind::Environment), r#""environment""#);
    assert_eq!(name(ImportItemKind::Globals), r#""globals""#);
}

#[tokio::test]
async fn existing_environment_name_renamed_at_preview() {
    let (_tmp, drop) = drop_dir();
    let ws = ws_env(vec![], environment("Local", vec![var("a", "1")]));
    let fx = open(&ws, opts(&store())).await;
    let batch = preview(&fx, &[drop]).await;
    let auth = source(&batch, "auth");
    let env = item(auth, ImportItemKind::Environment, "Local");
    assert_eq!(env.rename.as_deref(), Some("Local (2)"));
    let renamed = with_code(&auth.warnings, "import.env_renamed");
    assert_eq!(renamed.len(), 1, "{:?}", auth.warnings);
}

#[tokio::test]
async fn secret_names_from_valued_secrets_once() {
    let (tmp, drop) = drop_dir();
    let a = tmp.path().join("a.postman_environment.json");
    let b = tmp.path().join("b.postman_environment.json");
    fs::write(&a, postman_env()).unwrap();
    fs::write(&b, postman_env()).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    assert_eq!(preview(&fx, &[a, b]).await.secret_names, ["token"]);
    let bruno = preview(&fx, &[drop.join("auth")]).await;
    assert!(bruno.secret_names.is_empty(), "{:?}", bruno.secret_names);
}

#[tokio::test]
async fn pasted_text_is_one_source_without_path() {
    let shop = "crates/import/tests/acceptance_m4/fixtures/shop.postman_collection.json";
    let text = fs::read_to_string(repo_root().join(shop)).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = fx.engine.import_preview_text(text).await.unwrap();
    assert_eq!((batch.inputs, batch.sources.len()), (1, 1));
    assert_eq!(batch.sources[0].path, "");
    let format = batch.sources[0].format;
    assert_eq!(format, Some(ImportFormat::PostmanCollection));
}

#[tokio::test]
async fn new_batch_replaces_the_pending_one() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    preview(&fx, &[drop.join("checkout.har")]).await;
    let rev = fx.revision().await;
    let r = fx
        .engine
        .import_commit(old.id, ParentRef::Workspace, all_keys(&old), rev)
        .await;
    assert_eq!(err_code(r), "import.preview_expired");
}

#[tokio::test]
async fn har_example_sensitive_header_masked_at_preview() {
    let (_tmp, fx, batch) = drop_batch().await;
    let har = source(&batch, "checkout.har");
    let masked = with_code(&har.warnings, "import.credential_masked");
    assert_eq!(masked.len(), 1, "{:?}", har.warnings);
    let arg = |k: &str| masked[0].args.get(k).map(String::as_str);
    let location = "checkout / api.shop.test / GET /cart / 200 OK";
    assert_eq!(arg("location"), Some(location));
    assert_eq!(arg("header"), Some("Set-Cookie"));
    commit(&fx, &batch, all_keys(&batch)).await;
    let leaked = grep_tree(fx.root(), "n3wsess");
    assert!(leaked.is_empty(), "{leaked:?}");
    let masked_example = files_with(fx.root(), ".example.yaml").iter().any(|p| {
        let yaml = text(&fx.path(p));
        yaml.contains("Set-Cookie") && yaml.contains("***")
    });
    assert!(masked_example, "no example keeps Set-Cookie: ***");
}
