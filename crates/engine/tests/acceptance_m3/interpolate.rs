//! AC-05 (fields interpolated, recursion), AC-06 (undefined → warning + span),
//! AC-07 (dynamic values), AC-08.c/d (one resolve step for every path),
//! AC-09.a (`variable_context`), AC-09.b (Rust tokenizer vs the shared fixture).

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use sendrook_engine::CancellationToken;
use sendrook_model::{
    Body, ConsoleFilter, EnvironmentSelection, Extra, Item, KvPart, MultipartPart, PartValue,
    SendContext, SnippetLang, TemplateField, TemplateIssue, VarLayer, VarScopes, Variables,
    utf16_span,
};
use sendrook_template::{TemplateValues, TokenKind, analyze, resolve, tokenize};

use crate::m3::common::{
    Fx, Reply, collection, counting_source, engine, engine_with, environment, fixed_source, folder,
    kv, raw_body, repo_root, request, sent_values, serve, serve_ok, var, var_prompt, with_code,
    with_headers, workspace, write_file,
};

/// One collection "C" holding `reqs`, globals `globals`; opened on `engine`.
async fn single(
    reqs: Vec<sendrook_model::Request>,
    globals: Vec<sendrook_model::Variable>,
    engine: sendrook_engine::Engine,
) -> Fx {
    let mut ws = workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )]);
    ws.variables = globals;
    Fx::open_on(&ws, engine).await
}

fn no_values<'a>(
    env: &'a Variables,
    resp: &'a BTreeMap<String, sendrook_template::ChainValue>,
) -> TemplateValues<'a> {
    TemplateValues {
        dynamic: None,
        process_env: env,
        responses: resp,
        functions: None,
    }
}

fn pure_resolve(
    req: &sendrook_model::Request,
    scopes: &VarScopes,
) -> (sendrook_model::Request, Vec<TemplateIssue>) {
    let env = Variables::new();
    let resp = BTreeMap::new();
    let mut values = no_values(&env, &resp);
    let out = resolve(req, scopes, &mut values);
    (out.request, out.issues)
}

fn globals(rows: Vec<sendrook_model::Variable>) -> VarScopes {
    VarScopes {
        global: rows,
        ..VarScopes::default()
    }
}

// ---------------------------------------------------------------- AC-05

#[tokio::test]
async fn ac05_a_url_path_interpolated_recursively() {
    let server = serve_ok();
    let r = request("R", "GET", "{{base}}/users/{{id}}");
    let id = r.id;
    let fx = single(
        vec![r],
        vec![
            var(
                "base",
                &format!("{{{{scheme}}}}://127.0.0.1:{}", server.port),
            ),
            var("scheme", "http"),
            var("id", "42"),
        ],
        engine(),
    )
    .await;
    let (_, _, warnings) = fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.method, "GET");
    assert_eq!(hit.target, "/users/42");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac05_b_query_param_names_and_values() {
    let server = serve_ok();
    let mut r = request("R", "GET", &format!("{}/s", server.base));
    r.params = vec![kv("q", "{{q}}"), kv("{{pk}}", "1")];
    let id = r.id;
    let fx = single(vec![r], vec![var("q", "abc"), var("pk", "page")], engine()).await;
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
    let fx = single(
        vec![r],
        vec![var("suffix", "Tenant"), var("tenant", "acme")],
        engine(),
    )
    .await;
    fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("X-Tenant").as_deref(), Some("acme"));
    assert!(
        hit.headers.iter().any(|(k, _)| k == "X-Tenant"),
        "{:?}",
        hit.headers
    );
}

