//! T8: the engine resolve pipeline — scopes from the workspace + send context,
//! interpolation of every field, dynamic values, `.env`, prompts, previews and
//! secrets kept out of diagnostics, errors, `variable_context` and the console.
//!
//! Clauses: AC-02.b/f, AC-05.a–e, AC-06.a/b, AC-07.a–e, AC-08.c/d, AC-09.a,
//! AC-14.a(.env)/b/c/e/f, AC-15.a/b/g, AC-17.a/b/c.

#[path = "acceptance_m3/common.rs"]
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use sendrook_engine::i18n::{self, Translator};
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{
    Body, ConsoleFilter, Diagnostic, EnvironmentSelection, Extra, HeaderOriginKind, Id, Item,
    KvPart, LocalState, MultipartPart, PartValue, Request, SendContext, SentRequest, SnippetLang,
    TemplateField, TemplateIssue, VarLayer, VarScopes, Variable, Variables, Workspace,
};
use sendrook_template::analyze;

use common::{
    Fx, collection, completed, counting_source, engine, engine_with, environment, err_of,
    fixed_source, folder, kv, raw_body, request, save_workspace, sent_header, sent_values,
    serve_ok, var, var_prompt, vars, with_code, with_headers, workspace, write_file,
};

const UUID_V4: &str = "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}";

/// Saves `ws` (with `active_env` = `active` in `.sendrook/local.yaml`) and opens it.
async fn open(ws: &Workspace, active: Option<Id>, engine: Engine) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), ws);
    if active.is_some() {
        let local = LocalState {
            file_change: None,
            reload_on_change: true,
            active_env: active,
            ..LocalState::default()
        };
        sendrook_workspace::write_local(dir.path(), &local).unwrap();
    }
    engine.open_workspace(dir.path()).await.unwrap();
    Fx { dir, engine }
}

/// One collection "C" holding `reqs`, with workspace globals `globals`.
fn single(reqs: Vec<Request>, globals: Vec<Variable>) -> Workspace {
    let mut ws = workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )]);
    ws.variables = globals;
    ws
}

fn penv(key: &str) -> String {
    format!("{{{{process.env.{key}}}}}")
}

fn ctx_overrides(pairs: &[(&str, &str)]) -> SendContext {
    SendContext {
        overrides: vars(pairs),
        ..SendContext::default()
    }
}

// ---------------------------------------------------------------- AC-02

/// Header `X-N` reads `{{kN}}`; `kN` is defined in layers 1..=N, so the server
/// must receive the value of layer N for every N (global … overrides).
#[tokio::test]
async fn ac02_b_scopes_built_from_workspace_and_context_in_precedence_order() {
    let server = serve_ok();
    let names = ["g", "c", "f1", "f2", "e", "ef", "p", "o"];
    let headers: Vec<(String, String)> = (1..=names.len())
        .map(|n| (format!("X-{n}"), format!("{{{{k{n}}}}}")))
        .collect();
    let mut r = request("R", "GET", &server.base);
    r.headers = headers.iter().map(|(k, v)| kv(k, v)).collect();
    let id = r.id;
    // Key kN for every N >= layer, so layer L defines k{L}..k8.
    let rows = |layer: usize| -> Vec<Variable> {
        (layer..=names.len())
            .map(|n| var(&format!("k{n}"), names[layer - 1]))
            .collect()
    };
    let pairs = |layer: usize| -> Variables {
        (layer..=names.len())
            .map(|n| (format!("k{n}"), names[layer - 1].to_string()))
            .collect()
    };
    let mut inner = folder("Inner", vec![Item::Request(r)]);
    inner.variables = rows(4);
    let mut outer = folder("Outer", vec![Item::Folder(inner)]);
    outer.variables = rows(3);
    let mut c = collection("C", vec![Item::Folder(outer)]);
    c.variables = rows(2);
    let mut ws = workspace(vec![c]);
    ws.variables = rows(1);
    let dev = environment("Dev", rows(5));
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, None, engine()).await;

    let ctx = SendContext {
        environment: EnvironmentSelection::Id(dev_id),
        env_file_vars: pairs(6),
        prompt_answers: pairs(7),
        overrides: pairs(8),
        ..SendContext::default()
    };
    let (_, _, warnings) = fx.ok_ctx(id, ctx).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    let hit = server.last();
    for (n, want) in names.iter().enumerate() {
        let n = n + 1;
        assert_eq!(
            hit.header(&format!("X-{n}")).as_deref(),
            Some(*want),
            "k{n} must come from layer {want}"
        );
    }
}

#[tokio::test]
async fn ac02_f_environment_selection_active_none_and_id() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-V", "{{host}}")]);
    let id = r.id;
    let mut ws = single(vec![r], vec![]);
    let dev = environment("Dev", vec![var("host", "dev")]);
    let prod = environment("Prod", vec![var("host", "prod")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    let fx = open(&ws, Some(dev_id), engine()).await;

    fx.ok(id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("dev"));

    let none = SendContext {
        environment: EnvironmentSelection::None,
        ..SendContext::default()
    };
    let (_, _, warnings) = fx.ok_ctx(id, none).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("{{host}}"));
    let w = with_code(&warnings, "template.undefined");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["name"], "host");

    let by_id = SendContext {
        environment: EnvironmentSelection::Id(prod_id),
        ..SendContext::default()
    };
    fx.ok_ctx(id, by_id).await;
    assert_eq!(server.last().header("x-v").as_deref(), Some("prod"));
}

// ---------------------------------------------------------------- AC-05

