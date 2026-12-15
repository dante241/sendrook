use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use sendrook_model::{
    Example, ExampleBody, ExampleResponse, Extra, HttpVersion, Id, Item, Variable, Workspace,
};

use super::*;
use crate::{
    BodySource, MANIFEST, Opened, create, example_rel_paths, open, save, write_example_body,
};

const CODE: &str = "workspace.git_conflict";

// ---------------------------------------------------------------- ours()

#[test]
fn ac08_a_ours_takes_ours_side_of_standard_block() {
    let text = "<<<<<<< x\nA\n=======\nB\n>>>>>>> y\n";
    assert_eq!(ours(text).as_deref(), Some("A\n"));
}

#[test]
fn ac08_a_ours_takes_ours_side_of_diff3_block() {
    let text = "<<<<<<< x\nA\n||||||| b\nO\n=======\nB\n>>>>>>> y\n";
    assert_eq!(ours(text).as_deref(), Some("A\n"));
}

#[test]
fn ac08_a_ours_keeps_lines_outside_blocks() {
    let text = "head\n<<<<<<< HEAD\nA1\nA2\n=======\nB\n>>>>>>> topic\nmid\n\
                <<<<<<< HEAD\nC\n||||||| base\nO\n=======\nD1\nD2\n>>>>>>> topic\ntail\n";
    assert_eq!(ours(text).as_deref(), Some("head\nA1\nA2\nmid\nC\ntail\n"));
}

#[test]
fn ac08_a_ours_of_empty_ours_side_drops_block() {
    let text = "a\n<<<<<<< x\n=======\nB\n>>>>>>> y\nz\n";
    assert_eq!(ours(text).as_deref(), Some("a\nz\n"));
}

#[test]
fn ac08_a_ours_without_markers_is_none() {
    assert_eq!(ours("a\n"), None);
    assert_eq!(ours(""), None);
    // Marker text not at the start of a line is not a marker.
    assert_eq!(ours("k: 'x <<<<<<< y'\nv: ======= \n"), None);
}

// ---------------------------------------------------------------- fixture

/// Paths (relative to the root, `/` separators) of the fixture's files.
struct Files {
    manifest: String,
    collection: String,
    folder: String,
    request: String,
    env: String,
    example: String,
}

impl Files {
    fn all(&self) -> Vec<String> {
        vec![
            self.manifest.clone(),
            self.collection.clone(),
            self.folder.clone(),
            self.request.clone(),
            self.env.clone(),
            self.example.clone(),
        ]
    }
}