#[tokio::test]
async fn ac05_d_raw_urlencoded_and_multipart_text() {
    let server = serve_ok();
    let raw = raw_body(request("Raw", "POST", &server.base), r#"{"u":"{{user}}"}"#);
    let mut form = request("Form", "POST", &server.base);
    form.body = Body::FormUrlencoded {
        fields: vec![kv("u", "{{user}}")],
        extra: Extra::new(),
    };
    let mut multi = request("Multi", "POST", &server.base);
    multi.body = Body::Multipart {
        parts: vec![MultipartPart::new("u", PartValue::text("{{user}}"))],
        extra: Extra::new(),
    };
    let ids = (raw.id, form.id, multi.id);
    let fx = single(vec![raw, form, multi], vec![var("user", "alice")], engine()).await;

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
    multi.body = Body::Multipart {
        parts: vec![MultipartPart::new(
            "f",
            PartValue::File {
                path: "files/{{name}}.txt".into(),
                content_type: None,
                extra: Extra::new(),
            },
        )],
        extra: Extra::new(),
    };
    let mut bin = request("Bin", "POST", &server.base);
    bin.body = Body::Binary {
        path: "files/{{name}}.txt".into(),
        extra: Extra::new(),
    };
    let ids = (multi.id, bin.id);
    let fx = single(vec![multi, bin], vec![var("name", "a")], engine()).await;
    write_file(&fx.path("files/a.txt"), b"A-CONTENT");

    fx.ok(ids.0).await;
    assert!(server.last().body_text().contains("A-CONTENT"));
    fx.ok(ids.1).await;
    assert_eq!(server.last().body, b"A-CONTENT".to_vec());

    let before = server.count();
    let rev = fx.revision().await;
    fx.engine
        .set_globals(vec![var("name", "../../etc/passwd")], rev)
        .await
        .unwrap();
    for id in [ids.0, ids.1] {
        assert_eq!(
            crate::m3::common::err_code(fx.send(id).await),
            "workspace.path_outside"
        );
    }
    assert_eq!(server.count(), before, "nothing sent");
}

#[tokio::test]
async fn ac05_f_name_and_description_untouched() {
    let server = serve_ok();
    let mut r = request("Get {{x}}", "GET", &server.base);
    r.description = "uses {{x}}".into();
    let id = r.id;
    let (resolved, issues) = pure_resolve(&r, &VarScopes::default());
    assert_eq!(resolved.name, "Get {{x}}");
    assert_eq!(resolved.description, "uses {{x}}");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &VarScopes::default()).is_empty());

    let fx = single(vec![r], vec![], engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    let entry = &fx.engine.console_list(ConsoleFilter::default()).entries[0];
    assert_eq!(entry.request_name, "Get {{x}}");
}

fn chain_vars(depth: usize) -> Vec<sendrook_model::Variable> {
    (1..=depth)
        .map(|i| {
            if i == depth {
                var(&format!("v{i}"), "end")
            } else {
                var(&format!("v{i}"), &format!("{{{{v{}}}}}", i + 1))
            }
        })
        .collect()
}

#[tokio::test]
async fn ac05_g_recursion_depth_ten_and_cycles_keep_tokens() {
    let r = request("R", "GET", "{{v1}}");
    let (out, issues) = pure_resolve(&r, &globals(chain_vars(10)));
    assert_eq!(out.url, "end");
    assert!(issues.is_empty(), "{issues:?}");

    let (out, issues) = pure_resolve(&r, &globals(chain_vars(11)));
    assert!(out.url.contains("{{"), "token kept: {}", out.url);
    let rec: Vec<_> = issues
        .iter()
        .filter(|i| i.diagnostic.code == "template.recursion")
        .collect();
    assert!(!rec.is_empty(), "{issues:?}");
    assert!(rec[0].diagnostic.args.contains_key("name"));

    let cyc = request("C", "GET", "{{a}}");
    let (out, issues) = pure_resolve(&cyc, &globals(vec![var("a", "{{b}}"), var("b", "{{a}}")]));
    assert!(out.url.contains("{{a}}"), "{}", out.url);
    let rec = issues
        .iter()
        .find(|i| i.diagnostic.code == "template.recursion")
        .unwrap_or_else(|| panic!("{issues:?}"));
    assert_eq!(rec.diagnostic.args["name"], "a");

    // Through the engine the send returns (no hang) with the warning.
    let server = serve_ok();
    let h = with_headers(request("H", "GET", &server.base), &[("X-A", "{{a}}")]);
    let hid = h.id;
    let fx = single(
        vec![h],
        vec![var("a", "{{b}}"), var("b", "{{a}}")],
        engine(),
    )
    .await;
    let r = tokio::time::timeout(Duration::from_secs(20), fx.send(hid))
        .await
        .expect("send hangs on a cycle")
        .unwrap();
    let (_, _, warnings) = crate::m3::common::completed(r);
    assert!(
        !with_code(&warnings, "template.recursion").is_empty(),
        "{warnings:?}"
    );
    assert!(server.last().header("x-a").unwrap().contains("{{a}}"));
}

