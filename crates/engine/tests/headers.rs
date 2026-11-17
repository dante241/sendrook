//! T18: header inheritance (D7) — `headers::merge_headers`, the wire through
//! `execute`, and `Engine::inherited_headers`.
//!
//! Clauses: AC-10.a, AC-10.b, AC-10.c, AC-10.d, AC-10.f, AC-10.h.

#[path = "acceptance_m3/common.rs"]
mod common;

use sendrook_engine::headers::merge_headers;
use sendrook_model::{
    EnvironmentSelection, HeaderOrigin, HeaderOriginKind, Id, InheritedHeader, InheritedState,
    Item, KeyValue, SendContext, SentRequest,
};

use common::{
    Fx, Server, collection, environment, folder, kv, kv_off, request, sent_header, serve_ok, var,
    workspace,
};

// ---------------------------------------------------------------- pure merge

fn origin(kind: HeaderOriginKind, name: &str) -> HeaderOrigin {
    HeaderOrigin {
        kind,
        id: Some(Id::new()),
        name: Some(name.to_owned()),
    }
}

/// Collection "Users", folder "Outer", folder "Inner", request "R".
struct Origins {
    col: HeaderOrigin,
    outer: HeaderOrigin,
    inner: HeaderOrigin,
    req: HeaderOrigin,
}

fn origins() -> Origins {
    Origins {
        col: origin(HeaderOriginKind::Collection, "Users"),
        outer: origin(HeaderOriginKind::Folder, "Outer"),
        inner: origin(HeaderOriginKind::Folder, "Inner"),
        req: origin(HeaderOriginKind::Request, "R"),
    }
}

fn pairs(rows: &[KeyValue]) -> Vec<(&str, &str)> {
    rows.iter()
        .map(|r| (r.key.as_str(), r.value.as_str()))
        .collect()
}

fn inherited<'a>(rows: &'a [InheritedHeader], name: &str) -> &'a InheritedHeader {
    rows.iter()
        .find(|h| h.name == name)
        .unwrap_or_else(|| panic!("no inherited {name}: {rows:?}"))
}

#[test]
fn ac10_a_merge_ancestor_rows_in_order_then_request_rows_with_origins() {
    let o = origins();
    let col = [kv("X-Tenant", "acme"), kv("Accept-Language", "vi")];
    let fol = [kv("X-Trace", "f")];
    let req = [kv("X-Req", "r")];
    let m = merge_headers(
        &[(o.col.clone(), &col[..]), (o.inner.clone(), &fol[..])],
        &o.req,
        &req,
    );
    assert_eq!(
        pairs(&m.headers),
        [
            ("X-Tenant", "acme"),
            ("Accept-Language", "vi"),
            ("X-Trace", "f"),
            ("X-Req", "r"),
        ]
    );
    assert!(m.headers.iter().all(|h| h.enabled));
    assert_eq!(m.origins, [o.col.clone(), o.col, o.inner, o.req]);
}

#[test]
fn ac10_b_merge_enabled_request_row_replaces_every_ancestor_row_case_insensitively() {
    let o = origins();
    let col = [
        kv("X-Tenant", "acme"),
        kv("Accept-Language", "vi"),
        kv("X-TENANT", "acme2"),
    ];
    let fol = [kv("X-Tenant", "folder")];
    let req = [kv("x-tenant", "beta")];
    let m = merge_headers(
        &[(o.col.clone(), &col[..]), (o.inner.clone(), &fol[..])],
        &o.req,
        &req,
    );
    assert_eq!(
        pairs(&m.headers),
        [("Accept-Language", "vi"), ("x-tenant", "beta")],
        "one x-tenant, in the request group"
    );
    assert_eq!(m.origins, [o.col, o.req]);
}