#[tokio::test]
async fn ac05_a_url_interpolated_recursively() {
    let server = serve_ok();
    let r = request("R", "GET", "{{base}}/users/{{id}}");
    let id = r.id;
    let ws = single(
        vec![r],
        vec![
            var(
                "base",
                &format!("{{{{scheme}}}}://127.0.0.1:{}", server.port),
            ),
            var("scheme", "http"),
            var("id", "42"),
        ],
    );
    let fx = open(&ws, None, engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.method, "GET");
    assert_eq!(hit.target, "/users/42");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac05_b_query_param_name_and_value() {
    let server = serve_ok();
    let mut r = request("R", "GET", &format!("{}/s", server.base));
    r.params = vec![kv("q", "{{q}}"), kv("{{pk}}", "1")];
    let id = r.id;
    let ws = single(vec![r], vec![var("q", "abc"), var("pk", "page")]);
    let fx = open(&ws, None, engine()).await;
    fx.ok(id).await;
    let query = server.last().query().to_string();
    let pairs: Vec<&str> = query.split('&').collect();
    assert!(pairs.contains(&"q=abc"), "{query}");
    assert!(pairs.contains(&"page=1"), "{query}");
}

#[tokio::test]
async fn ac05_c_header_name_and_value() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-{{suffix}}", "{{tenant}}")],
    );
    let id = r.id;
    let ws = single(
        vec![r],
        vec![var("suffix", "Tenant"), var("tenant", "acme")],
    );
    let fx = open(&ws, None, engine()).await;
    fx.ok(id).await;
    let hit = server.last();
    assert!(
        hit.headers
            .iter()
            .any(|(k, v)| k == "X-Tenant" && v == "acme"),
        "{:?}",
        hit.headers
    );
}

#[tokio::test]
async fn ac05_d_raw_body_urlencoded_field_and_multipart_text() {
    let server = serve_ok();
    let raw = raw_body(request("Raw", "POST", &server.base), r#"{"u":"{{user}}"}"#);
    let mut form = request("Form", "POST", &server.base);
    form.body = Body::form_urlencoded(vec![kv("u", "{{user}}")]);
    let mut multi = request("Multi", "POST", &server.base);
    multi.body = Body::multipart(vec![MultipartPart::new("u", PartValue::text("{{user}}"))]);
    let ids = (raw.id, form.id, multi.id);
    let ws = single(vec![raw, form, multi], vec![var("user", "alice")]);
    let fx = open(&ws, None, engine()).await;

    fx.ok(ids.0).await;
    assert_eq!(server.last().body, br#"{"u":"alice"}"#.to_vec());
    fx.ok(ids.1).await;
    assert_eq!(server.last().body_text(), "u=alice");
    fx.ok(ids.2).await;
    let body = server.last().body_text();
    assert!(body.contains("name=\"u\""), "{body}");
    assert!(body.contains("\r\n\r\nalice\r\n"), "{body}");
    assert!(!body.contains("{{user}}"), "{body}");
}

#[tokio::test]
async fn ac05_e_file_paths_interpolated_then_checked_inside_root() {
    let server = serve_ok();
    let mut multi = request("Multi", "POST", &server.base);
    multi.body = Body::multipart(vec![MultipartPart::new(
        "f",
        PartValue::File {
            path: "files/{{name}}.txt".into(),
            content_type: None,
            extra: Extra::new(),
        },
    )]);
    let mut bin = request("Bin", "POST", &server.base);
    bin.body = Body::binary("files/{{name}}.txt");
    let ids = [multi.id, bin.id];
    let ws = single(vec![multi, bin], vec![var("name", "a")]);
    let fx = open(&ws, None, engine()).await;
    write_file(&fx.path("files/a.txt"), b"A-CONTENT");

    fx.ok(ids[0]).await;
    assert!(server.last().body_text().contains("A-CONTENT"));
    fx.ok(ids[1]).await;
    assert_eq!(server.last().body, b"A-CONTENT".to_vec());

    let before = server.count();
    for id in ids {
        let e = err_of(
            fx.send_ctx(id, ctx_overrides(&[("name", "../../etc/passwd")]))
                .await,
        );
        assert_eq!(e.code(), "workspace.path_outside");
    }
    assert_eq!(server.count(), before, "nothing sent");
}

// ---------------------------------------------------------------- AC-06

#[tokio::test]
async fn ac06_a_undefined_kept_on_wire_with_located_warning() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-A", "{{missing}}")]);
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-a").as_deref(), Some("{{missing}}"));
    let w = with_code(&warnings, "template.undefined");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["name"], "missing");
    assert_eq!(w[0].args["field"], "header.value");
    assert_eq!(w[0].args["index"], "0");
}

#[tokio::test]
async fn ac06_b_variable_context_spans_are_utf16() {
    let r = with_headers(
        request("R", "GET", "http://127.0.0.1:9/"),
        &[("X-A", "é {{missing}}"), ("X-B", "😀{{x}}")],
    );
    let id = r.id;
    let by_header = |issues: &[TemplateIssue], index: u32| {
        issues
            .iter()
            .find(|i| {
                matches!(i.field, TemplateField::Header { index: n, part: KvPart::Value } if n == index)
            })
            .map(|i| (i.start, i.end, i.diagnostic.code.clone()))
            .unwrap_or_else(|| panic!("no issue on header {index}: {issues:?}"))
    };
    // `analyze` reports UTF-8 byte spans.
    let bytes = analyze(&r, &VarScopes::default());
    assert_eq!(
        by_header(&bytes, 0),
        (3, 14, "template.undefined".to_string())
    );
    assert_eq!(
        by_header(&bytes, 1),
        (4, 9, "template.undefined".to_string())
    );

    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    let ctx = fx.engine.variable_context(id).await.unwrap();
    let at = |index: u32| {
        ctx.issues
            .iter()
            .find(|i| {
                matches!(i.field, TemplateField::Header { index: n, part: KvPart::Value } if n == index)
            })
            .unwrap_or_else(|| panic!("no issue on header {index}: {:?}", ctx.issues))
    };
    assert_eq!((at(0).start, at(0).end), (2, 13));
    assert_eq!(at(0).diagnostic.code, "template.undefined");
    assert_eq!((at(1).start, at(1).end), (2, 7));
}

