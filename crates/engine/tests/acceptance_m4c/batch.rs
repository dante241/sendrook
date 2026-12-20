//! AC-07 (sources, items, keys, renames, secret names, text preview, replacement,
//! masked HAR example headers): `import_preview_paths` / `import_preview_text`.

use std::collections::BTreeSet;
use std::fs;

use sendrook_model::{ImportFormat, ImportItemKind, ParentRef};

use crate::m4c::common::*;

#[tokio::test]
async fn ac07_a_drop_folder_is_three_sources_in_path_order() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, std::slice::from_ref(&drop)).await;
    assert_eq!(batch.inputs, 1);
    let names: Vec<&str> = batch.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["auth", "checkout.har", "swagger.json"]);
    let formats: Vec<Option<ImportFormat>> = batch.sources.iter().map(|s| s.format).collect();
    assert_eq!(
        formats,
        [
            Some(ImportFormat::Bruno),
            Some(ImportFormat::Har),
            Some(ImportFormat::Swagger2)
        ]
    );
    for s in &batch.sources {
        assert!(std::path::Path::new(&s.path).is_absolute(), "{}", s.path);
        assert!(s.error.is_none(), "{:?}", s.error);
    }
}

#[tokio::test]
async fn ac07_b_bruno_source_counts_bru_files_collection_and_environment() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let auth = source(&batch, "auth");
    assert_eq!(auth.files, 5);
    let c = item(auth, ImportItemKind::Collection, "Auth");
    assert_eq!((c.folders, c.requests, c.included_default), (1, 2, true));
    let env = item(auth, ImportItemKind::Environment, "Local");
    assert_eq!((env.variables, env.included_default), (2, true));
}

#[tokio::test]
async fn ac07_c_har_item_not_included_by_default_swagger_is() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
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
async fn ac07_d_unknown_file_is_one_batch_warning_hidden_dirs_ignored() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    assert_eq!(
        skipped(&batch.warnings),
        [("notes.txt".to_string(), "unknown_format".to_string())]
    );
    let all = format!("{batch:?}");
    assert!(!all.contains(".git"), "{all}");
}

#[tokio::test]
async fn ac07_e_unknown_explicit_file_is_source_error() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop.join("notes.txt"), drop.join("swagger.json")]).await;
    assert_eq!(batch.inputs, 2);
    assert_eq!(batch.sources.len(), 2);
    let bad = &batch.sources[0];
    assert_eq!(
        bad.error.as_ref().map(|e| e.code.as_str()),
        Some("import.unknown_format")
    );
    assert_eq!(bad.format, None);
    assert!(bad.items.is_empty());
    let ok = &batch.sources[1];
    assert_eq!(ok.format, Some(ImportFormat::Swagger2));
    assert!(ok.error.is_none());
}

#[tokio::test]
async fn ac07_i_lone_bru_file_is_one_bruno_request() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("login.bru");
    fs::write(&file, LOGIN_BRU).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[file]).await;
    assert_eq!(batch.sources.len(), 1);
    let s = &batch.sources[0];
    assert_eq!(s.format, Some(ImportFormat::Bruno));
    assert_eq!(s.files, 1);
    let requests: u32 = s.items.iter().map(|i| i.requests).sum();
    assert_eq!(requests, 1);
}

#[tokio::test]
async fn ac07_j_keys_unique_and_kind_serde_names() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let keys = all_keys(&batch);
    let unique: BTreeSet<&String> = keys.iter().collect();
    assert_eq!(unique.len(), keys.len(), "{keys:?}");
    let name = |k: ImportItemKind| serde_json::to_string(&k).unwrap();
    assert_eq!(name(ImportItemKind::Collection), r#""collection""#);
    assert_eq!(name(ImportItemKind::Environment), r#""environment""#);
    assert_eq!(name(ImportItemKind::Globals), r#""globals""#);
}

#[tokio::test]
async fn ac07_k_existing_environment_name_renamed_at_preview() {
    let (_tmp, drop) = drop_dir();
    let store = store();
    let ws = ws_env(vec![], environment("Local", vec![var("a", "1")]));
    let fx = open(&ws, opts(&store)).await;
    let batch = preview(&fx, &[drop]).await;
    let auth = source(&batch, "auth");
    let env = item(auth, ImportItemKind::Environment, "Local");
    assert_eq!(env.rename.as_deref(), Some("Local (2)"));
    assert_eq!(
        with_code(&auth.warnings, "import.env_renamed").len(),
        1,
        "{:?}",
        auth.warnings
    );
}

#[tokio::test]
async fn ac07_l_secret_names_from_valued_secrets_once() {
    let (tmp, drop) = drop_dir();
    let env = fs::read(
        repo_root().join("crates/import/tests/acceptance_m4/fixtures/dev.postman_environment.json"),
    )
    .unwrap();
    let a = tmp.path().join("a.postman_environment.json");
    let b = tmp.path().join("b.postman_environment.json");
    fs::write(&a, &env).unwrap();
    fs::write(&b, &env).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[a, b]).await;
    assert_eq!(batch.secret_names, ["token"]);
    let bruno_only = preview(&fx, &[drop.join("auth")]).await;
    assert!(
        bruno_only.secret_names.is_empty(),
        "{:?}",
        bruno_only.secret_names
    );
}

#[tokio::test]
async fn ac07_m_pasted_text_is_one_source_without_path() {
    let text = fs::read_to_string(
        repo_root().join("crates/import/tests/acceptance_m4/fixtures/shop.postman_collection.json"),
    )
    .unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = fx.engine.import_preview_text(text).await.unwrap();
    assert_eq!(batch.inputs, 1);
    assert_eq!(batch.sources.len(), 1);
    assert_eq!(batch.sources[0].path, "");
    assert_eq!(
        batch.sources[0].format,
        Some(ImportFormat::PostmanCollection)
    );
}

#[tokio::test]
async fn ac07_n_new_batch_replaces_the_pending_one() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let _new = preview(&fx, &[drop.join("checkout.har")]).await;
    let r = fx
        .engine
        .import_commit(
            old.id,
            ParentRef::Workspace,
            all_keys(&old),
            fx.revision().await,
        )
        .await;
    assert_eq!(err_code(r), "import.preview_expired");
}

#[tokio::test]
async fn ac07_s_har_example_sensitive_header_masked_at_preview() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let har = source(&batch, "checkout.har");
    let masked = with_code(&har.warnings, "import.credential_masked");
    assert_eq!(masked.len(), 1, "{:?}", har.warnings);
    assert_eq!(
        masked[0].args.get("location").map(String::as_str),
        Some("checkout / api.shop.test / GET /cart / 200 OK")
    );
    assert_eq!(
        masked[0].args.get("header").map(String::as_str),
        Some("Set-Cookie")
    );
    commit(&fx, &batch, all_keys(&batch)).await;
    assert!(
        grep_tree(fx.root(), "n3wsess").is_empty(),
        "{:?}",
        grep_tree(fx.root(), "n3wsess")
    );
    let examples = files_with(fx.root(), ".example.yaml");
    let set_cookie_masked = examples
        .iter()
        .any(|p| text(&fx.path(p)).contains("Set-Cookie") && text(&fx.path(p)).contains("***"));
    assert!(set_cookie_masked, "{examples:?}");
}
