//! Request templates and snippets in workspace W: the files of `templates/` through
//! `sendrook_workspace::templates`, and the engine API listing and reading them, saving a
//! request (credentials left out) or a snippet, creating a request from a template and
//! inserting a snippet's headers into a request draft.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-11.a–g | `ac11_*` (g symlink: Unix) |
//! | AC-12.a–c | `ac12_*` |
//! | AC-13.a–e | `ac13_*` |
//! | AC-14.a–c | `ac14_*` |
//! | AC-15.a–d | `ac15_*` |
//! | AC-16.a–c | `ac16_*` |

use std::collections::BTreeMap;
use std::fs;

use sendrook_engine::Engine;
use sendrook_model::{
    Auth, Id, KeyValue, ParentRef, Request, RequestEdit, RequestKind, Scripts, SnippetDef,
    TemplateContent, TemplateKind, TemplateList,
};
use sendrook_workspace::WorkspaceError;
use sendrook_workspace::templates::{
    list_templates, read_template, rename_template, trash_template, write_template,
};

use super::support::*;

fn ws_fail<T: std::fmt::Debug>(r: Result<T, WorkspaceError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("unexpectedly succeeded with {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

fn request_of(content: TemplateContent) -> Request {
    match content {
        TemplateContent::Request { request } => request,
        other => panic!("not a request template: {other:?}"),
    }
}

fn snippet_of(content: TemplateContent) -> SnippetDef {
    match content {
        TemplateContent::Snippet { snippet } => snippet,
        other => panic!("not a snippet: {other:?}"),
    }
}

async fn read_request(engine: &Engine, path: &str) -> Request {
    request_of(
        engine
            .template_read(path)
            .await
            .unwrap_or_else(|e| panic!("read {path}: {} {:?}", e.code(), e.args())),
    )
}

fn snippet(name: &str, headers: Vec<KeyValue>, body: Option<&str>) -> SnippetDef {
    SnippetDef {
        name: name.into(),
        description: None,
        headers,
        body: body.map(str::to_owned),
    }
}

fn keys(kv: &[KeyValue]) -> Vec<&str> {
    kv.iter().map(|k| k.key.as_str()).collect()
}

fn value<'a>(kv: &'a [KeyValue], key: &str) -> &'a str {
    &kv.iter()
        .find(|k| k.key == key)
        .unwrap_or_else(|| panic!("no {key} in {:?}", keys(kv)))
        .value
}