fn slash(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn request(name: &str, url: &str) -> Item {
    Item::Request(sendrook_model::Request {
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
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: sendrook_model::Body::None,
        auth: sendrook_model::Auth::Inherit,
        settings: sendrook_model::RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    })
}

/// "Demo" → collection "Users" (description "base") → folder "Orders"
/// → requests "List" (`{{baseUrl}}/orders`) and "Create"; environment "Dev"
/// (`host: one`); example "success" (status 200) of "List".
fn fixture(dir: &Path) -> (Opened, Files) {
    let mut o = create(dir, "Demo").unwrap();
    let folder = sendrook_model::Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "Orders".into(),
        auth: sendrook_model::Auth::Inherit,
        settings: sendrook_model::RequestSettings::default(),
        description: String::new(),
        items: vec![
            request("List", "{{baseUrl}}/orders"),
            request("Create", "{{baseUrl}}/orders"),
        ],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    o.workspace.collections.push(sendrook_model::Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "Users".into(),
        auth: sendrook_model::Auth::Inherit,
        settings: sendrook_model::RequestSettings::default(),
        description: "base".into(),
        items: vec![Item::Folder(folder)],
        extra: Extra::new(),
        scripts: Default::default(),
    });
    o.workspace.environments.push(sendrook_model::Environment {
        id: Id::new(),
        name: "Dev".into(),
        color: None,
        variables: vec![Variable {
            key: "host".into(),
            value: "one".into(),
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Extra::new(),
        }],
        extra: Extra::new(),
    });
    save(&o.workspace, dir, &mut o.file_index).unwrap();

    let list_id = list(&o.workspace).id;
    let mut ex = Example {
        id: Id::new(),
        request_id: list_id,
        name: "success".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: ExampleBody::File {
                path: String::new(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    };
    let (_, body_rel) = example_rel_paths(dir, &o.file_index, &ex).unwrap();
    write_example_body(dir, &body_rel, BodySource::Bytes(b"{}")).unwrap();
    ex.response.body = ExampleBody::File {
        path: slash(&body_rel),
    };
    let ex_id = ex.id;
    o.workspace.examples.insert(ex.id, ex);
    save(&o.workspace, dir, &mut o.file_index).unwrap();

    // Baseline as loaded from disk, before any conflict.
    let o = open_ok(dir);
    let ws = &o.workspace;
    let idx = &o.file_index;
    let path = |id: Id| slash(idx.path(id).unwrap());
    let files = Files {
        manifest: MANIFEST.to_string(),
        collection: path(ws.collections[0].id),
        folder: path(orders(ws).id),
        request: path(list_id),
        env: path(ws.environments[0].id),
        example: path(ex_id),
    };
    (o, files)
}

fn orders(ws: &Workspace) -> &sendrook_model::Folder {
    match &ws.collections[0].items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => panic!("expected folder Orders"),
    }
}

fn list(ws: &Workspace) -> &sendrook_model::Request {
    match &orders(ws).items[0] {
        Item::Request(r) => r,
        Item::Folder(_) => panic!("expected request List"),
    }
}

fn item_ids(items: &[Item]) -> Vec<Id> {
    items
        .iter()
        .map(|i| match i {
            Item::Folder(f) => f.id,
            Item::Request(r) => r.id,
        })
        .collect()
}

fn open_ok(dir: &Path) -> Opened {
    match open(dir) {
        Ok(o) => o,
        Err(e) => panic!("open failed: [{}] {e}", e.code()),
    }
}

/// Paths named by the `workspace.git_conflict` warnings, sorted.
fn conflict_paths(o: &Opened) -> Vec<String> {
    let mut v: Vec<String> = o
        .warnings
        .iter()
        .filter(|d| d.code == CODE)
        .map(|d| {
            d.args
                .get("path")
                .cloned()
                .unwrap_or_else(|| panic!("{CODE} without path arg: {d:?}"))
        })
        .collect();
    v.sort();
    v
}

/// Replaces the one line whose key is `key` in `rel` with a conflict block:
/// ours `key: ours`, theirs `key: theirs` (diff3 adds the old line as base).
fn conflict_line(dir: &Path, rel: &str, key: &str, ours: &str, theirs: &str, diff3: bool) {
    let path = dir.join(rel);
    let text = fs::read_to_string(&path).unwrap();
    let prefix = format!("{key}:");
    let hits: Vec<&str> = text
        .lines()
        .filter(|l| l.trim_start().starts_with(&prefix))
        .collect();
    assert_eq!(hits.len(), 1, "{rel}: one `{key}` line expected in\n{text}");
    let old = hits[0];
    let indent = &old[..old.len() - old.trim_start().len()];
    let base = if diff3 {
        format!("||||||| base\n{old}\n")
    } else {
        String::new()
    };
    let block = format!(
        "<<<<<<< HEAD\n{indent}{key}: {ours}\n{base}=======\n{indent}{key}: {theirs}\n>>>>>>> topic"
    );
    fs::write(&path, text.replacen(old, &block, 1)).unwrap();
}

/// Puts the `order:` list of `rel` in conflict: ours reversed, theirs as is.
fn conflict_order(dir: &Path, rel: &str) {
    let path = dir.join(rel);
    let text = fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| *l == "order:")
        .unwrap_or_else(|| panic!("{rel}: no `order:` in\n{text}"));
    let len = lines[start + 1..]
        .iter()
        .take_while(|l| l.trim_start().starts_with("- "))
        .count();
    assert!(len >= 2, "{rel}: order needs two entries\n{text}");
    let theirs = &lines[start + 1..start + 1 + len];
    let mut ours_lines = theirs.to_vec();
    ours_lines.reverse();
    let mut out: Vec<String> = lines[..start].iter().map(|s| s.to_string()).collect();
    out.push("<<<<<<< HEAD".into());
    out.push("order:".into());
    out.extend(ours_lines.iter().map(|s| s.to_string()));
    out.push("=======".into());
    out.push("order:".into());
    out.extend(theirs.iter().map(|s| s.to_string()));
    out.push(">>>>>>> topic".into());
    out.extend(lines[start + 1 + len..].iter().map(|s| s.to_string()));
    fs::write(&path, out.join("\n") + "\n").unwrap();
}

