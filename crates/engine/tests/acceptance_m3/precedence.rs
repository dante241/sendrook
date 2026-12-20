//! AC-02: variable precedence (D3), disabled rows, empty values, case.

use std::collections::BTreeMap;

use sendrook_model::{
    EnvironmentSelection, Id, Item, SendContext, VarScopes, Variables, Workspace,
};
use sendrook_template::{TemplateValues, resolve};

use crate::m3::common::{
    Fx, codes, collection, environment, folder, request, serve_ok, var, var_off, vars, with_code,
    with_headers, workspace,
};

/// `{{host}}` of a URL resolved purely against `scopes`.
fn resolve_host(scopes: &VarScopes) -> String {
    let req = request("R", "GET", "{{host}}");
    let env = Variables::new();
    let responses = BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &responses,
        functions: None,
    };
    resolve(&req, scopes, &mut values).request.url
}

#[test]
fn ac02_a_ten_layers_highest_wins_then_each_lower_in_turn() {
    let mut s = VarScopes {
        global: vec![var("host", "global")],
        collection: vec![var("host", "collection")],
        folders: vec![vec![var("host", "outer")], vec![var("host", "inner")]],
        environment: vec![var("host", "environment")],
        env_file: vars(&[("host", "env_file")]),
        prompt: vars(&[("host", "prompt")]),
        overrides: vars(&[("host", "overrides")]),
        data: vars(&[("host", "data")]),
        local: vars(&[("host", "local")]),
    };
    assert_eq!(resolve_host(&s), "local");
    s.local.clear();
    assert_eq!(resolve_host(&s), "data");
    s.data.clear();
    assert_eq!(resolve_host(&s), "overrides");
    s.overrides.clear();
    assert_eq!(resolve_host(&s), "prompt");
    s.prompt.clear();
    assert_eq!(resolve_host(&s), "env_file");
    s.env_file.clear();
    assert_eq!(resolve_host(&s), "environment");
    s.environment.clear();
    assert_eq!(resolve_host(&s), "inner");
    s.folders.pop();
    assert_eq!(resolve_host(&s), "outer");
    s.folders.clear();
    assert_eq!(resolve_host(&s), "collection");
    s.collection.clear();
    assert_eq!(resolve_host(&s), "global");
}

/// Global → collection C → folder Outer → folder Inner → request R (`X-V: {{host}}`).
struct Layers {
    fx: Fx,
    server: crate::m3::common::Server,
    req: Id,
    col: Id,
    outer: Id,
    inner: Id,
}

async fn layers(per_layer: bool) -> Layers {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{host}}")]);
    let req = r.id;
    let mut inner = folder("Inner", vec![Item::Request(r)]);
    let mut outer_f = folder("Outer", vec![]);
    let mut c = collection("C", vec![]);
    let mut ws: Workspace = workspace(vec![]);
    let dev = environment("Dev", vec![var("host", "e")]);
    if per_layer {
        inner.variables = vec![var("host", "f2")];
        outer_f.variables = vec![var("host", "f1")];
        c.variables = vec![var("host", "c")];
        ws.variables = vec![var("host", "g")];
    }
    let (inner_id, outer_id, col_id, dev_id) = (inner.id, outer_f.id, c.id, dev.id);
    outer_f.items = vec![Item::Folder(inner)];
    c.items = vec![Item::Folder(outer_f)];
    ws.collections = vec![c];
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    Layers {
        fx,
        server,
        req,
        col: col_id,
        outer: outer_id,
        inner: inner_id,
    }
}

impl Layers {
    async fn host(&self, ctx: SendContext) -> String {
        self.fx.ok_ctx(self.req, ctx).await;
        self.server.last().header("x-v").unwrap()
    }

