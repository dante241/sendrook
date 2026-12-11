//! Fixtures and lookups for the Swagger 2.0 suite.

use std::path::{Path, PathBuf};

use sendrook_import::{Imported, openapi, swagger2};
use sendrook_model::{Auth, Collection, Diagnostic, Item, Request};

/// A Swagger 2.0 document declaring `version`, with no operations.
pub fn versioned(version: &str) -> Vec<u8> {
    format!(
        r#"{{"swagger": "{version}", "info": {{"title": "Old", "version": "1"}}, "paths": {{}}}}"#
    )
    .into_bytes()
}

/// A Swagger 2.0 document without `host`, `basePath` or `schemes`.
pub const NO_HOST: &[u8] = br#"{"swagger": "2.0", "info": {"title": "Local", "version": "1"},
  "paths": {"/ping": {"get": {"summary": "Ping", "responses": {"200": {"description": "ok"}}}}}}"#;

/// The OpenAPI 3.0 counterpart of [`NO_HOST`]: no `servers`.
pub const NO_SERVERS: &[u8] = br#"{"openapi": "3.0.3", "info": {"title": "Local", "version": "1"},
  "paths": {"/ping": {"get": {"summary": "Ping", "responses": {"200": {"description": "ok"}}}}}}"#;

pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/swagger2")
        .join(name)
}

pub fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn swagger(name: &str) -> Imported {
    swagger2::parse(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

pub fn openapi_doc(name: &str) -> Imported {
    openapi::parse(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

pub fn only_collection(imported: &Imported) -> &Collection {
    assert_eq!(imported.collections.len(), 1, "{:?}", imported.collections);
    &imported.collections[0]
}

pub fn requests(items: &[Item]) -> Vec<&Request> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![r],
            Item::Folder(f) => requests(&f.items),
        })
        .collect()
}

/// The request whose URL is `url`.
pub fn by_url<'a>(imported: &'a Imported, url: &str) -> &'a Request {
    let items = &only_collection(imported).items;
    requests(items)
        .into_iter()
        .find(|r| r.url == url)
        .unwrap_or_else(|| panic!("no request {url} in {items:?}"))
}

pub fn base_url(imported: &Imported) -> Option<String> {
    only_collection(imported)
        .variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map(|v| v.value.clone())
}

/// The auth that applies to `request`: its own, or the collection's when it inherits.
pub fn effective_auth<'a>(imported: &'a Imported, request: &'a Request) -> &'a Auth {
    match &request.auth {
        Auth::Inherit => &only_collection(imported).auth,
        own => own,
    }
}

pub fn warnings<'a>(imported: &'a Imported, code: &str) -> Vec<&'a Diagnostic> {
    imported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

/// `imported` with every warning reduced to its code and its arguments other than `location`.
pub fn without_warning_locations(mut imported: Imported) -> Imported {
    for w in &mut imported.warnings {
        w.args.remove("location");
        w.message.clear();
    }
    imported
}
