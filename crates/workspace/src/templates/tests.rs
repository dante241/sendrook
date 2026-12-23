use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sendrook_model::{
    CURRENT_FORMAT_VERSION, KeyValue, Request, RequestKind, SnippetDef, TemplateContent, to_yaml,
};

use super::*;
use crate::{TrashBin, WorkspaceError, create, open, save, spec_revision};

const PAGINATED_GET: &str = "templates/paginated-get.req.yaml";
const TENANT_HEADERS: &str = "templates/tenant-headers.snippet.yaml";
const JSON_BODY: &str = "templates/json-body.snippet.yaml";
const BROKEN: &str = "templates/broken.req.yaml";

/// Workspace W: a saved workspace at the current format version with three
/// valid templates, one broken file and files listing must skip.
struct W {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn paginated() -> Request {
    let mut r = Request::new_of_kind("Paginated GET", RequestKind::Http);
    r.method = "GET".into();
    r.url = "{{baseUrl}}/items".into();
    r.params = vec![
        KeyValue::new("page", "{{page}}"),
        KeyValue::new("per_page", "50"),
    ];
    r.headers = vec![KeyValue::new("Accept", "application/json")];
    r
}

fn tenant() -> SnippetDef {
    SnippetDef {
        name: "Tenant headers".into(),
        description: Some("Headers every tenant call needs".into()),
        headers: vec![
            KeyValue::new("X-Tenant", "{{tenant}}"),
            KeyValue::new("x-request-source", "sendrook"),
        ],
        body: None,
    }
}

fn json_body() -> SnippetDef {
    SnippetDef {
        name: "JSON body".into(),
        description: None,
        headers: vec![],
        body: Some("{\n  \"page\": 1\n}\n".into()),
    }
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn w() -> W {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("w")).unwrap();
    let root = dunce::canonicalize(dir.path().join("w")).unwrap();
    let mut opened = create(&root, "Shop").unwrap();
    opened.workspace.format_version = CURRENT_FORMAT_VERSION;
    save(&opened.workspace, &root, &mut opened.file_index).unwrap();
    put(
        &root,
        PAGINATED_GET,
        to_yaml(&paginated()).unwrap().as_bytes(),
    );
    put(
        &root,
        TENANT_HEADERS,
        to_yaml(&tenant()).unwrap().as_bytes(),
    );
    put(&root, JSON_BODY, to_yaml(&json_body()).unwrap().as_bytes());
    put(&root, BROKEN, b"::: not yaml\n");
    put(&root, "templates/notes.txt", b"notes");
    put(
        &root,
        "templates/.hidden.req.yaml",
        to_yaml(&paginated()).unwrap().as_bytes(),
    );
    put(
        &root,
        "templates/sub/nested.req.yaml",
        to_yaml(&paginated()).unwrap().as_bytes(),
    );
    W { _dir: dir, root }
}

fn text(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

fn assert_err(r: Result<impl std::fmt::Debug, WorkspaceError>, code: &str, key: &str, value: &str) {
    let e = r.expect_err("expected an error");
    assert_eq!(e.code(), code, "{e:?}");
    assert_eq!(e.args().get(key).map(String::as_str), Some(value), "{e:?}");
}

fn request_of(c: &TemplateContent) -> &Request {
    match c {
        TemplateContent::Request { request } => request,
        other => panic!("not a request template: {other:?}"),
    }
}

fn snippet_of(c: &TemplateContent) -> &SnippetDef {
    match c {
        TemplateContent::Snippet { snippet } => snippet,
        other => panic!("not a snippet: {other:?}"),
    }
}

/// Records what it is handed and moves the files into its own folder.
struct DirBin(PathBuf, Mutex<Vec<PathBuf>>);

impl TrashBin for DirBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            fs::rename(p, self.0.join(p.file_name().unwrap()))?;
            self.1.lock().unwrap().push(p.clone());
        }
        Ok(())
    }
}

#[test]
fn ac11_a_list_is_sorted_by_path_warns_on_broken_and_skips_other_files() {
    let w = w();
    let (items, warnings) = list_templates(&w.root).unwrap();
    let paths: Vec<&str> = items.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, [JSON_BODY, PAGINATED_GET, TENANT_HEADERS]);
    assert_eq!(snippet_of(&items[0].1), &json_body());
    assert_eq!(request_of(&items[1].1).name, "Paginated GET");
    assert_eq!(request_of(&items[1].1).url, "{{baseUrl}}/items");
    assert_eq!(snippet_of(&items[2].1), &tenant());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].code, "request_template.parse");
    assert_eq!(
        warnings[0].args.get("path").map(String::as_str),
        Some(BROKEN)
    );
}