// ---------------------------------------------------------------- AC-07

#[tokio::test]
async fn ac07_a_injected_source_called_once_per_occurrence() {
    let server = serve_ok();
    let r = raw_body(
        request("R", "POST", &server.base),
        "{{$uuid}}|{{$uuid}}|{{$timestamp}}|{{$randomInt}}",
    );
    let id = r.id;
    let (source, calls) = counting_source();
    let fx = open(&single(vec![r], vec![]), None, engine_with(source)).await;
    fx.ok(id).await;
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    let body = server.last().body_text();
    let parts: Vec<&str> = body.split('|').collect();
    assert_eq!(parts.len(), 4, "{body}");
    assert_eq!(parts.iter().collect::<BTreeSet<_>>().len(), 4, "{body}");
    assert!(!body.contains("{{"), "{body}");
}

#[tokio::test]
async fn ac07_b_real_uuids_are_distinct_v4() {
    let server = serve_ok();
    let r = raw_body(request("R", "POST", &server.base), "{{$uuid}}|{{$uuid}}");
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    fx.ok(id).await;
    let body = server.last().body_text();
    let (a, b) = body.split_once('|').unwrap();
    let re = Regex::new(&format!("^{UUID_V4}$")).unwrap();
    assert!(re.is_match(a), "{a}");
    assert!(re.is_match(b), "{b}");
    assert_ne!(a, b);
}

#[tokio::test]
async fn ac07_c_timestamp_is_now_and_random_int_in_range() {
    let server = serve_ok();
    let ts = with_headers(
        request("T", "GET", &server.base),
        &[("X-T", "{{$timestamp}}")],
    );
    let rnd = with_headers(
        request("N", "GET", &server.base),
        &[("X-N", "{{$randomInt}}")],
    );
    let ids = (ts.id, rnd.id);
    let fx = open(&single(vec![ts, rnd], vec![]), None, engine()).await;
    fx.ok(ids.0).await;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let raw = server.last().header("x-t").unwrap();
    assert!(raw.bytes().all(|b| b.is_ascii_digit()), "{raw}");
    let t: i64 = raw.parse().expect("decimal seconds");
    assert!((t - now).abs() <= 5, "{t} vs {now}");
    for _ in 0..200 {
        fx.ok(ids.1).await;
        let n: i64 = server
            .last()
            .header("x-n")
            .unwrap()
            .parse()
            .expect("integer");
        assert!((0..=1000).contains(&n), "{n}");
    }
}

#[tokio::test]
async fn ac07_d_previews_keep_dynamic_literal_and_never_call_the_source() {
    let r = raw_body(
        with_headers(
            request("R", "POST", "http://127.0.0.1:9/"),
            &[("X-Id", "{{$uuid}}")],
        ),
        "{{$uuid}}",
    );
    let id = r.id;
    let issues = analyze(&r, &VarScopes::default());
    assert!(issues.is_empty(), "{issues:?}");
    let (source, calls) = counting_source();
    let fx = open(&single(vec![r], vec![]), None, engine_with(source)).await;
    let curl = fx
        .engine
        .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("{{$uuid}}"), "{curl}");
    let auto = format!("{:?}", fx.engine.auto_headers(id).await.unwrap());
    assert!(
        !Regex::new(UUID_V4).unwrap().is_match(&auto),
        "auto headers hold a generated value: {auto}"
    );
    assert!(
        !auto.contains("00000000-0000-4000-8000-"),
        "auto headers called the source: {auto}"
    );
    let ctx = fx.engine.variable_context(id).await.unwrap();
    assert!(ctx.issues.is_empty(), "{:?}", ctx.issues);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn ac07_e_fresh_value_per_send_and_per_occurrence_through_a_variable() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-U", "{{$uuid}}"), ("X-R", "{{rid}}-{{rid}}")],
    );
    let id = r.id;
    let ws = single(vec![r], vec![var("rid", "{{$uuid}}")]);
    let fx = open(&ws, None, engine()).await;
    fx.ok(id).await;
    let first = server.last();
    fx.ok(id).await;
    let second = server.last();
    let re = Regex::new(&format!("^{UUID_V4}$")).unwrap();
    let (u1, u2) = (first.header("x-u").unwrap(), second.header("x-u").unwrap());
    assert!(re.is_match(&u1), "{u1}");
    assert_ne!(u1, u2);
    let pair = first.header("x-r").unwrap();
    let found: Vec<&str> = Regex::new(UUID_V4)
        .unwrap()
        .find_iter(&pair)
        .map(|m| m.as_str())
        .collect();
    assert_eq!(found.len(), 2, "{pair}");
    assert_ne!(found[0], found[1], "{pair}");
}

// ---------------------------------------------------------------- AC-08