#[test]
fn ac05_h_whitespace_trimmed_unclosed_and_empty_literal() {
    let r = with_headers(
        request("R", "GET", "http://h/{{ host }}"),
        &[("X-Open", "a {{host"), ("X-Empty", "b {{}} c")],
    );
    let (out, issues) = pure_resolve(&r, &globals(vec![var("host", "v")]));
    assert_eq!(out.url, "http://h/v");
    assert_eq!(out.headers[0].value, "a {{host");
    assert_eq!(out.headers[1].value, "b {{}} c");
    assert!(issues.is_empty(), "{issues:?}");
}

#[tokio::test]
async fn ac05_i_dynamic_env_and_response_values_inserted_verbatim() {
    let key = "SR_M3_T0_VERBATIM";
    assert!(std::env::var(key).is_err());
    let server = serve(|hit| {
        if hit.path() == "/src" {
            Reply::new(200, "{{x}}")
        } else {
            Reply::ok()
        }
    });
    let src = request("Src", "GET", &format!("{}/src", server.base));
    let usev = with_headers(
        request("Use", "GET", &format!("{}/use", server.base)),
        &[
            ("X-Dyn", "{{$uuid}}"),
            ("X-Env", &format!("{{{{process.env.{key}}}}}")),
            ("X-Resp", "{{response(\"Src\").body}}"),
        ],
    );
    let ids = (src.id, usev.id);
    let source: sendrook_engine::DynamicSource = std::sync::Arc::new(|_| "{{x}}".to_string());
    let fx = single(vec![src, usev], vec![], engine_with(source)).await;
    write_file(&fx.path(".env"), format!("{key}={{{{x}}}}\n").as_bytes());

    fx.ok(ids.0).await;
    let (_, _, warnings) = fx.ok(ids.1).await;
    let hit = server.last();
    assert_eq!(hit.header("x-dyn").as_deref(), Some("{{x}}"));
    assert_eq!(hit.header("x-env").as_deref(), Some("{{x}}"));
    assert_eq!(hit.header("x-resp").as_deref(), Some("{{x}}"));
    assert!(warnings.is_empty(), "{warnings:?}");
}

// ---------------------------------------------------------------- AC-06

#[tokio::test]
async fn ac06_a_undefined_kept_on_wire_with_located_warning() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-A", "{{missing}}")]);
    let id = r.id;
    let fx = single(vec![r], vec![], engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-a").as_deref(), Some("{{missing}}"));
    let w = with_code(&warnings, "template.undefined");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["name"], "missing");
    assert_eq!(w[0].args["field"], "header.value");
    assert_eq!(w[0].args["index"], "0");
}

#[tokio::test]
async fn ac06_b_spans_bytes_in_analyze_utf16_in_variable_context() {
    let r = with_headers(
        request("R", "GET", "http://h/"),
        &[("X-A", "é {{missing}}"), ("X-B", "😀{{x}}")],
    );
    let id = r.id;
    let issues = analyze(&r, &VarScopes::default());
    let at = |index: u32| {
        issues
            .iter()
            .find(|i| matches!(i.field, TemplateField::Header { index: n, part: KvPart::Value } if n == index))
            .unwrap_or_else(|| panic!("no issue on header {index}: {issues:?}"))
    };
    assert_eq!((at(0).start, at(0).end), (3, 14));
    assert_eq!(at(0).diagnostic.code, "template.undefined");
    assert_eq!((at(1).start, at(1).end), (4, 9));
    assert_eq!(utf16_span("é {{missing}}", 3, 14), (2, 13));
    assert_eq!(utf16_span("😀{{x}}", 4, 9), (2, 7));

    let fx = single(vec![r], vec![], engine()).await;
    let ctx = fx.engine.variable_context(id).await.unwrap();
    let at = |index: u32| {
        ctx.issues
            .iter()
            .find(|i| matches!(i.field, TemplateField::Header { index: n, part: KvPart::Value } if n == index))
            .unwrap_or_else(|| panic!("no issue on header {index}: {:?}", ctx.issues))
    };
    assert_eq!((at(0).start, at(0).end), (2, 13));
    assert_eq!((at(1).start, at(1).end), (2, 7));
}