#[test]
fn ac11_a_no_templates_folder_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (items, warnings) = list_templates(dir.path()).unwrap();
    assert!(items.is_empty());
    assert!(warnings.is_empty());
}

#[test]
fn ac11_b_existing_name_is_refused_unless_replaced_in_place() {
    let w = w();
    let mut changed = paginated();
    changed.url = "{{baseUrl}}/items/v2".into();
    let content = TemplateContent::Request { request: changed };
    let before = fs::read(w.root.join(PAGINATED_GET)).unwrap();
    assert_err(
        write_template(&w.root, "Paginated GET", &content, false),
        "request_template.exists",
        "name",
        "Paginated GET",
    );
    assert_eq!(fs::read(w.root.join(PAGINATED_GET)).unwrap(), before);
    let path = write_template(&w.root, "Paginated GET", &content, true).unwrap();
    assert_eq!(path, PAGINATED_GET);
    let back = read_template(&w.root, PAGINATED_GET).unwrap();
    assert_eq!(request_of(&back).url, "{{baseUrl}}/items/v2");
}

#[test]
fn ac11_b_new_names_get_slug_paths_by_kind_and_carry_the_name() {
    let w = w();
    let mut req = paginated();
    req.name = "Something else".into();
    let path = write_template(
        &w.root,
        "Orders v2",
        &TemplateContent::Request { request: req },
        false,
    )
    .unwrap();
    assert_eq!(path, "templates/orders-v2.req.yaml");
    assert_eq!(
        request_of(&read_template(&w.root, &path).unwrap()).name,
        "Orders v2"
    );
    let mut snip = tenant();
    snip.name = "Other".into();
    let path = write_template(
        &w.root,
        "Auth headers",
        &TemplateContent::Snippet { snippet: snip },
        false,
    )
    .unwrap();
    assert_eq!(path, "templates/auth-headers.snippet.yaml");
    assert_eq!(
        snippet_of(&read_template(&w.root, &path).unwrap()).name,
        "Auth headers"
    );
}

#[test]
fn ac11_c_write_read_write_keeps_bytes() {
    let w = w();
    for (name, content) in [
        (
            "Round trip request",
            TemplateContent::Request {
                request: paginated(),
            },
        ),
        (
            "Round trip headers",
            TemplateContent::Snippet { snippet: tenant() },
        ),
        (
            "Round trip body",
            TemplateContent::Snippet {
                snippet: json_body(),
            },
        ),
    ] {
        let path = write_template(&w.root, name, &content, true).unwrap();
        let first = fs::read(w.root.join(&path)).unwrap();
        let back = read_template(&w.root, &path).unwrap();
        assert_eq!(write_template(&w.root, name, &back, true).unwrap(), path);
        let second = fs::read(w.root.join(&path)).unwrap();
        assert_eq!(first, second, "{path}");
        assert!(first.ends_with(b"\n") && !first.contains(&b'\r'), "{path}");
    }
}

#[test]
fn ac11_c_snippet_keys_are_ordered_and_body_is_a_block() {
    let w = w();
    let snip = SnippetDef {
        name: "x".into(),
        description: Some("Both parts".into()),
        headers: vec![KeyValue::new("Content-Type", "application/json")],
        body: Some("{\n  \"a\": 1\n}\n".into()),
    };
    let path = write_template(
        &w.root,
        "Full snippet",
        &TemplateContent::Snippet { snippet: snip },
        false,
    )
    .unwrap();
    let t = text(&w.root, &path);
    let at = |key: &str| {
        t.lines()
            .position(|l| l.starts_with(key))
            .unwrap_or_else(|| panic!("no top-level {key} in:\n{t}"))
    };
    let (name, description, headers, body) =
        (at("name:"), at("description:"), at("headers:"), at("body:"));
    assert!(
        name < description && description < headers && headers < body,
        "{t}"
    );
    assert!(t.lines().nth(body).unwrap().starts_with("body: |"), "{t}");
    assert!(t.lines().nth(name).unwrap().contains("Full snippet"), "{t}");
}

#[test]
fn ac11_d_rename_moves_the_file_and_renames_inside() {
    let w = w();
    let path = rename_template(&w.root, TENANT_HEADERS, "Tenants").unwrap();
    assert_eq!(path, "templates/tenants.snippet.yaml");
    assert!(!w.root.join(TENANT_HEADERS).exists());
    assert!(text(&w.root, &path).lines().any(|l| l == "name: Tenants"));
    let back = snippet_of(&read_template(&w.root, &path).unwrap()).clone();
    assert_eq!(
        back,
        SnippetDef {
            name: "Tenants".into(),
            ..tenant()
        }
    );
}