#[tokio::test]
async fn ac08_c_execute_and_send_for_tab_send_the_same_wire_and_warnings() {
    let server = serve_ok();
    let r = raw_body(
        with_headers(
            request("R", "POST", &format!("{}/{{{{path}}}}", server.base)),
            &[
                ("X-Id", "{{$uuid}}"),
                ("X-Env", "{{who}}"),
                ("X-Miss", "{{missing}}"),
            ],
        ),
        r#"{"t":"{{$timestamp}}","n":{{$randomInt}}}"#,
    );
    let id = r.id;
    let mut c = collection("C", vec![Item::Request(r)]);
    c.variables = vec![var("path", "p")];
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var("who", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine_with(fixed_source())).await;

    let (_, a, warnings) = fx.ok(id).await;
    let view = fx
        .engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("not cancelled");
    let b = view.sent.clone().expect("sent request in view");
    let shape = |s: &SentRequest| {
        (
            s.method.clone(),
            s.url.clone(),
            format!("{:?}", s.version),
            s.headers
                .iter()
                .map(|h| (h.name.clone(), h.value.clone(), format!("{:?}", h.origin)))
                .collect::<Vec<_>>(),
            s.body_size,
        )
    };
    assert_eq!(shape(&a), shape(&b));
    assert!(a.url.ends_with("/p"), "{}", a.url);
    assert_eq!(sent_values(&a, "x-env"), ["dev"]);
    assert_eq!(
        sent_values(&a, "x-id"),
        ["11111111-1111-4111-8111-111111111111"]
    );
    let own = &sent_header(&a, "x-env").origin;
    assert!(matches!(own.kind, HeaderOriginKind::Request), "{own:?}");
    assert_eq!(own.id, Some(id));

    assert_eq!(with_code(&warnings, "template.undefined").len(), 1);
    assert_eq!(view.warnings, warnings);
}

#[tokio::test]
async fn ac08_d_export_curl_and_auto_headers_use_the_resolved_request() {
    let r = raw_body(
        with_headers(
            request("R", "POST", "http://{{host}}:9/users/{{id}}"),
            &[("X-Who", "{{who}}")],
        ),
        r#"{"u":"{{user}}"}"#,
    );
    let id = r.id;
    let mut ws = single(vec![r], vec![var("user", "alice"), var("id", "42")]);
    let dev = environment("Dev", vec![var("host", "127.0.0.1"), var("who", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;

    let curl = fx
        .engine
        .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("http://127.0.0.1:9/users/42"), "{curl}");
    assert!(curl.contains("X-Who: dev"), "{curl}");
    assert!(curl.contains(r#"{"u":"alice"}"#), "{curl}");

    let auto = fx.engine.auto_headers(id).await.unwrap();
    let len = auto
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-length"))
        .and_then(|h| h.value.clone())
        .expect("Content-Length auto header");
    assert_eq!(len, r#"{"u":"alice"}"#.len().to_string());
}

// ---------------------------------------------------------------- AC-09

#[tokio::test]
async fn ac09_a_variable_context_lists_layers_without_secret_sources() {
    let key = "SR_M3_T8_CTX";
    assert!(std::env::var(key).is_err());
    let r = with_headers(
        request("R", "GET", "http://h/{{host}}"),
        &[
            ("X-P", "{{p}}"),
            ("X-E", &penv(key)),
            ("X-H", &penv("HOME")),
        ],
    );
    let id = r.id;
    let sib = request("Sib", "GET", "http://h/");
    let mut auth = folder("Auth", vec![Item::Request(r)]);
    auth.variables = vec![var("f1", "fv")];
    let mut users = collection("Users", vec![Item::Folder(auth), Item::Request(sib)]);
    users.variables = vec![var("c1", "cv")];
    let other = collection(
        "Other",
        vec![Item::Folder(folder(
            "Auth",
            vec![Item::Request(request("Login", "GET", "http://h/"))],
        ))],
    );
    let mut ws = workspace(vec![users, other]);
    ws.variables = vec![var("host", "global-host"), var("g1", "gv")];
    let dev = environment(
        "Dev",
        vec![var("host", "env-host"), var_prompt("p", "default-p")],
    );
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(&fx.path(".env"), format!("{key}=dotenv-value\n").as_bytes());

    let ctx = fx.engine.variable_context(id).await.unwrap();
    assert_eq!(ctx.request_id, id);
    let info = |name: &str| {
        ctx.variables
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("no {name} in {:?}", ctx.variables))
    };
    assert!(matches!(info("host").layer, VarLayer::Environment));
    assert_eq!(info("host").value.as_deref(), Some("env-host"));
    assert!(matches!(info("g1").layer, VarLayer::Global));
    assert_eq!(info("g1").value.as_deref(), Some("gv"));
    assert!(matches!(info("c1").layer, VarLayer::Collection));
    assert_eq!(info("c1").value.as_deref(), Some("cv"));
    assert!(matches!(info("f1").layer, VarLayer::Folder));
    assert_eq!(info("f1").value.as_deref(), Some("fv"));
    assert!(info("p").prompt);
    assert_eq!(info("p").value, None);
    assert!(
        ctx.variables
            .iter()
            .all(|v| !v.name.starts_with("process.env"))
    );
    let dump = format!("{ctx:?}");
    assert!(!dump.contains("dotenv-value"), "{dump}");
    if let Ok(home) = std::env::var("HOME") {
        assert!(
            ctx.variables
                .iter()
                .all(|v| v.value.as_deref() != Some(home.as_str())),
            "{dump}"
        );
    }
    assert!(
        ctx.requests.iter().any(|n| n == "Sib"),
        "{:?}",
        ctx.requests
    );
    assert!(
        ctx.requests.iter().any(|n| n == "Other/Auth/Login"),
        "{:?}",
        ctx.requests
    );
}

// ---------------------------------------------------------------- AC-14

#[tokio::test]
async fn ac14_a_dotenv_at_root_feeds_process_env() {
    let key = "SR_M3_T8_DOTENV";
    assert!(std::env::var(key).is_err(), "test needs {key} unset");
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-Key", &penv(key))]);
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    write_file(&fx.path(".env"), format!("{key}=k1\n").as_bytes());
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-key").as_deref(), Some("k1"));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac14_b_absent_everywhere_is_undefined_and_kept() {
    assert!(std::env::var("NOPE").is_err());
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-N", &penv("NOPE"))]);
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    write_file(&fx.path(".env"), b"OTHER=1\n");
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(
        server.last().header("x-n").as_deref(),
        Some("{{process.env.NOPE}}")
    );
    let w = with_code(&warnings, "template.undefined");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["name"], "process.env.NOPE");
}

#[tokio::test]
async fn ac14_c_process_environment_is_never_modified() {
    assert!(
        std::env::var("API_KEY").is_err(),
        "test needs API_KEY unset"
    );
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-Key", &penv("API_KEY"))],
    );
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    write_file(&fx.path(".env"), b"API_KEY=k1\n");
    fx.ok(id).await;
    assert_eq!(server.last().header("x-key").as_deref(), Some("k1"));
    assert!(std::env::var("API_KEY").is_err(), "engine called set_var");
}

#[tokio::test]
async fn ac14_e_dotenv_syntax_and_invalid_line_warning() {
    let p = "SR_M3_T8E_";
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[
            ("X-A", &penv(&format!("{p}A"))),
            ("X-B", &penv(&format!("{p}B"))),
            ("X-C", &penv(&format!("{p}C"))),
            ("X-D", &penv(&format!("{p}D"))),
        ],
    );
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    let dotenv = format!(
        "export {p}A=v\n{p}B=\"a b\"\n{p}C='x'\n# comment\n\nthis line is broken\n{p}D=d\n"
    );
    write_file(&fx.path(".env"), dotenv.as_bytes());
    let (_, _, warnings) = fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("x-a").as_deref(), Some("v"));
    assert_eq!(hit.header("x-b").as_deref(), Some("a b"));
    assert_eq!(hit.header("x-c").as_deref(), Some("x"));
    assert_eq!(hit.header("x-d").as_deref(), Some("d"));
    let w = with_code(&warnings, "vars.env_line_invalid");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert!(w[0].args["path"].ends_with(".env"), "{:?}", w[0].args);
    assert_eq!(w[0].args["line"], "6");
}