/// Every file under `dir` (relative, `/` separators) → bytes, without `.sendrook/`.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            let rel = slash(p.strip_prefix(root).unwrap());
            if rel == ".sendrook" {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(rel, fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn copy_tree(from: &Path, to: &Path) {
    for (rel, bytes) in snapshot(from) {
        let p = to.join(&rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
}

fn has_marker(text: &str) -> bool {
    text.lines().any(|l| {
        l.starts_with("<<<<<<< ")
            || l.starts_with("||||||| ")
            || l == "======="
            || l.starts_with(">>>>>>> ")
    })
}

/// Puts every fixture file in conflict (ours side differs from theirs).
fn conflict_all(dir: &Path, f: &Files) {
    conflict_line(dir, &f.manifest, "name", "Demo Ours", "Demo Theirs", false);
    conflict_line(dir, &f.collection, "description", "ours", "theirs", true);
    conflict_order(dir, &f.folder);
    conflict_line(
        dir,
        &f.request,
        "url",
        "'{{baseUrl}}/v2/orders'",
        "'{{baseUrl}}/orders/new'",
        false,
    );
    conflict_line(dir, &f.env, "value", "two", "three", false);
    conflict_line(dir, &f.example, "status", "201", "202", true);
}

// ---------------------------------------------------------------- open

#[test]
fn ac08_b_request_conflict_opens_with_ours_and_warns() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, f) = fixture(dir.path());
    let list_id = list(&clean.workspace).id;
    conflict_line(
        dir.path(),
        &f.request,
        "url",
        "'{{baseUrl}}/v2/orders'",
        "'{{baseUrl}}/orders/new'",
        false,
    );
    assert!(
        sendrook_model::from_yaml::<serde::de::IgnoredAny>(
            &fs::read_to_string(dir.path().join(&f.request)).unwrap()
        )
        .is_err(),
        "fixture must not parse with markers"
    );

    let o = open_ok(dir.path());
    let r = list(&o.workspace);
    assert_eq!(r.id, list_id);
    assert_eq!(r.url, "{{baseUrl}}/v2/orders");
    assert_eq!(
        o.file_index.path(list_id).map(slash).as_deref(),
        Some(f.request.as_str())
    );
    assert_eq!(conflict_paths(&o), vec![f.request.clone()]);
    // Everything else loads as before.
    let mut expected = clean.workspace.clone();
    match &mut expected.collections[0].items[0] {
        Item::Folder(fo) => match &mut fo.items[0] {
            Item::Request(r) => r.url = "{{baseUrl}}/v2/orders".into(),
            Item::Folder(_) => unreachable!(),
        },
        Item::Request(_) => unreachable!(),
    }
    assert_eq!(o.workspace, expected);
}

#[test]
fn ac08_b_diff3_request_conflict_opens_with_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    conflict_line(
        dir.path(),
        &f.request,
        "url",
        "'{{baseUrl}}/v2/orders'",
        "'{{baseUrl}}/orders/new'",
        true,
    );

    let o = open_ok(dir.path());
    assert_eq!(list(&o.workspace).url, "{{baseUrl}}/v2/orders");
    assert_eq!(conflict_paths(&o), vec![f.request.clone()]);
}

#[test]
fn ac08_c_folder_order_conflict_takes_ours_order() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, f) = fixture(dir.path());
    let mut want = item_ids(&orders(&clean.workspace).items);
    want.reverse();
    conflict_order(dir.path(), &f.folder);

    let o = open_ok(dir.path());
    assert_eq!(item_ids(&orders(&o.workspace).items), want);
    assert_eq!(
        o.file_index
            .path(orders(&o.workspace).id)
            .map(slash)
            .as_deref(),
        Some(f.folder.as_str())
    );
    assert_eq!(conflict_paths(&o), vec![f.folder.clone()]);
}

#[test]
fn ac08_c_collection_conflict_takes_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    conflict_line(
        dir.path(),
        &f.collection,
        "description",
        "ours",
        "theirs",
        false,
    );

    let o = open_ok(dir.path());
    assert_eq!(o.workspace.collections[0].description, "ours");
    assert_eq!(conflict_paths(&o), vec![f.collection.clone()]);
}

#[test]
fn ac08_c_manifest_conflict_takes_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    conflict_line(
        dir.path(),
        &f.manifest,
        "name",
        "Demo Ours",
        "Demo Theirs",
        true,
    );

    let o = open_ok(dir.path());
    assert_eq!(o.workspace.name, "Demo Ours");
    assert_eq!(conflict_paths(&o), vec![MANIFEST.to_string()]);
}

#[test]
fn ac08_c_environment_conflict_takes_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, f) = fixture(dir.path());
    conflict_line(dir.path(), &f.env, "value", "two", "three", false);

    let o = open_ok(dir.path());
    let env = &o.workspace.environments[0];
    assert_eq!(env.id, clean.workspace.environments[0].id);
    assert_eq!(env.variables[0].value, "two");
    assert_eq!(
        o.file_index.path(env.id).map(slash).as_deref(),
        Some(f.env.as_str())
    );
    assert_eq!(conflict_paths(&o), vec![f.env.clone()]);
}