#[test]
fn ac10_c_merge_disabled_rows_are_tombstones() {
    let o = origins();
    let col = [kv("X-Tenant", "acme"), kv("Accept-Language", "vi")];
    let fol = [kv_off("x-tenant", "")];
    let req = [kv_off("accept-language", "en"), kv("X-Req", "r")];
    let m = merge_headers(
        &[(o.col.clone(), &col[..]), (o.inner.clone(), &fol[..])],
        &o.req,
        &req,
    );
    assert_eq!(pairs(&m.headers), [("X-Req", "r")]);
    assert_eq!(m.origins, std::slice::from_ref(&o.req));

    // The same collection for a request outside that folder keeps X-Tenant.
    let m = merge_headers(&[(o.col.clone(), &col[..])], &o.req, &[]);
    assert_eq!(
        pairs(&m.headers),
        [("X-Tenant", "acme"), ("Accept-Language", "vi")]
    );
    assert_eq!(m.origins, [o.col.clone(), o.col]);
}

#[test]
fn ac10_d_merge_inner_folder_beats_outer_and_folder_beats_collection() {
    let o = origins();
    let col = [kv("X-Tenant", "collection"), kv("X-Keep", "k")];
    let outer = [kv("X-Trace", "outer"), kv("x-tenant", "folder")];
    let inner = [kv("x-trace", "inner")];
    let m = merge_headers(
        &[
            (o.col.clone(), &col[..]),
            (o.outer.clone(), &outer[..]),
            (o.inner.clone(), &inner[..]),
        ],
        &o.req,
        &[],
    );
    let tenant: Vec<_> = pairs(&m.headers)
        .into_iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("x-tenant"))
        .collect();
    assert_eq!(tenant, [("x-tenant", "folder")]);
    let trace: Vec<_> = pairs(&m.headers)
        .into_iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("x-trace"))
        .collect();
    assert_eq!(trace, [("x-trace", "inner")]);
    let at = |name: &str| {
        let i = m.headers.iter().position(|h| h.key == name).unwrap();
        m.origins[i].clone()
    };
    assert_eq!(at("x-tenant"), o.outer);
    assert_eq!(at("x-trace"), o.inner);
    assert_eq!(at("X-Keep"), o.col);
    assert_eq!(m.headers.len(), m.origins.len());
}

#[test]
fn ac10_h_merge_inherited_lists_enabled_ancestor_rows_with_states() {
    let o = origins();
    let col = [
        kv("X-Tenant", "acme"),
        kv("Accept-Language", "vi"),
        kv("X-Keep", "k"),
        kv_off("X-Off", "o"),
    ];
    let fol = [kv("X-Trace", "f"), kv_off("x-keep", "")];
    let req = [kv("x-tenant", "beta"), kv_off("ACCEPT-LANGUAGE", "")];
    let m = merge_headers(
        &[(o.col.clone(), &col[..]), (o.inner.clone(), &fol[..])],
        &o.req,
        &req,
    );
    let row = |name: &str, value: &str, origin: &HeaderOrigin, state| InheritedHeader {
        name: name.into(),
        value: value.into(),
        origin: origin.clone(),
        state,
    };
    assert_eq!(
        m.inherited,
        [
            row("X-Tenant", "acme", &o.col, InheritedState::Overridden),
            row("Accept-Language", "vi", &o.col, InheritedState::Suppressed),
            row("X-Keep", "k", &o.col, InheritedState::Suppressed),
            row("X-Trace", "f", &o.inner, InheritedState::Active),
        ]
    );
}

// ---------------------------------------------------------------- wire via execute

/// Collection "Users" (`col`) → folder "Auth" (`fol`) → request "In" (`req`);
/// request "Out" sits directly in the collection.
struct Tree {
    fx: Fx,
    server: Server,
    col: Id,
    fol: Id,
    inside: Id,
    outside: Id,
}