#[tokio::test]
async fn ac14_f_dotenv_reread_on_every_send() {
    let key = "SR_M3_T8_REREAD";
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-K", &penv(key))]);
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    write_file(&fx.path(".env"), format!("{key}=one\n").as_bytes());
    fx.ok(id).await;
    assert_eq!(server.last().header("x-k").as_deref(), Some("one"));
    fs::write(fx.path(".env"), format!("{key}=two\n")).unwrap();
    fx.ok(id).await;
    assert_eq!(server.last().header("x-k").as_deref(), Some("two"));
}

/// One dotenv parse over the whole file: `${A}` sees an earlier `A`, a double-quoted
/// value spans lines, and a broken entry is skipped (reported at its own line).
#[tokio::test]
async fn ac14_e_dotenv_parsed_as_one_file_substitution_multiline_and_skip() {
    let p = "SR_M3_T21_";
    let server = serve_ok();
    let r = with_headers(
        raw_body(request("R", "POST", &server.base), &penv(&format!("{p}M"))),
        &[
            ("X-B", &penv(&format!("{p}B"))),
            ("X-D", &penv(&format!("{p}D"))),
        ],
    );
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    let dotenv =
        format!("{p}A=a\n{p}B=${{{p}A}}-x\n{p}M=\"first\nsecond\"\nthis line is broken\n{p}D=d\n");
    write_file(&fx.path(".env"), dotenv.as_bytes());
    let (_, _, warnings) = fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("x-b").as_deref(), Some("a-x"));
    assert_eq!(hit.header("x-d").as_deref(), Some("d"));
    assert_eq!(hit.body_text(), "first\nsecond");
    let w = with_code(&warnings, "vars.env_line_invalid");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["line"], "5");
}

/// A stray quote opens a value that runs on to EOF: only that entry is lost (reported
/// at the line it starts on); parsing resumes on the next line and later entries,
/// `${A}` and a quoted multi-line value still work.
#[tokio::test]
async fn ac14_e_dotenv_stray_quote_skips_only_its_own_entry() {
    let p = "SR_M3_T28_";
    let server = serve_ok();
    let r = with_headers(
        raw_body(request("R", "POST", &server.base), &penv(&format!("{p}M"))),
        &[
            ("X-A", &penv(&format!("{p}A"))),
            ("X-B", &penv(&format!("{p}B"))),
        ],
    );
    let id = r.id;
    let fx = open(&single(vec![r], vec![]), None, engine()).await;
    let dotenv =
        format!("{p}PASS=pa'ss\n{p}A=a\n{p}B=${{{p}A}}-x\n{p}M=\"first\nsecond\"\n{p}Q='q'\n");
    write_file(&fx.path(".env"), dotenv.as_bytes());
    let (_, _, warnings) = fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("x-a").as_deref(), Some("a"));
    assert_eq!(hit.header("x-b").as_deref(), Some("a-x"));
    assert_eq!(hit.body_text(), "first\nsecond");
    let w = with_code(&warnings, "vars.env_line_invalid");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["line"], "1");
}

/// `--env-file` fails on the first bad entry at the line it starts on, also when an
/// unclosed quote runs to EOF through trailing blank lines.
#[test]
fn ac16_d_env_file_unclosed_quote_reports_its_start_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ci.env");
    for (text, line) in [
        ("A=a\nU=\"open\n\n\n", 2),
        ("A=a\nP=pa'ss\nB=b\nbroken line\n", 2),
        ("A=a\nbroken line\nU=\"open\n", 2),
    ] {
        fs::write(&path, text).unwrap();
        match sendrook_engine::read_env_file(&path) {
            Err(EngineError::EnvFileInvalid { line: got, .. }) => {
                assert_eq!(got, Some(line), "{text:?}")
            }
            other => panic!("{text:?}: {other:?}"),
        }
    }
}

