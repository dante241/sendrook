//! Builders and lookups shared by the interop clauses of this suite.

#![allow(dead_code)]

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Body, Diagnostic, Extra, Item, PartValue, RawLang, Request};

use crate::helpers::all_requests;

/// A `.bru` request file: `meta` named `name`, a `get` block with `url`, `body` and `auth`
/// modes, then the raw `blocks` text.
pub fn bru(name: &str, body: &str, auth: &str, blocks: &str) -> String {
    format!(
        "meta {{\n  name: {name}\n  type: http\n  seq: 1\n}}\n\nget {{\n  url: https://x.test/r\n  body: {body}\n  auth: {auth}\n}}\n\n{blocks}"
    )
}

/// `parse(Bruno, text)`, panicking with the error.
pub fn bruno(text: &str) -> Imported {
    parse(ImportFormat::Bruno, text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

/// The single request of a one-request import.
pub fn only_request(imported: &Imported) -> &Request {
    assert_eq!(imported.collections.len(), 1, "{imported:#?}");
    let all = all_requests(&imported.collections[0].items);
    assert_eq!(all.len(), 1, "{imported:#?}");
    all[0]
}

/// Every request of `imported` in tree order (collections, then folders depth first).
pub fn requests(imported: &Imported) -> Vec<&Request> {
    imported
        .collections
        .iter()
        .flat_map(|c| all_requests(&c.items))
        .collect()
}

/// The request whose method is `method` and whose URL ends with `suffix`.
pub fn by_route<'a>(imported: &'a Imported, method: &str, suffix: &str) -> &'a Request {
    requests(imported)
        .into_iter()
        .find(|r| r.method == method && r.url.ends_with(suffix))
        .unwrap_or_else(|| {
            let have: Vec<(&str, &str)> = requests(imported)
                .iter()
                .map(|r| (r.method.as_str(), r.url.as_str()))
                .collect();
            panic!("no {method} …{suffix} in {have:?}")
        })
}

/// `(lang, text)` of a raw body.
pub fn raw(body: &Body) -> (RawLang, &str) {
    match body {
        Body::Raw { lang, text, .. } => (*lang, text.as_str()),
        other => panic!("not a raw body: {other:?}"),
    }
}

/// `(name, file path or None, text value or None)` of each multipart part.
pub fn parts(body: &Body) -> Vec<(String, Option<String>, Option<String>)> {
    match body {
        Body::Multipart { parts, .. } => parts
            .iter()
            .map(|p| match &p.value {
                PartValue::File { path, .. } => (p.name.clone(), Some(path.clone()), None),
                PartValue::Text { value, .. } => (p.name.clone(), None, Some(value.clone())),
            })
            .collect(),
        other => panic!("not a multipart body: {other:?}"),
    }
}

/// `extra` serialized to JSON text (to look for content kept verbatim).
pub fn extra_text(extra: &Extra) -> String {
    serde_json::to_string(extra).unwrap()
}

/// Every warning has a non-empty `location` arg.
pub fn all_located(warnings: &[Diagnostic]) {
    for w in warnings {
        assert!(
            w.args.get("location").is_some_and(|l| !l.is_empty()),
            "warning without location: {w:?}"
        );
    }
}

/// Names of the direct children of `items`.
pub fn child_names(items: &[Item]) -> Vec<&str> {
    crate::helpers::names(items)
}