#[tokio::test]
async fn ac06_c_unknown_dynamic_warns_and_keeps_token() {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-A", "{{$nope}}")]);
    let id = r.id;
    let fx = single(vec![r], vec![], engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-a").as_deref(), Some("{{$nope}}"));
    let w = with_code(&warnings, "template.unknown_dynamic");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["name"], "$nope");
}

#[tokio::test]
async fn ac06_d_each_occurrence_is_its_own_issue() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-A", "{{missing}}-{{missing}}")],
    );
    let id = r.id;
    let issues = analyze(&r, &VarScopes::default());
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert_ne!(issues[0].start, issues[1].start);
    let fx = single(vec![r], vec![], engine()).await;
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(
        with_code(&warnings, "template.undefined").len(),
        2,
        "{warnings:?}"
    );
}

// ---------------------------------------------------------------- AC-07

const UUID_V4: &str = "^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";

#[tokio::test]
async fn ac07_a_injected_source_called_once_per_occurrence() {
    let server = serve_ok();
    let r = raw_body(
        request("R", "POST", &server.base),
        "{{$uuid}}|{{$uuid}}|{{$timestamp}}|{{$randomInt}}",
    );
    let id = r.id;
    let (source, calls) = counting_source();
    let fx = single(vec![r], vec![], engine_with(source)).await;
    fx.ok(id).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 4);
    let body = server.last().body_text();
    let parts: Vec<&str> = body.split('|').collect();
    assert_eq!(parts.len(), 4, "{body}");
    let distinct: std::collections::BTreeSet<&str> = parts.iter().copied().collect();
    assert_eq!(distinct.len(), 4, "{body}");
    assert!(!body.contains("{{"), "{body}");
}

#[tokio::test]
async fn ac07_b_real_uuids_are_distinct_v4() {
    let server = serve_ok();
    let r = raw_body(request("R", "POST", &server.base), "{{$uuid}}|{{$uuid}}");
    let id = r.id;
    let fx = single(vec![r], vec![], engine()).await;
    fx.ok(id).await;
    let body = server.last().body_text();
    let (a, b) = body.split_once('|').unwrap();
    let re = Regex::new(UUID_V4).unwrap();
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
    let fx = single(vec![ts, rnd], vec![], engine()).await;
    fx.ok(ids.0).await;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let t: i64 = server
        .last()
        .header("x-t")
        .unwrap()
        .parse()
        .expect("decimal seconds");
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
    assert!(analyze(&r, &VarScopes::default()).is_empty());
    let (source, calls) = counting_source();
    let fx = single(vec![r], vec![], engine_with(source)).await;
    let curl = fx
        .engine
        .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    assert!(curl.contains("{{$uuid}}"), "{curl}");
    fx.engine.auto_headers(id).await.unwrap();
    let ctx = fx.engine.variable_context(id).await.unwrap();
    assert!(ctx.issues.is_empty(), "{:?}", ctx.issues);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn ac07_e_fresh_value_per_send_and_per_occurrence_through_variables() {
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-U", "{{$uuid}}"), ("X-R", "{{rid}}-{{rid}}")],
    );
    let id = r.id;
    let fx = single(vec![r], vec![var("rid", "{{$uuid}}")], engine()).await;
    fx.ok(id).await;
    let first = server.last();
    fx.ok(id).await;
    let second = server.last();
    assert_ne!(first.header("x-u"), second.header("x-u"));
    let pair = first.header("x-r").unwrap();
    let re = Regex::new(&UUID_V4[1..UUID_V4.len() - 1]).unwrap();
    let found: Vec<&str> = re.find_iter(&pair).map(|m| m.as_str()).collect();
    assert_eq!(found.len(), 2, "{pair}");
    assert_ne!(found[0], found[1], "{pair}");
}