#[test]
fn ac08_c_example_conflict_takes_ours() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, f) = fixture(dir.path());
    let ex_id = *clean.workspace.examples.keys().next().unwrap();
    conflict_line(dir.path(), &f.example, "status", "201", "202", false);

    let o = open_ok(dir.path());
    let ex = o.workspace.examples.get(&ex_id).unwrap();
    assert_eq!(ex.response.status, 201);
    assert_eq!(
        o.file_index.path(ex_id).map(slash).as_deref(),
        Some(f.example.as_str())
    );
    assert_eq!(conflict_paths(&o), vec![f.example.clone()]);
}

#[test]
fn ac08_c_every_conflicted_file_warns_once() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, f) = fixture(dir.path());
    let list_id = list(&clean.workspace).id;
    conflict_all(dir.path(), &f);

    let o = open_ok(dir.path());
    let mut want = f.all();
    want.sort();
    assert_eq!(conflict_paths(&o), want);
    let ws = &o.workspace;
    assert_eq!(ws.name, "Demo Ours");
    assert_eq!(ws.collections[0].description, "ours");
    // The folder's order conflict puts "List" last.
    let last = orders(ws).items.last().unwrap();
    match last {
        Item::Request(r) => {
            assert_eq!(r.id, list_id);
            assert_eq!(r.url, "{{baseUrl}}/v2/orders");
        }
        Item::Folder(_) => panic!("expected request List"),
    }
    assert_eq!(ws.environments[0].variables[0].value, "two");
    assert_eq!(ws.examples.values().next().unwrap().response.status, 201);
}

// ---------------------------------------------------------------- save

#[test]
fn ac08_d_save_after_open_writes_clean_deterministic_files() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    let reference = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), reference.path());
    conflict_all(dir.path(), &f);

    let mut o = open_ok(dir.path());
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    for rel in f.all() {
        let text = fs::read_to_string(dir.path().join(&rel)).unwrap();
        assert!(!has_marker(&text), "{rel} still has markers:\n{text}");
    }
    // Same bytes as saving that model over a clean copy of the workspace.
    let mut r = open_ok(reference.path());
    save(&o.workspace, reference.path(), &mut r.file_index).unwrap();
    assert_eq!(snapshot(dir.path()), snapshot(reference.path()));

    // load → save → load is stable and no longer warns.
    let mut again = open_ok(dir.path());
    assert_eq!(again.workspace, o.workspace);
    assert_eq!(conflict_paths(&again), Vec::<String>::new());
    let before = snapshot(dir.path());
    save(&again.workspace, dir.path(), &mut again.file_index).unwrap();
    assert_eq!(snapshot(dir.path()), before);
}

// ---------------------------------------------------------------- edges

#[test]
fn ac08_e_unparsable_ours_side_is_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    conflict_line(
        dir.path(),
        &f.request,
        "url",
        "'{{baseUrl}}/v2/orders",
        "'{{baseUrl}}/orders/new'",
        false,
    );

    match open(dir.path()) {
        Ok(_) => panic!("open must fail when the ours side does not parse"),
        Err(e) => assert_eq!(e.code(), "workspace.parse"),
    }
}

#[test]
fn ac08_e_unparsable_ours_manifest_is_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    conflict_line(
        dir.path(),
        &f.manifest,
        "name",
        "[Demo",
        "Demo Theirs",
        false,
    );

    match open(dir.path()) {
        Ok(_) => panic!("open must fail when the ours side does not parse"),
        Err(e) => assert_eq!(e.code(), "workspace.parse"),
    }
}

#[test]
fn ac08_e_clean_files_open_as_before_without_conflict_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (clean, _) = fixture(dir.path());
    let before = snapshot(dir.path());

    let mut o = open_ok(dir.path());
    assert_eq!(o.workspace, clean.workspace);
    assert_eq!(o.warnings, clean.warnings);
    assert!(
        o.warnings.iter().all(|d| d.code != CODE),
        "{:?}",
        o.warnings
    );
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    assert_eq!(snapshot(dir.path()), before);
}

#[test]
fn ac08_e_broken_file_without_markers_is_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let (_, f) = fixture(dir.path());
    let path = dir.path().join(&f.request);
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{text}url: [\n")).unwrap();

    match open(dir.path()) {
        Ok(_) => panic!("open must fail on a broken file"),
        Err(e) => assert_eq!(e.code(), "workspace.parse"),
    }
}
