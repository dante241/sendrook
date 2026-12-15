// Templates and snippets of workspace W through the engine: list and read, save a
// request draft as a template without its credentials, save snippets, create a request
// from a template and insert a snippet's headers into a draft. Change events are tested
// with the real watcher in `templates_watch`.

use std::fs;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Auth, Diagnostic, Id, KeyValue, NewItem, ParentRef, Request, RequestEdit, RequestKind,
    SnippetDef, TemplateContent, TemplateInfo, TemplateKind, TreeNode, WorkspaceTree, to_yaml,
};

use crate::templates_support::{M, W, workspace_w};

fn arg(e: &EngineError, key: &str) -> Option<String> {
    e.args().get(key).cloned()
}

fn dropped(warnings: &[Diagnostic]) -> Vec<String> {
    let mut got: Vec<String> = warnings
        .iter()
        .map(|d| {
            assert_eq!(d.code, "request_template.credential_dropped", "{d:?}");
            d.args.get("location").cloned().unwrap_or_default()
        })
        .collect();
    got.sort();
    got
}

fn header<'a>(rows: &'a [KeyValue], key: &str) -> &'a KeyValue {
    rows.iter()
        .find(|kv| kv.key == key)
        .unwrap_or_else(|| panic!("no row {key} in {rows:?}"))
}

fn kv(key: &str, value: &str, enabled: bool) -> (String, String, bool) {
    (key.to_owned(), value.to_owned(), enabled)
}

fn rows(rows: &[KeyValue]) -> Vec<(String, String, bool)> {
    rows.iter()
        .map(|r| (r.key.clone(), r.value.clone(), r.enabled))
        .collect()
}

fn item<'a>(items: &'a [TemplateInfo], name: &str) -> &'a TemplateInfo {
    items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no template {name} in {items:?}"))
}

async fn request_template(engine: &Engine, path: &str) -> Request {
    match engine.template_read(path).await.unwrap() {
        TemplateContent::Request { request } => request,
        other => panic!("not a request template: {other:?}"),
    }
}

async fn snippet(engine: &Engine, path: &str) -> SnippetDef {
    match engine.template_read(path).await.unwrap() {
        TemplateContent::Snippet { snippet } => snippet,
        other => panic!("not a snippet: {other:?}"),
    }
}

fn node(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            node(&n.children, id)
        }
    })
}

fn admin_node(tree: &WorkspaceTree, w: &W) -> TreeNode {
    node(&tree.nodes, w.admin).expect("folder Admin").clone()
}