// ---------------------------------------------------------------- AC-08

#[tokio::test]
async fn ac08_c_execute_and_send_for_tab_send_the_same_wire() {
    let server = serve_ok();
    let r = raw_body(
        with_headers(
            request("R", "POST", &format!("{}/{{{{path}}}}", server.base)),
            &[("X-Id", "{{$uuid}}"), ("X-Env", "{{who}}")],
        ),
        r#"{"t":"{{$timestamp}}","n":{{$randomInt}}}"#,
    );
    let id = r.id;
    let mut c = collection("C", vec![Item::Request(r)]);
    c.headers = vec![kv("X-Tenant", "{{tenant}}")];
    c.variables = vec![var("tenant", "acme"), var("path", "p")];
    let mut ws = workspace(vec![c]);
    let dev = environment("Dev", vec![var("who", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open_on(&ws, engine_with(fixed_source())).await;
    fx.select(dev_id).await;

    let (_, a, _) = fx.ok(id).await;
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
    let b = view.sent.expect("sent request in view");
    let shape = |s: &sendrook_model::SentRequest| {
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
    assert_eq!(sent_values(&a, "x-tenant"), ["acme"]);
    assert_eq!(sent_values(&a, "x-env"), ["dev"]);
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
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    ws.variables = vec![var("user", "alice"), var("id", "42")];
    let dev = environment("Dev", vec![var("host", "127.0.0.1"), var("who", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;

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
    let env_key = "SR_M3_T0_CTX_HOME";
    assert!(std::env::var(env_key).is_err());
    let r = with_headers(
        request("R", "GET", "http://h/{{host}}"),
        &[
            ("X-P", "{{p}}"),
            ("X-E", &format!("{{{{process.env.{env_key}}}}}")),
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
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    write_file(
        &fx.path(".env"),
        format!("{env_key}=dotenv-value\n").as_bytes(),
    );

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
    assert!(matches!(info("c1").layer, VarLayer::Collection));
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
    assert!(!dump.contains("default-p"), "{dump}");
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

fn kind_name(k: &TokenKind) -> &'static str {
    match k {
        TokenKind::Variable => "variable",
        TokenKind::Dynamic => "dynamic",
        TokenKind::Env => "env",
        TokenKind::Response => "response",
        TokenKind::InvalidResponse => "invalid_response",
        TokenKind::Invalid => "invalid",
    }
}

#[test]
fn ac09_b_rust_tokenizer_matches_the_shared_fixture() {
    let path = repo_root().join("crates/template/tests/fixtures/tokens.json");
    let cases: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 20, "{} cases", cases.len());
    for case in cases {
        let input = case["input"].as_str().unwrap();
        let want: Vec<(String, String, u64, u64)> = case["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["kind"].as_str().unwrap().to_string(),
                    t["name"].as_str().unwrap().to_string(),
                    t["start"].as_u64().unwrap(),
                    t["end"].as_u64().unwrap(),
                )
            })
            .collect();
        let got: Vec<(String, String, u64, u64)> = tokenize(input)
            .iter()
            .map(|t| {
                let (s, e) = utf16_span(input, t.start, t.end);
                (
                    kind_name(&t.kind).to_string(),
                    t.name.clone(),
                    s as u64,
                    e as u64,
                )
            })
            .collect();
        assert_eq!(got, want, "input {input:?}");
    }
    let inputs: Vec<&str> = cases.iter().map(|c| c["input"].as_str().unwrap()).collect();
    for needle in ["{{ ", "{{$uuid}}", "process.env.", "response(\"", "{{}}"] {
        assert!(
            inputs.iter().any(|i| i.contains(needle)),
            "fixture lacks {needle}"
        );
    }
    assert!(
        inputs.iter().any(|i| !i.is_ascii()),
        "fixture has non-ASCII input"
    );
}