/// A `.env` that is not UTF-8 never blocks a send: requests without
/// `{{process.env.*}}` get no warning, the others one `vars.env_file_unreadable`
/// naming only the path.
#[tokio::test]
async fn ac14_dotenv_not_utf8_warns_only_where_process_env_is_used() {
    let key = "SR_M3_T21_LATIN1";
    let server = serve_ok();
    let plain = with_headers(request("Plain", "GET", &server.base), &[("X-P", "p")]);
    let uses = with_headers(request("Uses", "GET", &server.base), &[("X-K", &penv(key))]);
    let (plain_id, uses_id) = (plain.id, uses.id);
    let fx = open(&single(vec![plain, uses], vec![]), None, engine()).await;
    let latin1 = [format!("{key}=caf").as_bytes(), b"\xe9\n"].concat();
    write_file(&fx.path(".env"), &latin1);

    let (_, _, warnings) = fx.ok(plain_id).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    fx.engine
        .export_snippet(plain_id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap();
    fx.engine.variable_context(plain_id).await.unwrap();

    let (_, _, warnings) = fx.ok(uses_id).await;
    let w = with_code(&warnings, "vars.env_file_unreadable");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(
        w[0].args.keys().map(String::as_str).collect::<Vec<_>>(),
        ["path"]
    );
    assert!(w[0].args["path"].ends_with(".env"), "{:?}", w[0].args);
    assert_eq!(with_code(&warnings, "template.undefined").len(), 1);
    assert!(std::env::var(key).is_err(), "engine called set_var");
}

// ---------------------------------------------------------------- AC-15

/// Request "R" (`X-Otp: {{otp}}`); env Dev (active) holds prompt `otp` default `000`.
async fn otp_world() -> (Fx, common::Server, Id) {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-Otp", "{{otp}}")]);
    let id = r.id;
    let mut ws = single(vec![r], vec![]);
    let dev = environment("Dev", vec![var_prompt("otp", "000")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    (fx, server, id)
}

#[tokio::test]
async fn ac15_a_missing_answer_fails_before_network() {
    let (fx, server, id) = otp_world().await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_eq!(e.args()["keys"], "otp");
    match &e {
        EngineError::PromptRequired(fields) => {
            assert_eq!(fields.len(), 1, "{fields:?}");
            assert_eq!(fields[0].key, "otp");
            assert_eq!(fields[0].default, "000");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(server.count(), 0);

    let fields = fx
        .engine
        .missing_prompts(id, &SendContext::default())
        .await
        .unwrap();
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert_eq!(fields[0].key, "otp");
    assert_eq!(fields[0].default, "000");
}

#[tokio::test]
async fn ac15_b_answer_is_sent_and_not_remembered() {
    let (fx, server, id) = otp_world().await;
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "123")]),
        ..SendContext::default()
    };
    let (_, _, warnings) = fx.ok_ctx(id, ctx).await;
    assert_eq!(server.last().header("x-otp").as_deref(), Some("123"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(err_of(fx.send(id).await).code(), "template.prompt_required");
    assert_eq!(server.count(), 1);
}

#[tokio::test]
async fn ac15_g_previews_keep_prompt_literal_without_warning_or_error() {
    let (fx, server, id) = otp_world().await;
    let curl = fx
        .engine
        .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("{{otp}}"), "{curl}");
    fx.engine.auto_headers(id).await.unwrap();
    let ctx = fx.engine.variable_context(id).await.unwrap();
    assert!(ctx.issues.is_empty(), "{:?}", ctx.issues);
    assert_eq!(server.count(), 0);
}

// ---------------------------------------------------------------- AC-17

fn assert_clean(what: &str, text: &str) {
    assert!(!text.contains("s3cr3t-"), "{what} leaks a value: {text}");
}

/// Every language the CLI can print in.
fn translators() -> Vec<Translator> {
    i18n::available().into_iter().map(Translator::new).collect()
}

/// Diagnostic text as stored and as the CLI prints it (translated, every language).
fn assert_clean_diags(diags: &[Diagnostic]) {
    let ts = translators();
    for d in diags {
        assert_clean("diagnostic message", &d.message);
        for v in d.args.values() {
            assert_clean("diagnostic arg", v);
        }
        for t in &ts {
            assert_clean("printed diagnostic", &t.diagnostic(d));
        }
    }
}

/// Error text as `Display`, its args, and as the CLI prints it (every language).
fn assert_clean_error(e: &EngineError) {
    assert_clean("error message", &e.to_string());
    let args = e.args();
    for v in args.values() {
        assert_clean("error arg", v);
    }
    for t in translators() {
        assert_clean("printed error", &t.error(e.code(), &args));
    }
}

const SECRET_KEY: &str = "SR_M3_T8_SECRET";

/// `s3cr3t-1` env, `s3cr3t-2` global, `s3cr3t-3` `.env`, `s3cr3t-4` prompt answer,
/// `s3cr3t-5` override; request "R" also raises undefined, unknown-dynamic and
/// recursion warnings. Request "Plain" carries the text `s3cr3t-4` literally.
async fn secret_world() -> (Fx, common::Server, Id, SendContext, Id) {
    let server = serve_ok();
    let mut base = request("R", "POST", &format!("{}/x", server.base));
    base.params = vec![kv("k", &penv(SECRET_KEY))];
    let r = raw_body(
        with_headers(
            base,
            &[
                ("Authorization", "Bearer {{token}}"),
                ("X-G", "{{g}}"),
                ("X-Otp", "{{otp}}"),
                ("X-O", "{{o}}"),
                ("X-Missing", "{{missing}}"),
                ("X-Dyn", "{{$nope}}"),
                ("X-Loop", "{{loop}}"),
            ],
        ),
        "{{otp}} {{g}}",
    );
    let id = r.id;
    let plain = with_headers(
        request("Plain", "GET", &format!("{}/plain", server.base)),
        &[("X-Note", "s3cr3t-4")],
    );
    let plain_id = plain.id;
    let mut ws = single(
        vec![r, plain],
        vec![
            var("g", "s3cr3t-2"),
            var("loop", "s3cr3t-2{{loop2}}"),
            var("loop2", "{{loop}}"),
        ],
    );
    let dev = environment(
        "Dev",
        vec![var("token", "s3cr3t-1"), var_prompt("otp", "000")],
    );
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(
        &fx.path(".env"),
        format!("{SECRET_KEY}=s3cr3t-3\n").as_bytes(),
    );
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "s3cr3t-4")]),
        overrides: vars(&[("o", "s3cr3t-5")]),
        ..SendContext::default()
    };
    (fx, server, id, ctx, plain_id)
}