// ---------------------------------------------------------------- workspace crate

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_list_sorts_by_path_and_warns_on_broken_files() {
    let w = workspace_w().await;
    fs::write(w.file("templates/notes.txt"), "x").unwrap();
    fs::write(w.file("templates/.hidden.req.yaml"), w.bytes(PAGINATED_GET)).unwrap();
    fs::create_dir_all(w.file("templates/sub")).unwrap();
    fs::write(
        w.file("templates/sub/deep.req.yaml"),
        w.bytes(PAGINATED_GET),
    )
    .unwrap();
    let (items, warnings) = list_templates(&w.root).unwrap();
    let paths: Vec<&str> = items.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, vec![JSON_BODY, PAGINATED_GET, TENANT_HEADERS]);
    assert_eq!(
        coded(&warnings),
        vec![(
            "request_template.parse".to_owned(),
            args(&[("path", BROKEN)])
        )]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_write_refuses_existing_names_unless_replacing() {
    let w = workspace_w().await;
    let content = read_template(&w.root, PAGINATED_GET).unwrap();
    assert_eq!(
        ws_fail(write_template(&w.root, "Paginated GET", &content, false)),
        (
            "request_template.exists".to_owned(),
            args(&[("name", "Paginated GET")])
        )
    );
    assert_eq!(
        write_template(&w.root, "Paginated GET", &content, true).unwrap(),
        PAGINATED_GET
    );
    assert_eq!(
        write_template(&w.root, "Orders v2", &content, false).unwrap(),
        "templates/orders-v2.req.yaml"
    );
    let snip = TemplateContent::Snippet {
        snippet: tenant_headers(),
    };
    assert_eq!(
        write_template(&w.root, "My snip", &snip, false).unwrap(),
        "templates/my-snip.snippet.yaml"
    );
    assert!(w.file("templates/my-snip.snippet.yaml").is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_write_read_write_keeps_bytes_and_snippet_key_order() {
    let w = workspace_w().await;
    let content = TemplateContent::Snippet {
        snippet: SnippetDef {
            name: "Full".into(),
            description: Some("All keys".into()),
            headers: vec![KeyValue::new("X-A", "1")],
            body: Some("{\n  \"a\": 1\n}\n".into()),
        },
    };
    let path = write_template(&w.root, "Full", &content, false).unwrap();
    let first = w.bytes(&path);
    let back = read_template(&w.root, &path).unwrap();
    assert_eq!(write_template(&w.root, "Full", &back, true).unwrap(), path);
    assert_eq!(w.bytes(&path), first, "rewrite changed bytes");
    let text = String::from_utf8(first).unwrap();
    let at = |k: &str| {
        text.find(&format!("\n{k}:"))
            .or_else(|| text.starts_with(&format!("{k}:")).then_some(0))
            .unwrap_or_else(|| panic!("no {k} in {text}"))
    };
    let order = [at("name"), at("description"), at("headers"), at("body")];
    assert!(order.windows(2).all(|p| p[0] < p[1]), "key order: {text}");
    assert!(text.contains("\nbody: |"), "body is a block scalar: {text}");
    let plain = write_template(
        &w.root,
        "Again",
        &read_template(&w.root, PAGINATED_GET).unwrap(),
        false,
    )
    .unwrap();
    let bytes = w.bytes(&plain);
    let reread = read_template(&w.root, &plain).unwrap();
    write_template(&w.root, "Again", &reread, true).unwrap();
    assert_eq!(
        w.bytes(&plain),
        bytes,
        "request template rewrite changed bytes"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_rename_moves_the_file_and_renames_it_inside() {
    let w = workspace_w().await;
    let new = rename_template(&w.root, TENANT_HEADERS, "Tenants").unwrap();
    assert_eq!(new, "templates/tenants.snippet.yaml");
    assert!(w.text(&new).contains("name: Tenants"), "{}", w.text(&new));
    assert!(!w.file(TENANT_HEADERS).exists());
    assert_eq!(
        ws_fail(rename_template(&w.root, &new, "JSON body")).0,
        "request_template.exists"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_trash_hands_the_absolute_path_to_the_bin() {
    let w = workspace_w().await;
    let bin: &dyn sendrook_workspace::TrashBin = w.m.bin.as_ref();
    trash_template(&w.root, TENANT_HEADERS, Some(bin)).unwrap();
    assert_eq!(w.m.bin.paths(), vec![w.file(TENANT_HEADERS)]);
    assert!(!w.file(TENANT_HEADERS).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_workspace_open_and_save_leave_templates_alone() {
    let w = workspace_w().await;
    let before = w.template_files();
    let version = format_version(&w);
    let mut opened = sendrook_workspace::open(&w.root).unwrap();
    sendrook_workspace::save(&opened.workspace, &w.root, &mut opened.file_index).unwrap();
    assert_eq!(w.template_files(), before);
    assert_eq!(format_version(&w), version);
}

/// The `format_version:` line of `sendrook.yaml`.
fn format_version(w: &W) -> String {
    let text = w.text("sendrook.yaml");
    text.lines()
        .find(|l| l.starts_with("format_version:"))
        .unwrap_or_else(|| panic!("no format_version in {text}"))
        .to_owned()
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_symlink_out_of_root_is_empty_and_unwritable() {
    let w = workspace_w().await;
    let outside = w.m.base.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::copy(
        w.file(PAGINATED_GET),
        outside.join("paginated-get.req.yaml"),
    )
    .unwrap();
    fs::remove_dir_all(w.file("templates")).unwrap();
    std::os::unix::fs::symlink(&outside, w.file("templates")).unwrap();
    let (items, _) = list_templates(&w.root).unwrap();
    assert!(items.is_empty(), "{items:?}");
    let content = TemplateContent::Snippet {
        snippet: tenant_headers(),
    };
    assert_eq!(
        ws_fail(write_template(&w.root, "Escape", &content, false)).0,
        "request_template.path_invalid"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_bad_names_and_paths_are_refused() {
    let w = workspace_w().await;
    let content = TemplateContent::Snippet {
        snippet: tenant_headers(),
    };
    for name in ["", "a/b", ".."] {
        assert_eq!(
            ws_fail(write_template(&w.root, name, &content, false)),
            (
                "request_template.name_invalid".to_owned(),
                args(&[("name", name)])
            )
        );
    }
    assert_eq!(
        ws_fail(read_template(&w.root, "templates/../x.req.yaml")).0,
        "request_template.path_invalid"
    );
}

// ---------------------------------------------------------------- engine: list and read

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_templates_lists_by_name_with_summaries() {
    let w = workspace_w().await;
    let list = w.engine().templates().await.unwrap();
    assert_eq!(list.workspace.as_deref(), Some("Shop"));
    let names: Vec<&str> = list.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["JSON body", "Paginated GET", "Tenant headers"]);
    let (json_body, paged, tenant) = (&list.items[0], &list.items[1], &list.items[2]);
    assert_eq!(paged.path, PAGINATED_GET);
    assert_eq!(paged.kind, TemplateKind::Request);
    assert_eq!(paged.method.as_deref(), Some("GET"));
    assert_eq!(
        paged.url.as_deref(),
        Some("{{baseUrl}}/items?page={{page}}&per_page=50")
    );
    assert_eq!(paged.request_kind, Some(RequestKind::Http));
    assert_eq!(paged.headers, 1);
    assert_eq!(tenant.kind, TemplateKind::Snippet);
    assert_eq!(tenant.headers, 2);
    assert_eq!(
        tenant.description.as_deref(),
        Some("Headers every tenant call needs")
    );
    assert_eq!(tenant.method, None);
    assert!(json_body.has_body);
    assert_eq!(
        coded(&list.warnings),
        vec![(
            "request_template.parse".to_owned(),
            args(&[("path", BROKEN)])
        )]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_template_read_returns_the_snippet_headers_in_order() {
    let w = workspace_w().await;
    let s = snippet_of(w.engine().template_read(TENANT_HEADERS).await.unwrap());
    assert_eq!(
        rows(&s.headers),
        vec![
            row("X-Tenant", "{{tenant}}", true),
            row("x-request-source", "sendrook", true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_idle_engine_lists_nothing_and_unknown_path_is_not_found() {
    let m = M::new();
    assert_eq!(
        m.engine.templates().await.unwrap(),
        TemplateList {
            workspace: None,
            items: vec![],
            warnings: vec![],
        }
    );
    let w = workspace_w().await;
    let path = "templates/none.req.yaml";
    assert_eq!(
        fail(w.engine().template_read(path).await),
        (
            "request_template.not_found".to_owned(),
            args(&[("path", path)])
        )
    );
}

// ---------------------------------------------------------------- engine: save

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_saves_the_draft_as_a_new_request() {
    let w = workspace_w().await;
    let e = w.engine();
    e.edit_request(
        w.list_orders,
        RequestEdit::Params(vec![
            KeyValue::new("page", "{{page}}"),
            KeyValue::new("api_key", "k-1"),
            KeyValue::new("sort", "desc"),
        ]),
    )
    .await
    .unwrap();
    e.edit_request(
        w.list_orders,
        RequestEdit::Scripts(Scripts {
            pre_request: "pm.variables.set(\"x\", \"1\");".into(),
            ..Scripts::default()
        }),
    )
    .await
    .unwrap();
    let draft = e.request(w.list_orders).await.unwrap().request;
    let saved = e
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    assert_eq!(saved.info.name, "Orders page");
    let t = read_request(e, &saved.info.path).await;
    assert_eq!(t.name, "Orders page");
    assert_eq!(t.url, "{{baseUrl}}/orders");
    assert_eq!(keys(&t.params), vec!["page", "api_key", "sort"]);
    assert_eq!(value(&t.params, "sort"), "desc");
    assert_ne!(t.id, w.list_orders);
    assert_eq!(t.scripts, draft.scripts);
    assert_eq!(t.assertions, draft.assertions);
    let files: Vec<String> = w.template_files().into_keys().collect();
    assert!(
        files
            .iter()
            .all(|f| f.ends_with(".req.yaml") || f.ends_with(".snippet.yaml")),
        "no example beside the template: {files:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_literal_credentials_are_left_out_with_a_warning_each() {
    let w = workspace_w().await;
    let e = w.engine();
    let saved = e
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    let t = read_request(e, &saved.info.path).await;
    assert_eq!(value(&t.headers, "Authorization"), "");
    assert_eq!(value(&t.headers, "Accept"), "application/json");
    assert_eq!(value(&t.params, "api_key"), "");
    match &t.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "{{token}}"),
        other => panic!("auth: {other:?}"),
    }
    let mut dropped: Vec<(String, BTreeMap<String, String>)> = coded(&saved.warnings);
    dropped.sort();
    let mut want = vec![
        (
            "request_template.credential_dropped".to_owned(),
            args(&[("location", "header Authorization")]),
        ),
        (
            "request_template.credential_dropped".to_owned(),
            args(&[("location", "query api_key")]),
        ),
    ];
    want.sort();
    assert_eq!(dropped, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_basic_password_is_left_out() {
    let w = workspace_w().await;
    let e = w.engine();
    let saved = e
        .template_save_from_request(w.login, "Login", false)
        .await
        .unwrap();
    let t = read_request(e, &saved.info.path).await;
    match &t.auth {
        Auth::Basic(b) => {
            assert_eq!(b.username, "ada");
            assert_eq!(b.password, "");
        }
        other => panic!("auth: {other:?}"),
    }
    assert!(
        has(
            &saved.warnings,
            "request_template.credential_dropped",
            &[("location", "auth password")]
        ),
        "{:?}",
        coded(&saved.warnings)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_source_request_and_draft_are_untouched() {
    let w = workspace_w().await;
    let e = w.engine();
    e.edit_request(
        w.list_orders,
        RequestEdit::Url("{{baseUrl}}/orders/v2".into()),
    )
    .await
    .unwrap();
    let file = w.bytes(LIST_ORDERS_FILE);
    let draft = e.request(w.list_orders).await.unwrap();
    e.template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    assert_eq!(w.bytes(LIST_ORDERS_FILE), file);
    assert_eq!(e.request(w.list_orders).await.unwrap(), draft);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_existing_name_bad_name_and_unknown_request_are_refused() {
    let w = workspace_w().await;
    let e = w.engine();
    let first = e
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    assert_eq!(
        fail(
            e.template_save_from_request(w.list_orders, "Orders page", false)
                .await
        ),
        (
            "request_template.exists".to_owned(),
            args(&[("name", "Orders page")])
        )
    );
    let again = e
        .template_save_from_request(w.list_orders, "Orders page", true)
        .await
        .unwrap();
    assert_eq!(again.info.path, first.info.path);
    assert_eq!(
        fail(
            e.template_save_from_request(w.list_orders, "  ", false)
                .await
        )
        .0,
        "request_template.name_invalid"
    );
    assert_eq!(
        fail(
            e.template_save_from_request(Id::new(), "Ghost", false)
                .await
        )
        .0,
        "engine.not_found"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_snippet_save_leaves_out_literal_credentials() {
    let w = workspace_w().await;
    let e = w.engine();
    let saved = e
        .snippet_save(
            "Auth headers",
            snippet(
                "Auth headers",
                vec![
                    KeyValue::new("Authorization", "Bearer x1"),
                    KeyValue::new("X-Trace", "{{trace}}"),
                ],
                None,
            ),
            false,
        )
        .await
        .unwrap();
    assert_eq!(saved.info.path, "templates/auth-headers.snippet.yaml");
    let s = snippet_of(e.template_read(&saved.info.path).await.unwrap());
    assert_eq!(value(&s.headers, "Authorization"), "");
    assert_eq!(value(&s.headers, "X-Trace"), "{{trace}}");
    assert!(
        has(
            &saved.warnings,
            "request_template.credential_dropped",
            &[("location", "header Authorization")]
        ),
        "{:?}",
        coded(&saved.warnings)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_body_only_snippet_and_disabled_headers_are_kept() {
    let w = workspace_w().await;
    let e = w.engine();
    let saved = e
        .snippet_save("Body", snippet("Body", vec![], Some("{\"a\":1}")), false)
        .await
        .unwrap();
    assert!(saved.info.has_body);
    assert_eq!(saved.info.headers, 0);
    let mut off = KeyValue::new("X-Off", "1");
    off.enabled = false;
    let saved = e
        .snippet_save("Off", snippet("Off", vec![off], None), false)
        .await
        .unwrap();
    assert!(w.text(&saved.info.path).contains("enabled: false"));
    let s = snippet_of(e.template_read(&saved.info.path).await.unwrap());
    assert_eq!(rows(&s.headers), vec![row("X-Off", "1", false)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_empty_snippet_is_refused() {
    let w = workspace_w().await;
    let e = w.engine();
    for body in [None, Some("")] {
        assert_eq!(
            fail(
                e.snippet_save("Empty", snippet("Empty", vec![], body), false)
                    .await
            ),
            (
                "request_template.snippet_empty".to_owned(),
                args(&[("name", "Empty")])
            ),
            "body {body:?}"
        );
    }
}

// ---------------------------------------------------------------- engine: use

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_new_request_from_a_template_lands_first_in_the_folder() {
    let w = workspace_w().await;
    let e = w.engine();
    let template = read_request(e, PAGINATED_GET).await;
    let (id, tree) = e
        .create_request_from_template(ParentRef::Folder(w.admin), PAGINATED_GET, None, Some(0))
        .await
        .unwrap();
    assert_ne!(id, template.id);
    let admin = node(&tree.nodes, w.admin).expect("Admin in the tree");
    assert_eq!(admin.children[0].id, id);
    assert_eq!(admin.children[0].name, "Paginated GET");
    let made = e.request(id).await.unwrap().request;
    assert_eq!(made.url, template.url);
    assert_eq!(rows(&made.params), rows(&template.params));
    assert_eq!(rows(&made.headers), rows(&template.headers));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_the_new_request_is_saved_to_disk() {
    let w = workspace_w().await;
    w.engine()
        .create_request_from_template(ParentRef::Folder(w.admin), PAGINATED_GET, None, Some(0))
        .await
        .unwrap();
    assert!(
        w.file("collections/shop/admin/paginated-get.req.yaml")
            .is_file()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_a_second_request_gets_its_own_name_and_id() {
    let w = workspace_w().await;
    let e = w.engine();
    let template = read_request(e, PAGINATED_GET).await;
    let version = format_version(&w);
    let (first, _) = e
        .create_request_from_template(ParentRef::Folder(w.admin), PAGINATED_GET, None, Some(0))
        .await
        .unwrap();
    let (second, tree) = e
        .create_request_from_template(
            ParentRef::Folder(w.admin),
            PAGINATED_GET,
            Some("Page 2"),
            None,
        )
        .await
        .unwrap();
    assert_ne!(second, first);
    assert_ne!(second, template.id);
    assert_eq!(node(&tree.nodes, second).expect("in tree").name, "Page 2");
    assert_eq!(format_version(&w), version);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_snippets_missing_paths_and_idle_engines_are_refused() {
    let w = workspace_w().await;
    let e = w.engine();
    let parent = ParentRef::Collection(w.shop);
    assert_eq!(
        fail(
            e.create_request_from_template(parent, TENANT_HEADERS, None, None)
                .await
        ),
        (
            "request_template.not_request".to_owned(),
            args(&[("path", TENANT_HEADERS)])
        )
    );
    assert_eq!(
        fail(
            e.create_request_from_template(parent, "templates/none.req.yaml", None, None)
                .await
        )
        .0,
        "request_template.not_found"
    );
    let idle = M::new();
    assert_eq!(
        fail(
            idle.engine
                .create_request_from_template(ParentRef::Workspace, PAGINATED_GET, None, None)
                .await
        )
        .0,
        "engine.no_workspace"
    );
}

/// `List orders` with headers `Accept`, enabled `x-tenant: old`, disabled
/// `X-Tenant: other`, `Authorization`, saved.
async fn with_tenant_headers(w: &W) {
    let mut other = KeyValue::new("X-Tenant", "other");
    other.enabled = false;
    let e = w.engine();
    e.edit_request(
        w.list_orders,
        RequestEdit::Headers(vec![
            KeyValue::new("Accept", "application/json"),
            KeyValue::new("x-tenant", "old"),
            other,
            KeyValue::new("Authorization", "Bearer live-123"),
        ]),
    )
    .await
    .unwrap();
    e.save_request(w.list_orders).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_insert_snippet_replaces_enabled_headers_in_place() {
    let w = workspace_w().await;
    with_tenant_headers(&w).await;
    let draft = w
        .engine()
        .insert_snippet(w.list_orders, TENANT_HEADERS)
        .await
        .unwrap();
    assert!(draft.dirty);
    assert_eq!(
        rows(&draft.request.headers),
        vec![
            row("Accept", "application/json", true),
            row("X-Tenant", "{{tenant}}", true),
            row("X-Tenant", "other", false),
            row("Authorization", "Bearer live-123", true),
            row("x-request-source", "sendrook", true),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_file_changes_only_on_save() {
    let w = workspace_w().await;
    with_tenant_headers(&w).await;
    let before = w.bytes(LIST_ORDERS_FILE);
    let e = w.engine();
    e.insert_snippet(w.list_orders, TENANT_HEADERS)
        .await
        .unwrap();
    assert_eq!(w.bytes(LIST_ORDERS_FILE), before);
    e.save_request(w.list_orders).await.unwrap();
    assert_ne!(w.bytes(LIST_ORDERS_FILE), before);
    assert!(w.text(LIST_ORDERS_FILE).contains("x-request-source"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_body_only_snippet_and_unknown_request_are_refused() {
    let w = workspace_w().await;
    let e = w.engine();
    assert_eq!(
        fail(e.insert_snippet(w.list_orders, JSON_BODY).await),
        (
            "request_template.no_headers".to_owned(),
            args(&[("path", JSON_BODY)])
        )
    );
    assert_eq!(
        fail(e.insert_snippet(Id::new(), TENANT_HEADERS).await).0,
        "engine.not_found"
    );
}
