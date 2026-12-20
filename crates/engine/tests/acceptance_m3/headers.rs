//! AC-10: inherited headers (D7) — order, overrides, tombstones, origins on the
//! wire and in `SentRequest`, redirects, `inherited_headers` states.

use sendrook_model::{HeaderOriginKind, Id, InheritedState, Item, SentRequest};

use crate::m3::common::{
    Fx, Reply, collection, environment, folder, kv, kv_off, request, sent_header, sent_values,
    serve, serve_ok, var, workspace,
};

/// Collection "Users" (headers `col`) → folder "Auth" (headers `fol`) → request "In"
/// (headers `req`); plus request "Out" directly in the collection.
struct Tree {
    fx: Fx,
    server: crate::m3::common::Server,
    col: Id,
    fol: Id,
    inside: Id,
    outside: Id,
}

async fn tree(
    col: Vec<sendrook_model::KeyValue>,
    fol: Vec<sendrook_model::KeyValue>,
    req: Vec<sendrook_model::KeyValue>,
) -> Tree {
    let server = serve_ok();
    let mut inside = request("In", "GET", &format!("{}/in", server.base));
    inside.headers = req;
    let outside = request("Out", "GET", &format!("{}/out", server.base));
    let (inside_id, outside_id) = (inside.id, outside.id);
    let mut f = folder("Auth", vec![Item::Request(inside)]);
    f.headers = fol;
    let fol_id = f.id;
    let mut c = collection("Users", vec![Item::Folder(f), Item::Request(outside)]);
    c.headers = col;
    let col_id = c.id;
    let fx = Fx::open(&workspace(vec![c])).await;
    Tree {
        fx,
        server,
        col: col_id,
        fol: fol_id,
        inside: inside_id,
        outside: outside_id,
    }
}

const USER: &[&str] = &["x-tenant", "accept-language", "x-trace", "x-req", "x-multi"];

/// User headers of `sent` (name, value) in wire order.
fn user_headers(sent: &SentRequest) -> Vec<(String, String)> {
    sent.headers
        .iter()
        .filter(|h| USER.contains(&h.name.to_ascii_lowercase().as_str()))
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

#[tokio::test]
async fn ac10_a_ancestor_rows_first_then_request_with_origins() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![kv("X-Trace", "f")],
        vec![kv("X-Req", "r")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    let names: Vec<String> = user_headers(&sent).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["X-Tenant", "Accept-Language", "X-Trace", "X-Req"]);

    let o = &sent_header(&sent, "X-Tenant").origin;
    assert!(matches!(o.kind, HeaderOriginKind::Collection));
    assert_eq!(o.id, Some(t.col));
    assert_eq!(o.name.as_deref(), Some("Users"));
    assert!(matches!(
        sent_header(&sent, "Accept-Language").origin.kind,
        HeaderOriginKind::Collection
    ));
    let o = &sent_header(&sent, "X-Trace").origin;
    assert!(matches!(o.kind, HeaderOriginKind::Folder));
    assert_eq!(o.id, Some(t.fol));
    assert_eq!(o.name.as_deref(), Some("Auth"));
    let o = &sent_header(&sent, "X-Req").origin;
    assert!(matches!(o.kind, HeaderOriginKind::Request));
    assert_eq!(o.id, Some(t.inside));
    assert_eq!(o.name.as_deref(), Some("In"));

    let wire: Vec<String> = t
        .server
        .last()
        .headers
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| USER.contains(&k.to_ascii_lowercase().as_str()))
        .collect();
    assert_eq!(wire, ["X-Tenant", "Accept-Language", "X-Trace", "X-Req"]);
}

#[tokio::test]
async fn ac10_b_request_row_replaces_case_insensitively() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![],
        vec![kv("x-tenant", "beta")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert_eq!(sent_values(&sent, "x-tenant"), ["beta"]);
    let h = sent_header(&sent, "x-tenant");
    assert_eq!(h.name, "x-tenant");
    assert!(matches!(h.origin.kind, HeaderOriginKind::Request));
    let names: Vec<String> = user_headers(&sent).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        ["Accept-Language", "x-tenant"],
        "request rows come last"
    );
    assert_eq!(t.server.last().header_all("x-tenant"), ["beta"]);
}

#[tokio::test]
async fn ac10_c_disabled_rows_are_tombstones() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![kv_off("X-Tenant", "")],
        vec![kv_off("Accept-Language", "")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert!(
        sent_values(&sent, "accept-language").is_empty(),
        "{:?}",
        sent.headers
    );
    assert!(
        sent_values(&sent, "x-tenant").is_empty(),
        "{:?}",
        sent.headers
    );
    assert!(t.server.last().header("accept-language").is_none());
    assert!(t.server.last().header("x-tenant").is_none());

    let (_, sent, _) = t.fx.ok(t.outside).await;
    assert_eq!(sent_values(&sent, "x-tenant"), ["acme"]);
    assert_eq!(t.server.last().header("x-tenant").as_deref(), Some("acme"));
}

#[tokio::test]
async fn ac10_d_inner_folder_beats_outer_and_folder_beats_collection() {
    let server = serve_ok();
    let r = request("R", "GET", &server.base);
    let id = r.id;
    let mut inner = folder("Inner", vec![Item::Request(r)]);
    inner.headers = vec![kv("X-Trace", "inner")];
    let inner_id = inner.id;
    let mut outer = folder("Outer", vec![Item::Folder(inner)]);
    outer.headers = vec![kv("X-Trace", "outer"), kv("X-Tenant", "folder")];
    let mut c = collection("C", vec![Item::Folder(outer)]);
    c.headers = vec![kv("X-Tenant", "collection")];
    let fx = Fx::open(&workspace(vec![c])).await;
    let (_, sent, _) = fx.ok(id).await;
    assert_eq!(sent_values(&sent, "x-trace"), ["inner"]);
    assert_eq!(sent_header(&sent, "x-trace").origin.id, Some(inner_id));
    assert_eq!(sent_values(&sent, "x-tenant"), ["folder"]);
    assert!(matches!(
        sent_header(&sent, "x-tenant").origin.kind,
        HeaderOriginKind::Folder
    ));
}