#[tokio::test]
async fn ac17_a_values_never_in_diagnostics_or_errors() {
    let (fx, server, id, ctx, _) = secret_world().await;
    let (_, _, warnings) = fx.ok_ctx(id, ctx).await;
    let hit = server.last();
    assert_eq!(
        hit.header("authorization").as_deref(),
        Some("Bearer s3cr3t-1")
    );
    assert!(hit.query().contains("s3cr3t-3"), "{}", hit.target);
    assert_eq!(hit.header("x-otp").as_deref(), Some("s3cr3t-4"));
    assert_eq!(hit.header("x-o").as_deref(), Some("s3cr3t-5"));
    for code in [
        "template.undefined",
        "template.unknown_dynamic",
        "template.recursion",
    ] {
        assert!(
            !with_code(&warnings, code).is_empty(),
            "{code}: {warnings:?}"
        );
    }
    assert_clean_diags(&warnings);

    let (fx, _server, id, mut ctx, _) = secret_world().await;
    ctx.strict = true;
    let e = err_of(fx.send_ctx(id, ctx).await);
    assert_eq!(e.code(), "template.strict");
    assert_clean_error(&e);

    let (fx, _server, id, _ctx, _) = secret_world().await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_clean_error(&e);

    let vc = fx.engine.variable_context(id).await.unwrap();
    for issue in &vc.issues {
        assert_clean_diags(std::slice::from_ref(&issue.diagnostic));
    }
}

#[tokio::test]
async fn ac17_b_variable_context_omits_dotenv_and_prompt_answer_values() {
    let (fx, _server, id, ctx, _) = secret_world().await;
    fx.ok_ctx(id, ctx).await;
    let vc = fx.engine.variable_context(id).await.unwrap();
    let dump = format!("{vc:?}");
    for leak in ["s3cr3t-3", "s3cr3t-4"] {
        assert!(!dump.contains(leak), "{leak} in {dump}");
    }
}

#[tokio::test]
async fn ac17_c_console_masks_dotenv_and_prompt_values_for_that_entry_only() {
    let (fx, server, id, ctx, plain_id) = secret_world().await;
    fx.ok_ctx(id, ctx).await;
    assert_eq!(server.last().header("x-otp").as_deref(), Some("s3cr3t-4"));

    let snap = fx.engine.console_list(ConsoleFilter::default());
    let listed = format!("{snap:?}");
    for leak in ["s3cr3t-1", "s3cr3t-3", "s3cr3t-4"] {
        assert!(!listed.contains(leak), "{leak} in console_list: {listed}");
    }
    let entry = fx.engine.console_get(snap.entries[0].id).unwrap();
    let detail = format!("{entry:?}");
    for leak in ["s3cr3t-1", "s3cr3t-3", "s3cr3t-4"] {
        assert!(!detail.contains(leak), "{leak} in console entry: {detail}");
    }
    assert!(entry.redacted);
    assert!(entry.url.contains("***"), "{}", entry.url);
    let sent = entry.sent.expect("sent request in entry");
    assert!(sent.url.contains("***"), "{}", sent.url);
    for name in ["authorization", "x-otp"] {
        let h = sent_header(&sent, name);
        assert!(h.value.contains("***"), "{name}: {}", h.value);
    }
    for w in &entry.warnings {
        assert_clean("console warning", &format!("{w:?}"));
    }

    // The values were secrets of that send only: the same text typed literally
    // into a later request is shown as is.
    completed(fx.send(plain_id).await.unwrap());
    let snap = fx.engine.console_list(ConsoleFilter::default());
    let later = snap
        .entries
        .iter()
        .find(|e| e.request_id == plain_id)
        .expect("entry of the later send");
    let later = fx.engine.console_get(later.id).unwrap();
    assert!(!later.redacted, "{later:?}");
    let sent = later.sent.expect("sent request in entry");
    assert_eq!(sent_values(&sent, "x-note"), ["s3cr3t-4"]);
}

/// A URL that only fails to parse once its values are in: the error names the
/// template, never an env, `.env` or prompt-answer value.
#[tokio::test]
async fn ac17_a_invalid_url_error_names_the_template_not_the_values() {
    let bracket = request("Bracket", "GET", "http://[{{token}}]/x");
    let scheme = request("Scheme", "GET", "{{otp}}://h/x");
    let port = request("Port", "GET", &format!("http://h:{}/x", penv(SECRET_KEY)));
    let ids = [bracket.id, scheme.id, port.id];
    let mut ws = single(vec![bracket, scheme, port], vec![]);
    let dev = environment(
        "Dev",
        vec![var("token", "s3cr3t-1"), var_prompt("otp", "000")],
    );
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(
        &fx.path(".env"),
        format!("{SECRET_KEY}=s3cr3t-3\n").as_bytes(),
    );
    for id in ids {
        let ctx = SendContext {
            prompt_answers: vars(&[("otp", "s3cr3t-4")]),
            ..SendContext::default()
        };
        let e = err_of(fx.send_ctx(id, ctx).await);
        assert_eq!(e.code(), "http.invalid_url", "{e}");
        assert!(e.args()["url"].contains("{{"), "{:?}", e.args());
        assert_clean_error(&e);
    }
    let listed = format!("{:?}", fx.engine.console_list(ConsoleFilter::default()));
    for e in fx.engine.console_list(ConsoleFilter::default()).entries {
        let entry = fx.engine.console_get(e.id).unwrap();
        assert_clean("console error", &format!("{:?}", entry.error));
    }
    assert!(
        !listed.contains("s3cr3t-3") && !listed.contains("s3cr3t-4"),
        "{listed}"
    );
}