async fn tree(col: Vec<KeyValue>, fol: Vec<KeyValue>, req: Vec<KeyValue>) -> Tree {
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

const USER: &[&str] = &["x-tenant", "accept-language", "x-trace", "x-req"];

fn is_user(name: &str) -> bool {
    USER.contains(&name.to_ascii_lowercase().as_str())
}

/// User headers of `sent` (name, value), in wire order.
fn sent_user(sent: &SentRequest) -> Vec<(String, String)> {
    sent.headers
        .iter()
        .filter(|h| is_user(&h.name))
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

/// User headers the server received (lower-cased name, value), in order.
fn wire_user(server: &Server) -> Vec<(String, String)> {
    server
        .last()
        .headers
        .iter()
        .filter(|(k, _)| is_user(k))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .collect()
}

fn owned(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[tokio::test]
async fn ac10_a_execute_sends_ancestor_rows_then_request_rows_with_origins() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![kv("X-Trace", "f")],
        vec![kv("X-Req", "r")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert_eq!(
        sent_user(&sent),
        owned(&[
            ("X-Tenant", "acme"),
            ("Accept-Language", "vi"),
            ("X-Trace", "f"),
            ("X-Req", "r"),
        ])
    );
    assert_eq!(
        wire_user(&t.server),
        owned(&[
            ("x-tenant", "acme"),
            ("accept-language", "vi"),
            ("x-trace", "f"),
            ("x-req", "r"),
        ])
    );
    let want = |kind, id, name: &str| HeaderOrigin {
        kind,
        id: Some(id),
        name: Some(name.into()),
    };
    let users = want(HeaderOriginKind::Collection, t.col, "Users");
    assert_eq!(sent_header(&sent, "X-Tenant").origin, users);
    assert_eq!(sent_header(&sent, "Accept-Language").origin, users);
    assert_eq!(
        sent_header(&sent, "X-Trace").origin,
        want(HeaderOriginKind::Folder, t.fol, "Auth")
    );
    assert_eq!(
        sent_header(&sent, "X-Req").origin,
        want(HeaderOriginKind::Request, t.inside, "In")
    );
}

#[tokio::test]
async fn ac10_b_execute_request_row_replaces_inherited_row() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![],
        vec![kv("x-tenant", "beta")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert_eq!(
        sent_user(&sent),
        owned(&[("Accept-Language", "vi"), ("x-tenant", "beta")])
    );
    assert_eq!(
        sent_header(&sent, "x-tenant").origin.kind,
        HeaderOriginKind::Request
    );
    assert_eq!(t.server.last().header_all("x-tenant"), ["beta"]);
}

#[tokio::test]
async fn ac10_c_execute_disabled_rows_are_tombstones() {
    let t = tree(
        vec![kv("X-Tenant", "acme"), kv("Accept-Language", "vi")],
        vec![kv_off("X-Tenant", "")],
        vec![kv_off("Accept-Language", "")],
    )
    .await;
    let (_, sent, _) = t.fx.ok(t.inside).await;
    assert!(sent_user(&sent).is_empty(), "{:?}", sent.headers);
    assert!(wire_user(&t.server).is_empty());

    let (_, sent, _) = t.fx.ok(t.outside).await;
    assert_eq!(
        sent_user(&sent),
        owned(&[("X-Tenant", "acme"), ("Accept-Language", "vi")])
    );
    assert_eq!(t.server.last().header("x-tenant").as_deref(), Some("acme"));
}

#[tokio::test]
async fn ac10_d_execute_inner_folder_beats_outer_and_folder_beats_collection() {
    let server = serve_ok();
    let r = request("R", "GET", &server.base);
    let id = r.id;
    let mut inner = folder("Inner", vec![Item::Request(r)]);
    inner.headers = vec![kv("X-Trace", "inner")];
    let inner_id = inner.id;
    let mut outer = folder("Outer", vec![Item::Folder(inner)]);
    outer.headers = vec![kv("X-Trace", "outer"), kv("X-Tenant", "folder")];
    let outer_id = outer.id;
    let mut c = collection("C", vec![Item::Folder(outer)]);
    c.headers = vec![kv("X-Tenant", "collection")];
    let fx = Fx::open(&workspace(vec![c])).await;
    let (_, sent, _) = fx.ok(id).await;
    assert_eq!(
        sent_user(&sent),
        owned(&[("X-Tenant", "folder"), ("X-Trace", "inner")])
    );
    assert_eq!(sent_header(&sent, "x-trace").origin.id, Some(inner_id));
    assert_eq!(sent_header(&sent, "x-tenant").origin.id, Some(outer_id));
    assert_eq!(server.last().header_all("x-trace"), ["inner"]);
    assert_eq!(server.last().header_all("x-tenant"), ["folder"]);
}

#[tokio::test]
async fn ac10_f_inherited_values_use_the_sending_request_scope() {
    let server = serve_ok();
    let a = request("A", "GET", &server.base);
    let b = request("B", "GET", &server.base);
    let (a_id, b_id) = (a.id, b.id);
    let mut fa = folder("FA", vec![Item::Request(a)]);
    fa.variables = vec![var("trace", "from-a")];
    let mut fb = folder("FB", vec![Item::Request(b)]);
    fb.variables = vec![var("trace", "from-b")];
    let mut c = collection("C", vec![Item::Folder(fa), Item::Folder(fb)]);
    c.headers = vec![kv("X-Tenant", "{{tenant}}"), kv("X-Trace", "{{trace}}")];
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var("tenant", "acme")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    let dev = || SendContext {
        environment: EnvironmentSelection::Id(dev_id),
        ..SendContext::default()
    };

    let (_, sent, _) = fx.ok_ctx(a_id, dev()).await;
    assert_eq!(server.last().header("x-tenant").as_deref(), Some("acme"));
    assert_eq!(server.last().header("x-trace").as_deref(), Some("from-a"));
    assert_eq!(
        sent_header(&sent, "x-trace").origin.kind,
        HeaderOriginKind::Collection
    );
    fx.ok_ctx(b_id, dev()).await;
    assert_eq!(server.last().header("x-tenant").as_deref(), Some("acme"));
    assert_eq!(server.last().header("x-trace").as_deref(), Some("from-b"));
}

// ---------------------------------------------------------------- Engine::inherited_headers

#[tokio::test]
async fn ac10_h_engine_inherited_headers_report_states() {
    let t = tree(
        vec![
            kv("X-Tenant", "acme"),
            kv("Accept-Language", "vi"),
            kv("X-Keep", "k"),
            kv_off("X-Off", "o"),
        ],
        vec![kv("X-Trace", "f"), kv_off("X-Keep", "")],
        vec![kv("x-tenant", "beta"), kv_off("Accept-Language", "")],
    )
    .await;
    let rows = t.fx.engine.inherited_headers(t.inside).await.unwrap();
    let names: Vec<&str> = rows.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(
        names,
        ["X-Tenant", "Accept-Language", "X-Keep", "X-Trace"],
        "every enabled ancestor row, in ancestor order"
    );
    let states: Vec<InheritedState> = rows.iter().map(|h| h.state).collect();
    assert_eq!(
        states,
        [
            InheritedState::Overridden,
            InheritedState::Suppressed,
            InheritedState::Suppressed,
            InheritedState::Active,
        ]
    );
    let tenant = inherited(&rows, "X-Tenant");
    assert_eq!(tenant.value, "acme");
    assert_eq!(
        tenant.origin,
        HeaderOrigin {
            kind: HeaderOriginKind::Collection,
            id: Some(t.col),
            name: Some("Users".into()),
        }
    );
    let trace = inherited(&rows, "X-Trace");
    assert_eq!(trace.value, "f");
    assert_eq!(
        trace.origin,
        HeaderOrigin {
            kind: HeaderOriginKind::Folder,
            id: Some(t.fol),
            name: Some("Auth".into()),
        }
    );

    let rows = t.fx.engine.inherited_headers(t.outside).await.unwrap();
    let got: Vec<(&str, InheritedState)> =
        rows.iter().map(|h| (h.name.as_str(), h.state)).collect();
    assert_eq!(
        got,
        [
            ("X-Tenant", InheritedState::Active),
            ("Accept-Language", InheritedState::Active),
            ("X-Keep", InheritedState::Active),
        ]
    );
}