#[tokio::test]
async fn ac10_e_repeated_ancestor_rows_all_sent_request_row_replaces_all() {
    let t = tree(vec![kv("X-Multi", "a"), kv("X-Multi", "b")], vec![], vec![]).await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert_eq!(sent_values(&sent, "x-multi"), ["a", "b"]);
    assert_eq!(t.server.last().header_all("x-multi"), ["a", "b"]);

    let t = tree(
        vec![kv("X-Multi", "a"), kv("X-Multi", "b")],
        vec![],
        vec![kv("X-Multi", "c")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert_eq!(sent_values(&sent, "x-multi"), ["c"]);
    assert_eq!(t.server.last().header_all("x-multi"), ["c"]);
}

#[tokio::test]
async fn ac10_f_inherited_values_interpolated_with_the_request_scope() {
    let server = serve_ok();
    let r = request("R", "GET", &server.base);
    let id = r.id;
    let mut f = folder("F", vec![Item::Request(r)]);
    f.variables = vec![var("trace", "from-folder")];
    let mut c = collection("C", vec![Item::Folder(f)]);
    c.headers = vec![kv("X-Tenant", "{{tenant}}"), kv("X-Trace", "{{trace}}")];
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var("tenant", "acme")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("x-tenant").as_deref(), Some("acme"));
    assert_eq!(hit.header("x-trace").as_deref(), Some("from-folder"));
}

#[tokio::test]
async fn ac10_g_auto_headers_are_auto_and_origins_survive_redirects() {
    let server = serve(|hit| {
        if hit.path() == "/start" {
            Reply::new(302, "").header("Location", "/final")
        } else {
            Reply::ok()
        }
    });
    let r = request("R", "GET", &format!("{}/start", server.base));
    let id = r.id;
    let mut c = collection("C", vec![Item::Request(r)]);
    c.headers = vec![kv("X-Tenant", "acme")];
    let fx = Fx::open(&workspace(vec![c])).await;
    let (_, sent, _) = fx.ok(id).await;
    assert!(sent.url.ends_with("/final"), "{}", sent.url);
    assert_eq!(server.last().path(), "/final");
    assert_eq!(server.last().header("x-tenant").as_deref(), Some("acme"));
    assert!(matches!(
        sent_header(&sent, "x-tenant").origin.kind,
        HeaderOriginKind::Collection
    ));
    let host = sent_header(&sent, "host");
    assert!(matches!(host.origin.kind, HeaderOriginKind::Auto));
    assert_eq!(host.origin.id, None);
    assert_eq!(host.origin.name, None);
    for name in ["user-agent", "accept-encoding"] {
        if let Some(h) = sent
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
        {
            assert!(matches!(h.origin.kind, HeaderOriginKind::Auto), "{name}");
        }
    }
}

#[tokio::test]
async fn ac10_g_content_length_is_auto() {
    let server = serve_ok();
    let r = crate::m3::common::raw_body(request("R", "POST", &server.base), "abc");
    let id = r.id;
    let fx = Fx::open(&workspace(vec![collection("C", vec![Item::Request(r)])])).await;
    let (_, sent, _) = fx.ok(id).await;
    let h = sent_header(&sent, "content-length");
    assert!(matches!(h.origin.kind, HeaderOriginKind::Auto));
    assert_eq!(h.value, "3");
}

#[tokio::test]
async fn ac10_h_inherited_headers_report_states() {
    let t = tree(
        vec![
            kv("X-Tenant", "acme"),
            kv("Accept-Language", "vi"),
            kv("X-Keep", "k"),
        ],
        vec![kv("X-Trace", "f"), kv_off("X-Keep", "")],
        vec![kv("x-tenant", "beta"), kv_off("Accept-Language", "")],
    )
    .await;
    let rows = t.fx.engine.inherited_headers(t.inside).await.unwrap();
    let state = |name: &str| {
        rows.iter()
            .find(|h| h.name == name)
            .unwrap_or_else(|| panic!("no inherited {name}: {rows:?}"))
    };
    assert!(matches!(
        state("X-Tenant").state,
        InheritedState::Overridden
    ));
    assert!(matches!(
        state("Accept-Language").state,
        InheritedState::Suppressed
    ));
    assert!(matches!(state("X-Keep").state, InheritedState::Suppressed));
    assert!(matches!(state("X-Trace").state, InheritedState::Active));
    assert_eq!(state("X-Trace").value, "f");
    assert!(matches!(
        state("X-Trace").origin.kind,
        HeaderOriginKind::Folder
    ));
    assert_eq!(state("X-Tenant").origin.name.as_deref(), Some("Users"));
    let names: Vec<&str> = rows.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(
        names,
        ["X-Tenant", "Accept-Language", "X-Keep", "X-Trace"],
        "ancestor order"
    );

    let rows = t.fx.engine.inherited_headers(t.outside).await.unwrap();
    assert!(
        rows.iter()
            .all(|h| matches!(h.state, InheritedState::Active)),
        "{rows:?}"
    );
}