/// `List orders` with an unsaved draft adding param `sort=desc`.
async fn orders_draft(w: &W) -> Vec<KeyValue> {
    let engine = w.engine();
    let mut params = engine.request(w.list_orders).await.unwrap().request.params;
    params.push(KeyValue::new("sort", "desc"));
    let draft = engine
        .edit_request(w.list_orders, RequestEdit::Params(params.clone()))
        .await
        .unwrap();
    assert!(draft.dirty);
    params
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_templates_lists_w_sorted_by_name_with_the_parse_warning() {
    let w = workspace_w().await;
    let list = w.engine().templates().await.unwrap();
    assert_eq!(list.workspace.as_deref(), Some("Shop"));
    let names: Vec<&str> = list.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["JSON body", "Paginated GET", "Tenant headers"]);

    let paginated = item(&list.items, "Paginated GET");
    assert_eq!(paginated.kind, TemplateKind::Request);
    assert_eq!(paginated.path, W::PAGINATED_GET);
    assert_eq!(paginated.method.as_deref(), Some("GET"));
    assert_eq!(
        paginated.url.as_deref(),
        Some("{{baseUrl}}/items?page={{page}}&per_page=50")
    );
    assert_eq!(paginated.request_kind, Some(RequestKind::Http));
    assert_eq!(paginated.headers, 1);

    let tenant = item(&list.items, "Tenant headers");
    assert_eq!(tenant.kind, TemplateKind::Snippet);
    assert_eq!(tenant.path, W::TENANT_HEADERS);
    assert_eq!(tenant.headers, 2);
    assert_eq!(
        tenant.description.as_deref(),
        Some("Headers every tenant call needs")
    );
    assert_eq!(tenant.method, None);

    let json = item(&list.items, "JSON body");
    assert_eq!(json.kind, TemplateKind::Snippet);
    assert!(json.has_body);

    assert_eq!(list.warnings.len(), 1, "{:?}", list.warnings);
    assert_eq!(list.warnings[0].code, "request_template.parse");
    assert_eq!(
        list.warnings[0].args.get("path").map(String::as_str),
        Some(W::BROKEN)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_templates_sort_by_name_ignoring_case_then_by_path_not_by_path_alone() {
    let w = workspace_w().await;
    // Name order contradicts path order; `banana` sorts before `JSON body` only when
    // case is ignored; the two aardvarks tie on name and fall back to their paths.
    for (path, name) in [
        ("templates/zz-last.req.yaml", "Aardvark"),
        ("templates/yy.req.yaml", "banana"),
        ("templates/zy.req.yaml", "aardvark"),
    ] {
        let request = Request::new_of_kind(name, RequestKind::Http);
        fs::write(w.root.join(path), to_yaml(&request).unwrap()).unwrap();
    }
    let list = w.engine().templates().await.unwrap();
    let got: Vec<(&str, &str)> = list
        .items
        .iter()
        .map(|i| (i.name.as_str(), i.path.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("aardvark", "templates/zy.req.yaml"),
            ("Aardvark", "templates/zz-last.req.yaml"),
            ("banana", "templates/yy.req.yaml"),
            ("JSON body", W::JSON_BODY),
            ("Paginated GET", W::PAGINATED_GET),
            ("Tenant headers", W::TENANT_HEADERS),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_template_read_returns_the_snippet_with_its_headers_in_order() {
    let w = workspace_w().await;
    let s = snippet(w.engine(), W::TENANT_HEADERS).await;
    assert_eq!(s.name, "Tenant headers");
    assert_eq!(
        rows(&s.headers),
        [
            kv("X-Tenant", "{{tenant}}", true),
            kv("x-request-source", "sendrook", true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_idle_engine_lists_nothing_and_a_missing_path_is_not_found() {
    let m = M::new();
    let list = m.engine.templates().await.unwrap();
    assert_eq!(list.workspace, None);
    assert!(list.items.is_empty());
    assert!(list.warnings.is_empty());

    let w = workspace_w().await;
    let e = w
        .engine()
        .template_read("templates/none.req.yaml")
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.not_found");
    assert_eq!(arg(&e, "path").as_deref(), Some("templates/none.req.yaml"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_template_from_the_unsaved_draft_gets_its_params_and_a_new_id() {
    let w = workspace_w().await;
    let engine = w.engine();
    let params = orders_draft(&w).await;
    assert_eq!(
        params.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        ["page", "api_key", "sort"]
    );
    let draft = engine.request(w.list_orders).await.unwrap().request;

    let saved = engine
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    assert_eq!(saved.info.path, "templates/orders-page.req.yaml");
    assert!(w.root.join("templates/orders-page.req.yaml").is_file());

    let t = request_template(engine, "templates/orders-page.req.yaml").await;
    assert_eq!(t.name, "Orders page");
    assert_eq!(t.url, "{{baseUrl}}/orders");
    assert_eq!(
        t.params.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        ["page", "api_key", "sort"]
    );
    assert_eq!(header(&t.params, "sort").value, "desc");
    assert_ne!(t.id, w.list_orders);
    assert_eq!(t.scripts, draft.scripts);
    assert_eq!(t.assertions, draft.assertions);

    let examples: Vec<String> = fs::read_dir(w.root.join("templates"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".example."))
        .collect();
    assert!(examples.is_empty(), "{examples:?}");
    // A request holds no examples field; none may ride along as an unknown key.
    assert!(!t.extra.contains_key("examples"), "{:?}", t.extra);
    let text = fs::read_to_string(w.root.join("templates/orders-page.req.yaml")).unwrap();
    assert!(!text.contains("example"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_credentials_are_dropped_with_a_warning_each_and_the_rest_kept() {
    let w = workspace_w().await;
    let engine = w.engine();
    orders_draft(&w).await;
    let saved = engine
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();
    assert_eq!(
        dropped(&saved.warnings),
        ["header Authorization", "query api_key"]
    );

    let t = request_template(engine, "templates/orders-page.req.yaml").await;
    assert_eq!(header(&t.headers, "Authorization").value, "");
    assert_eq!(header(&t.headers, "Accept").value, "application/json");
    assert_eq!(header(&t.params, "api_key").value, "");
    assert_eq!(header(&t.params, "page").value, "{{page}}");
    match &t.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "{{token}}"),
        other => panic!("auth {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_basic_auth_password_is_dropped() {
    let w = workspace_w().await;
    let engine = w.engine();
    let saved = engine
        .template_save_from_request(w.login, "Login", false)
        .await
        .unwrap();
    assert_eq!(dropped(&saved.warnings), ["auth password"]);
    let t = request_template(engine, &saved.info.path).await;
    match &t.auth {
        Auth::Basic(b) => {
            assert_eq!(b.username, "ada");
            assert_eq!(b.password, "");
        }
        other => panic!("auth {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_request_file_and_draft_are_unchanged_by_the_save() {
    let w = workspace_w().await;
    let engine = w.engine();
    let file = w.root.join("collections/shop/list-orders.req.yaml");
    let bytes = fs::read(&file).unwrap();
    orders_draft(&w).await;
    let before = engine.request(w.list_orders).await.unwrap();

    engine
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();

    assert_eq!(engine.request(w.list_orders).await.unwrap(), before);
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_existing_name_blank_name_and_unknown_request_are_refused() {
    let w = workspace_w().await;
    let engine = w.engine();
    engine
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap();

    let e = engine
        .template_save_from_request(w.list_orders, "Orders page", false)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.exists");
    assert_eq!(arg(&e, "name").as_deref(), Some("Orders page"));

    orders_draft(&w).await;
    engine
        .template_save_from_request(w.list_orders, "Orders page", true)
        .await
        .unwrap();
    let t = request_template(engine, "templates/orders-page.req.yaml").await;
    assert!(t.params.iter().any(|p| p.key == "sort"), "not overwritten");

    let e = engine
        .template_save_from_request(w.list_orders, "  ", false)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.name_invalid");

    let e = engine
        .template_save_from_request(Id::new(), "Other", false)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "engine.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_snippet_drops_the_authorization_value_and_keeps_variables() {
    let w = workspace_w().await;
    let engine = w.engine();
    let def = SnippetDef {
        name: "Auth headers".into(),
        description: None,
        headers: vec![
            KeyValue::new("Authorization", "Bearer x1"),
            KeyValue::new("X-Trace", "{{trace}}"),
        ],
        body: None,
    };
    let saved = engine
        .snippet_save("Auth headers", def, false)
        .await
        .unwrap();
    assert_eq!(saved.info.path, "templates/auth-headers.snippet.yaml");
    assert!(w.root.join("templates/auth-headers.snippet.yaml").is_file());
    assert_eq!(dropped(&saved.warnings), ["header Authorization"]);

    let s = snippet(engine, "templates/auth-headers.snippet.yaml").await;
    assert_eq!(header(&s.headers, "Authorization").value, "");
    assert_eq!(header(&s.headers, "X-Trace").value, "{{trace}}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_body_only_snippet_and_disabled_header_are_saved() {
    let w = workspace_w().await;
    let engine = w.engine();
    let body_only = SnippetDef {
        name: "Small body".into(),
        description: None,
        headers: vec![],
        body: Some("{\"a\":1}".into()),
    };
    let saved = engine
        .snippet_save("Small body", body_only, false)
        .await
        .unwrap();
    assert_eq!(saved.info.kind, TemplateKind::Snippet);
    assert!(saved.info.has_body);
    assert_eq!(saved.info.headers, 0);
    assert!(
        saved.info.path.starts_with("templates/"),
        "{}",
        saved.info.path
    );
    assert!(w.root.join(&saved.info.path).is_file());
    assert_eq!(
        snippet(engine, &saved.info.path).await.body.as_deref(),
        Some("{\"a\":1}")
    );

    let mut off = KeyValue::new("X-Debug", "1");
    off.enabled = false;
    let with_off = SnippetDef {
        name: "Debug off".into(),
        description: None,
        headers: vec![off],
        body: None,
    };
    let saved = engine
        .snippet_save("Debug off", with_off, false)
        .await
        .unwrap();
    let text = fs::read_to_string(w.root.join(&saved.info.path)).unwrap();
    assert!(text.contains("enabled: false"), "{text}");
    let s = snippet(engine, &saved.info.path).await;
    assert_eq!(rows(&s.headers), [kv("X-Debug", "1", false)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_snippet_without_headers_or_body_is_empty() {
    let w = workspace_w().await;
    let engine = w.engine();
    for body in [None, Some(String::new())] {
        let def = SnippetDef {
            name: "Nothing".into(),
            description: None,
            headers: vec![],
            body,
        };
        let e = engine
            .snippet_save("Nothing", def, false)
            .await
            .unwrap_err();
        assert_eq!(e.code(), "request_template.snippet_empty");
        assert_eq!(arg(&e, "name").as_deref(), Some("Nothing"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_b_request_from_template_stands_first_in_admin_with_a_new_id() {
    let w = workspace_w().await;
    let engine = w.engine();
    let (existing, _) = engine
        .create_item(
            ParentRef::Folder(w.admin),
            NewItem::Request,
            "Existing",
            None,
        )
        .await
        .unwrap();
    let template = request_template(engine, W::PAGINATED_GET).await;

    let (id, tree) = engine
        .create_request_from_template(ParentRef::Folder(w.admin), W::PAGINATED_GET, None, Some(0))
        .await
        .unwrap();
    let admin = admin_node(&tree, &w);
    let ids: Vec<Id> = admin.children.iter().map(|c| c.id).collect();
    assert_eq!(ids, [id, existing]);
    assert_eq!(admin.children[0].name, "Paginated GET");
    assert_ne!(id, template.id);

    let r = engine.request(id).await.unwrap().request;
    assert_eq!(r.name, "Paginated GET");
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, template.url);
    assert_eq!(rows(&r.params), rows(&template.params));
    assert_eq!(rows(&r.headers), rows(&template.headers));

    assert!(
        w.root
            .join("collections/shop/admin/paginated-get.req.yaml")
            .is_file()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_second_request_is_named_and_gets_another_id() {
    let w = workspace_w().await;
    let engine = w.engine();
    let template = request_template(engine, W::PAGINATED_GET).await;
    let version_before = format_version(&w);
    let (first, _) = engine
        .create_request_from_template(ParentRef::Folder(w.admin), W::PAGINATED_GET, None, Some(0))
        .await
        .unwrap();
    let (second, tree) = engine
        .create_request_from_template(
            ParentRef::Folder(w.admin),
            W::PAGINATED_GET,
            Some("Page 2"),
            None,
        )
        .await
        .unwrap();
    assert_ne!(second, first);
    assert_ne!(second, template.id);
    assert_eq!(engine.request(second).await.unwrap().request.name, "Page 2");
    assert_eq!(
        node(&tree.nodes, second).expect("Page 2 in tree").name,
        "Page 2"
    );

    assert_eq!(format_version(&w), version_before);
}

/// The `format_version:` line of W's `sendrook.yaml`.
fn format_version(w: &W) -> String {
    let manifest = fs::read_to_string(w.root.join("sendrook.yaml")).unwrap();
    manifest
        .lines()
        .find(|l| l.starts_with("format_version:"))
        .unwrap_or_else(|| panic!("no format_version in {manifest}"))
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_snippet_missing_path_and_idle_engine_are_refused() {
    let w = workspace_w().await;
    let engine = w.engine();
    let e = engine
        .create_request_from_template(ParentRef::Folder(w.admin), W::TENANT_HEADERS, None, None)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.not_request");
    assert_eq!(arg(&e, "path").as_deref(), Some(W::TENANT_HEADERS));

    let e = engine
        .create_request_from_template(
            ParentRef::Folder(w.admin),
            "templates/none.req.yaml",
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.not_found");
    assert_eq!(arg(&e, "path").as_deref(), Some("templates/none.req.yaml"));

    let m = M::new();
    let e = m
        .engine
        .create_request_from_template(ParentRef::Workspace, W::PAGINATED_GET, None, None)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "engine.no_workspace");
}

/// `List orders` saved with headers: `X-Tenant: other` (off), `Accept`,
/// `x-tenant: old` (on), `Authorization`.
async fn tenant_rows(w: &W) {
    let engine = w.engine();
    let mut off = KeyValue::new("X-Tenant", "other");
    off.enabled = false;
    engine
        .edit_request(
            w.list_orders,
            RequestEdit::Headers(vec![
                off,
                KeyValue::new("Accept", "application/json"),
                KeyValue::new("x-tenant", "old"),
                KeyValue::new("Authorization", "Bearer live-123"),
            ]),
        )
        .await
        .unwrap();
    engine.save_request(w.list_orders).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_snippet_headers_replace_the_enabled_row_in_place_and_append_the_rest() {
    let w = workspace_w().await;
    tenant_rows(&w).await;
    let draft = w
        .engine()
        .insert_snippet(w.list_orders, W::TENANT_HEADERS)
        .await
        .unwrap();
    assert!(draft.dirty);
    assert_eq!(
        rows(&draft.request.headers),
        [
            kv("X-Tenant", "other", false),
            kv("Accept", "application/json", true),
            kv("X-Tenant", "{{tenant}}", true),
            kv("Authorization", "Bearer live-123", true),
            kv("x-request-source", "sendrook", true),
        ]
    );
    assert_eq!(
        w.engine()
            .request(w.list_orders)
            .await
            .unwrap()
            .request
            .headers,
        draft.request.headers
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_request_file_changes_only_on_save() {
    let w = workspace_w().await;
    let engine = w.engine();
    tenant_rows(&w).await;
    let file = w.root.join("collections/shop/list-orders.req.yaml");
    let bytes = fs::read(&file).unwrap();
    engine
        .insert_snippet(w.list_orders, W::TENANT_HEADERS)
        .await
        .unwrap();
    assert_eq!(fs::read(&file).unwrap(), bytes);
    engine.save_request(w.list_orders).await.unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("x-request-source"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_body_only_snippet_and_unknown_request_are_refused() {
    let w = workspace_w().await;
    let engine = w.engine();
    let e = engine
        .insert_snippet(w.list_orders, W::JSON_BODY)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "request_template.no_headers");
    assert_eq!(arg(&e, "path").as_deref(), Some(W::JSON_BODY));

    let e = engine
        .insert_snippet(Id::new(), W::TENANT_HEADERS)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "engine.not_found");
}