/// A body file path pushed out of the root by a value: `workspace.path_outside`
/// names the template path, not the value.
#[tokio::test]
async fn ac17_a_path_outside_error_names_the_template_not_the_values() {
    let server = serve_ok();
    let mut bin = request("Bin", "POST", &server.base);
    bin.body = Body::binary("{{dir}}/x.bin");
    let mut multi = request("Multi", "POST", &server.base);
    multi.body = Body::multipart(vec![MultipartPart::new(
        "f",
        PartValue::File {
            path: format!("{}/x.bin", penv(SECRET_KEY)),
            content_type: None,
            extra: Extra::new(),
        },
    )]);
    let ids = [bin.id, multi.id];
    let mut ws = single(vec![bin, multi], vec![]);
    let dev = environment("Dev", vec![var("dir", "../../s3cr3t-1")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(
        &fx.path(".env"),
        format!("{SECRET_KEY}=../../s3cr3t-3\n").as_bytes(),
    );
    for id in ids {
        let e = err_of(fx.send(id).await);
        assert_eq!(e.code(), "workspace.path_outside", "{e}");
        assert!(e.args()["path"].contains("{{"), "{:?}", e.args());
        assert_clean_error(&e);
    }
    assert_eq!(server.count(), 0);
}

/// A body file named by a value that does not exist: `http.read_file` names the
/// template path, not the value.
#[tokio::test]
async fn ac17_a_read_file_error_names_the_template_not_the_values() {
    let server = serve_ok();
    let mut bin = request("Bin", "POST", &server.base);
    bin.body = Body::binary("files/{{name}}");
    let mut multi = request("Multi", "POST", &server.base);
    multi.body = Body::multipart(vec![MultipartPart::new(
        "f",
        PartValue::File {
            path: format!("files/{}", penv(SECRET_KEY)),
            content_type: None,
            extra: Extra::new(),
        },
    )]);
    let ids = [bin.id, multi.id];
    let mut ws = single(vec![bin, multi], vec![]);
    let dev = environment("Dev", vec![var("name", "s3cr3t-1.bin")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(
        &fx.path(".env"),
        format!("{SECRET_KEY}=s3cr3t-3.bin\n").as_bytes(),
    );
    fs::create_dir_all(fx.path("files")).unwrap();
    for id in ids {
        let e = err_of(fx.send(id).await);
        assert_eq!(e.code(), "http.read_file", "{e}");
        assert!(e.args()["path"].contains("{{"), "{:?}", e.args());
        assert_clean_error(&e);
    }
    assert_eq!(server.count(), 0);
}

/// A host filled from a value that does not resolve: `http.dns` names the host as
/// written, not the value.
#[tokio::test]
async fn ac17_a_dns_error_names_the_template_host_not_the_value() {
    let r = request("R", "GET", "http://{{host}}:8080/x?q=1");
    let id = r.id;
    let mut ws = single(vec![r], vec![]);
    let dev = environment("Dev", vec![var("host", "s3cr3t-h.invalid")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "http.dns", "{e}");
    assert_eq!(e.args()["host"], "{{host}}:8080", "{:?}", e.args());
    assert_clean_error(&e);
}

/// A header name that is only invalid once its value is in: `http.invalid_request`
/// names the header as written, not the value.
#[tokio::test]
async fn ac17_a_invalid_header_error_names_the_template_not_the_value() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-{{bad}}", "v")]);
    let id = r.id;
    let mut ws = single(vec![r], vec![]);
    let dev = environment("Dev", vec![var("bad", "s3cr3t-x y")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "http.invalid_request", "{e}");
    assert!(e.args()["reason"].contains("X-{{bad}}"), "{:?}", e.args());
    assert_clean_error(&e);
    assert_eq!(server.count(), 0);
}

/// Prompt answers and `.env` values shorter than free-text hunting allows are still
/// masked where they make up a whole header or query value.
#[tokio::test]
async fn ac17_c_console_masks_short_dotenv_and_prompt_values() {
    let server = serve_ok();
    let mut r = with_headers(
        request("R", "GET", &format!("{}/x", server.base)),
        &[("X-Otp", "{{otp}}"), ("X-Pin", &penv(SECRET_KEY))],
    );
    r.params = vec![kv("pin", &penv(SECRET_KEY)), kv("otp", "{{otp}}")];
    let id = r.id;
    let mut ws = single(vec![r], vec![]);
    let dev = environment("Dev", vec![var_prompt("otp", "000")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = open(&ws, Some(dev_id), engine()).await;
    write_file(&fx.path(".env"), format!("{SECRET_KEY}=7\n").as_bytes());
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "12")]),
        ..SendContext::default()
    };
    fx.ok_ctx(id, ctx).await;
    assert_eq!(server.last().header("x-otp").as_deref(), Some("12"));
    assert_eq!(server.last().header("x-pin").as_deref(), Some("7"));

    let snap = fx.engine.console_list(ConsoleFilter::default());
    let entry = fx.engine.console_get(snap.entries[0].id).unwrap();
    assert!(entry.redacted);
    assert!(entry.url.ends_with("?pin=***&otp=***"), "{}", entry.url);
    assert_eq!(snap.entries[0].url, entry.url);
    let sent = entry.sent.expect("sent request in entry");
    assert!(sent.url.ends_with("?pin=***&otp=***"), "{}", sent.url);
    assert_eq!(sent_values(&sent, "x-otp"), ["***"]);
    assert_eq!(sent_values(&sent, "x-pin"), ["***"]);
}
