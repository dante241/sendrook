//! Shared helpers for sendrook-workspace integration tests.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use sendrook_model::{Auth, Body, Collection, Extra, Folder, Id, Item, Request, RequestSettings};

pub fn request(name: &str) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "GET".into(),
        url: "http://127.0.0.1:1/x".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

pub fn folder(name: &str, items: Vec<Item>) -> Folder {
    Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items,
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn collection(name: &str, items: Vec<Item>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items,
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn req_item(name: &str) -> Item {
    Item::Request(request(name))
}

pub fn folder_item(name: &str, items: Vec<Item>) -> Item {
    Item::Folder(folder(name, items))
}

/// Every file under `dir` (relative path with `/` separators → bytes),
/// excluding the local-only `.sendrook/` directory.
pub fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel: Vec<String> = path
            .strip_prefix(root)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if rel.first().map(String::as_str) == Some(".sendrook") {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out);
        } else {
            out.insert(rel.join("/"), fs::read(&path).unwrap());
        }
    }
}

/// Keys whose bytes differ (or exist on one side only).
pub fn changed(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut keys: Vec<String> = before.keys().chain(after.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| before.get(k) != after.get(k))
        .collect()
}