#[test]
fn ac11_d_rename_onto_an_existing_template_is_refused() {
    let w = w();
    let before = text(&w.root, JSON_BODY);
    let r = rename_template(&w.root, TENANT_HEADERS, "JSON body");
    assert_eq!(r.unwrap_err().code(), "request_template.exists");
    assert_eq!(text(&w.root, JSON_BODY), before);
    assert!(w.root.join(TENANT_HEADERS).is_file());
}

#[test]
fn ac11_e_trash_hands_the_absolute_path_to_the_bin() {
    let w = w();
    let bin_dir = w.root.parent().unwrap().join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let bin = DirBin(bin_dir.clone(), Mutex::new(vec![]));
    trash_template(&w.root, JSON_BODY, Some(&bin)).unwrap();
    assert_eq!(*bin.1.lock().unwrap(), [w.root.join(JSON_BODY)]);
    assert!(!w.root.join(JSON_BODY).exists());
    assert!(bin_dir.join("json-body.snippet.yaml").is_file());
    trash_template(&w.root, TENANT_HEADERS, None).unwrap();
    assert!(!w.root.join(TENANT_HEADERS).exists());
}

#[test]
fn ac11_f_open_and_save_leave_templates_alone() {
    let w = w();
    let snapshot = |root: &Path| {
        let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(root.join("templates"))
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().unwrap().is_file())
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    };
    let before = snapshot(&w.root);
    let mut opened = open(&w.root).unwrap();
    assert!(
        opened
            .warnings
            .iter()
            .all(|d| !d.message.contains("templates")),
        "{:?}",
        opened.warnings
    );
    save(&opened.workspace, &w.root, &mut opened.file_index).unwrap();
    assert_eq!(snapshot(&w.root), before);
    assert!(w.root.join("templates/sub/nested.req.yaml").is_file());
    assert!(
        text(&w.root, "sendrook.yaml")
            .lines()
            .any(|l| l == "format_version: 11")
    );
}

#[cfg(unix)]
#[test]
fn ac11_g_templates_folder_symlinked_out_of_root_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("w");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&root).unwrap();
    put(
        &outside,
        "paginated-get.req.yaml",
        to_yaml(&paginated()).unwrap().as_bytes(),
    );
    std::os::unix::fs::symlink(&outside, root.join("templates")).unwrap();
    let (items, warnings) = list_templates(&root).unwrap();
    assert!(items.is_empty() && warnings.is_empty());
    let content = TemplateContent::Snippet { snippet: tenant() };
    let r = write_template(&root, "New one", &content, false);
    assert_eq!(r.unwrap_err().code(), "request_template.path_invalid");
    assert!(!outside.join("new-one.snippet.yaml").exists());
    let r = read_template(&root, PAGINATED_GET);
    assert_eq!(r.unwrap_err().code(), "request_template.path_invalid");
}

#[test]
fn ac11_g_bad_names_are_refused() {
    let w = w();
    let content = TemplateContent::Snippet { snippet: tenant() };
    for name in ["", "a/b", ".."] {
        assert_err(
            write_template(&w.root, name, &content, true),
            "request_template.name_invalid",
            "name",
            name,
        );
        assert_err(
            rename_template(&w.root, TENANT_HEADERS, name),
            "request_template.name_invalid",
            "name",
            name,
        );
    }
    assert!(w.root.join(TENANT_HEADERS).is_file());
}

#[test]
fn ac11_g_bad_paths_missing_and_broken_files() {
    let w = w();
    assert_err(
        read_template(&w.root, "templates/../x.req.yaml"),
        "request_template.path_invalid",
        "path",
        "templates/../x.req.yaml",
    );
    assert_err(
        read_template(&w.root, "templates/nope.req.yaml"),
        "request_template.not_found",
        "path",
        "templates/nope.req.yaml",
    );
    assert_err(
        read_template(&w.root, BROKEN),
        "request_template.parse",
        "path",
        BROKEN,
    );
    assert_err(
        rename_template(&w.root, "templates/nope.req.yaml", "Other"),
        "request_template.not_found",
        "path",
        "templates/nope.req.yaml",
    );
    assert_err(
        trash_template(&w.root, "templates/../sendrook.yaml", None),
        "request_template.path_invalid",
        "path",
        "templates/../sendrook.yaml",
    );
    assert!(w.root.join("sendrook.yaml").is_file());
}

#[test]
fn revision_matches_spec_revision() {
    let bytes = to_yaml(&tenant()).unwrap();
    let r = template_revision(bytes.as_bytes());
    assert_eq!(r, spec_revision(bytes.as_bytes()));
    assert_ne!(r, template_revision(b"other"));
}