    async fn clear(&self, id: Id) {
        let rev = self.fx.revision().await;
        self.fx
            .engine
            .set_item_config(id, vec![], vec![], Default::default(), rev)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn ac02_b_engine_builds_scopes_from_the_real_workspace() {
    let l = layers(true).await;
    let ctx = |ef: &str, p: &str, o: &str, env: bool| SendContext {
        environment: if env {
            EnvironmentSelection::Active
        } else {
            EnvironmentSelection::None
        },
        env_file_vars: if ef.is_empty() {
            Variables::new()
        } else {
            vars(&[("host", ef)])
        },
        prompt_answers: if p.is_empty() {
            Variables::new()
        } else {
            vars(&[("host", p)])
        },
        overrides: if o.is_empty() {
            Variables::new()
        } else {
            vars(&[("host", o)])
        },
        ..SendContext::default()
    };
    assert_eq!(l.host(ctx("ef", "p", "o", true)).await, "o");
    assert_eq!(l.host(ctx("ef", "p", "", true)).await, "p");
    assert_eq!(l.host(ctx("ef", "", "", true)).await, "ef");
    assert_eq!(l.host(ctx("", "", "", true)).await, "e");
    assert_eq!(l.host(ctx("", "", "", false)).await, "f2");
    l.clear(l.inner).await;
    assert_eq!(l.host(ctx("", "", "", false)).await, "f1");
    l.clear(l.outer).await;
    assert_eq!(l.host(ctx("", "", "", false)).await, "c");
    l.clear(l.col).await;
    assert_eq!(l.host(ctx("", "", "", false)).await, "g");
}

#[tokio::test]
async fn ac02_c_disabled_rows_are_skipped() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{host}}")]);
    let id = r.id;
    let mut c = collection("C", vec![Item::Request(r)]);
    c.variables = vec![var("host", "c")];
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var_off("host", "e")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("c"));
    assert!(warnings.is_empty(), "{warnings:?}");

    // Every `host` row off → undefined.
    let rev = fx.revision().await;
    let col_id = ws.collections[0].id;
    fx.engine
        .set_item_config(
            col_id,
            vec![var_off("host", "c")],
            vec![],
            Default::default(),
            rev,
        )
        .await
        .unwrap();
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("{{host}}"));
    let undefined = with_code(&warnings, "template.undefined");
    assert_eq!(undefined.len(), 1, "{warnings:?}");
    assert_eq!(undefined[0].args["name"], "host");
}

#[tokio::test]
async fn ac02_d_empty_value_is_defined() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-Token", "{{token}}")],
    );
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    let dev = environment("Dev", vec![var("token", "")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-token").as_deref(), Some(""));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac02_e_later_enabled_row_wins_within_a_layer() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{host}}")]);
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    ws.variables = vec![var("host", "first"), var("host", "second")];
    let fx = Fx::open(&ws).await;
    fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("second"));

    let s = VarScopes {
        collection: vec![var("host", "a"), var("host", "b")],
        ..VarScopes::default()
    };
    assert_eq!(resolve_host(&s), "b");
}

#[tokio::test]
async fn ac02_f_environment_selection_none_and_id() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{host}}")]);
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    let dev = environment("Dev", vec![var("host", "dev")]);
    let prod = environment("Prod", vec![var("host", "prod")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;

    fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("dev"));

    let none = SendContext {
        environment: EnvironmentSelection::None,
        ..SendContext::default()
    };
    let (_, _, warnings) = fx.ok_ctx(id, none).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("{{host}}"));
    assert!(codes(&warnings).contains(&"template.undefined".to_string()));

    let by_id = SendContext {
        environment: EnvironmentSelection::Id(prod_id),
        ..SendContext::default()
    };
    fx.ok_ctx(id, by_id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("prod"));
}

#[tokio::test]
async fn ac02_g_names_are_case_sensitive() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{Host}}")]);
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    ws.variables = vec![var("host", "lower")];
    let fx = Fx::open(&ws).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("{{Host}}"));
    let undefined = with_code(&warnings, "template.undefined");
    assert_eq!(undefined.len(), 1, "{warnings:?}");
    assert_eq!(undefined[0].args["name"], "Host");
}
