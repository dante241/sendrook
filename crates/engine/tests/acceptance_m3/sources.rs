//! AC-14 (`.env` / OS env via `process.env`), AC-15 (prompt variables),
//! AC-17 (values never leak into diagnostics, errors, `variable_context`, console),
//! AC-18.b (new codes have en + vi messages).

use std::fs;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};
use sendrook_model::{
    ConsoleFilter, Diagnostic, EnvironmentSelection, Item, SendContext, SnippetLang, VarScopes,
    Variables,
};
use sendrook_template::{TemplateValues, resolve};

use crate::m3::common::{
    Fx, collection, environment, err_of, raw_body, repo_root, request, serve_ok, var, var_prompt,
    vars, with_code, with_headers, workspace, write_file,
};

/// One collection "C" with `reqs`, globals `globals`; opened.
async fn open(reqs: Vec<sendrook_model::Request>, globals: Vec<sendrook_model::Variable>) -> Fx {
    let mut ws = workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )]);
    ws.variables = globals;
    Fx::open(&ws).await
}

fn penv(key: &str) -> String {
    format!("{{{{process.env.{key}}}}}")
}

// ---------------------------------------------------------------- AC-14

#[tokio::test]
async fn ac14_a_dotenv_value_feeds_process_env() {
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
    let fx = open(vec![r], vec![]).await;
    write_file(&fx.path(".env"), b"API_KEY=k1\n");
    let (_, _, warnings) = fx.ok(id).await;
    assert_eq!(server.last().header("x-key").as_deref(), Some("k1"));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac14_a_dotenv_wins_over_os_env() {
    // `PATH` is always set for the test process; `.env` must win.
    assert!(std::env::var("PATH").is_ok());
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-Path", &penv("PATH")), ("X-Home", &penv("HOME"))],
    );
    let id = r.id;
    let fx = open(vec![r], vec![]).await;
    write_file(&fx.path(".env"), b"PATH=from-dotenv\n");
    fx.ok(id).await;
    let hit = server.last();
    assert_eq!(hit.header("x-path").as_deref(), Some("from-dotenv"));
    if let Ok(home) = std::env::var("HOME") {
        assert_eq!(
            hit.header("x-home"),
            Some(home),
            "OS env when .env lacks the key"
        );
    }
}

#[tokio::test]
async fn ac14_b_absent_everywhere_is_undefined() {
    assert!(std::env::var("NOPE").is_err());
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-N", &penv("NOPE"))]);
    let id = r.id;
    let fx = open(vec![r], vec![]).await;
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
    let server = serve_ok();
    let r = with_headers(
        request("R", "GET", &server.base),
        &[("X-Key", &penv("API_KEY"))],
    );
    let id = r.id;
    let fx = open(vec![r], vec![]).await;
    write_file(&fx.path(".env"), b"API_KEY=k1\n");
    fx.ok(id).await;
    assert_eq!(server.last().header("x-key").as_deref(), Some("k1"));
    assert!(std::env::var("API_KEY").is_err(), "engine called set_var");
}

#[tokio::test]
async fn ac14_e_dotenv_syntax_and_invalid_lines() {
    let p = "SR_M3_T0E_";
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
    let fx = open(vec![r], vec![]).await;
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
    let key = "SR_M3_T0_REREAD";
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-K", &penv(key))]);
    let id = r.id;
    let fx = open(vec![r], vec![]).await;
    write_file(&fx.path(".env"), format!("{key}=one\n").as_bytes());
    fx.ok(id).await;
    assert_eq!(server.last().header("x-k").as_deref(), Some("one"));
    fs::write(fx.path(".env"), format!("{key}=two\n")).unwrap();
    fx.ok(id).await;
    assert_eq!(server.last().header("x-k").as_deref(), Some("two"));
}

// ---------------------------------------------------------------- AC-15

/// Request "R" (`X-Otp: {{otp}}`) with env Dev holding prompt `otp` default `000`; selected.
async fn otp_world() -> (Fx, crate::m3::common::Server, sendrook_model::Id) {
    let server = serve_ok();
    let r = with_headers(request("R", "GET", &server.base), &[("X-Otp", "{{otp}}")]);
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    let dev = environment("Dev", vec![var_prompt("otp", "000")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    (fx, server, id)
}

#[tokio::test]
async fn ac15_a_missing_answer_fails_before_network() {
    let (fx, server, id) = otp_world().await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_eq!(e.args()["keys"], "otp");
    assert_eq!(server.count(), 0);
    let fields = fx
        .engine
        .missing_prompts(id, &SendContext::default())
        .await
        .unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].key, "otp");
    assert_eq!(fields[0].default, "000");
}

#[tokio::test]
async fn ac15_b_answer_is_used_for_that_send() {
    let (fx, server, id) = otp_world().await;
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "123")]),
        ..SendContext::default()
    };
    let (_, _, warnings) = fx.ok_ctx(id, ctx).await;
    assert_eq!(server.last().header("x-otp").as_deref(), Some("123"));
    assert!(warnings.is_empty(), "{warnings:?}");
    // Not remembered: the next send asks again.
    assert_eq!(err_of(fx.send(id).await).code(), "template.prompt_required");
}

#[tokio::test]
async fn ac15_g_previews_keep_prompt_literal_without_warning_or_error() {
    let (fx, _server, id) = otp_world().await;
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

    // Pure template: an unanswered prompt stays literal, no issue.
    let r = with_headers(request("R", "GET", "http://h/"), &[("X-Otp", "{{otp}}")]);
    let scopes = VarScopes {
        environment: vec![var_prompt("otp", "000")],
        ..VarScopes::default()
    };
    let env = Variables::new();
    let responses = std::collections::BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &responses,
        functions: None,
    };
    let out = resolve(&r, &scopes, &mut values);
    assert_eq!(out.request.headers[0].value, "{{otp}}");
    assert!(out.issues.is_empty(), "{:?}", out.issues);
}

// ---------------------------------------------------------------- AC-17

fn assert_clean(what: &str, text: &str) {
    assert!(!text.contains("s3cr3t-"), "{what} leaks a value: {text}");
}

fn assert_clean_diags(diags: &[Diagnostic]) {
    for d in diags {
        assert_clean("diagnostic message", &d.message);
        for v in d.args.values() {
            assert_clean("diagnostic arg", v);
        }
    }
}

/// Values `s3cr3t-1…5` in env, global, `.env`, prompt answer, override; plus
/// warnings (undefined, unknown dynamic, recursion through a secret value).
async fn secret_world() -> (
    Fx,
    crate::m3::common::Server,
    sendrook_model::Id,
    SendContext,
) {
    let server = serve_ok();
    let mut base = request("R", "GET", &format!("{}/x", server.base));
    base.params = vec![crate::m3::common::kv("k", &penv("SR_M3_T0_SECRET"))];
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
        "{{token}} {{g}}",
    );
    let id = r.id;
    let mut ws = workspace(vec![collection("C", vec![Item::Request(r)])]);
    ws.variables = vec![
        var("g", "s3cr3t-2"),
        var("loop", "s3cr3t-2{{loop2}}"),
        var("loop2", "{{loop}}"),
    ];
    let dev = environment(
        "Dev",
        vec![var("token", "s3cr3t-1"), var_prompt("otp", "000")],
    );
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    fx.select(dev_id).await;
    write_file(&fx.path(".env"), b"SR_M3_T0_SECRET=s3cr3t-3\n");
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "s3cr3t-4")]),
        overrides: vars(&[("o", "s3cr3t-5")]),
        ..SendContext::default()
    };
    (fx, server, id, ctx)
}

#[tokio::test]
async fn ac17_a_values_never_in_diagnostics_or_errors() {
    let (fx, server, id, ctx) = secret_world().await;
    let (_, _, warnings) = fx.ok_ctx(id, ctx).await;
    assert!(
        server
            .last()
            .header("authorization")
            .unwrap()
            .contains("s3cr3t-1"),
        "fixture sends the value"
    );
    assert!(!with_code(&warnings, "template.undefined").is_empty());
    assert!(
        !with_code(&warnings, "template.recursion").is_empty(),
        "{warnings:?}"
    );
    assert_clean_diags(&warnings);

    // Strict: the error names the problem, not the values.
    let (fx, _server, id, mut ctx) = secret_world().await;
    ctx.strict = true;
    let e = err_of(fx.send_ctx(id, ctx).await);
    assert_eq!(e.code(), "template.strict");
    assert_clean("error message", &e.to_string());
    for v in e.args().values() {
        assert_clean("error arg", v);
    }

    // Prompt required: keys only.
    let (fx, _server, id, _ctx) = secret_world().await;
    let e = err_of(fx.send(id).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_clean("error message", &e.to_string());
    for v in e.args().values() {
        assert_clean("error arg", v);
    }

    // Analysis issues carry no values either.
    let ctx = fx.engine.variable_context(id).await.unwrap();
    for issue in &ctx.issues {
        assert_clean_diags(std::slice::from_ref(&issue.diagnostic));
    }
}

#[tokio::test]
async fn ac17_b_variable_context_omits_dotenv_os_and_prompt_values() {
    let (fx, _server, id, ctx) = secret_world().await;
    fx.ok_ctx(id, ctx).await;
    let vc = fx.engine.variable_context(id).await.unwrap();
    let dump = format!("{vc:?}");
    for leak in ["s3cr3t-3", "s3cr3t-4", "s3cr3t-5"] {
        assert!(!dump.contains(leak), "{leak} in {dump}");
    }
    if let Ok(home) = std::env::var("HOME") {
        assert!(
            vc.variables
                .iter()
                .all(|v| v.value.as_deref() != Some(home.as_str()))
        );
    }
}

#[tokio::test]
async fn ac17_c_console_redacts_authorization_dotenv_and_prompt_answers() {
    let (fx, _server, id, ctx) = secret_world().await;
    fx.ok_ctx(id, ctx).await;
    let snap = fx.engine.console_list(ConsoleFilter::default());
    let listed = format!("{snap:?}");
    for leak in ["s3cr3t-3", "s3cr3t-4"] {
        assert!(!listed.contains(leak), "{leak} in console_list: {listed}");
    }
    let entry = fx.engine.console_get(snap.entries[0].id).unwrap();
    let detail = format!("{entry:?}");
    for leak in ["s3cr3t-1", "s3cr3t-3", "s3cr3t-4"] {
        assert!(!detail.contains(leak), "{leak} in console entry: {detail}");
    }
    assert!(entry.redacted);
    let sent = entry.sent.expect("sent request in entry");
    let auth = sent
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("authorization"))
        .expect("authorization header in entry");
    assert!(auth.value.contains("***"), "{}", auth.value);
}

// ---------------------------------------------------------------- AC-18.b

const NEW_ERRORS: &[&str] = &[
    "template.prompt_required",
    "template.strict",
    "template.chain_ambiguous",
    "template.chain_cycle",
    "template.chain_failed",
    "env.not_found",
    "env.ambiguous",
    "env.duplicate_name",
    "env.invalid_name",
    "vars.stale_revision",
    "vars.env_file_invalid",
];

const NEW_WARNINGS: &[&str] = &[
    "template.undefined",
    "template.unknown_dynamic",
    "template.recursion",
    "template.chain_unknown",
    "template.chain_no_response",
    "template.chain_no_match",
    "template.chain_multiple",
    "template.chain_not_json",
    "vars.env_line_invalid",
];

fn ftl_keys(lang: &str) -> std::collections::BTreeSet<String> {
    let dir = repo_root().join("locales").join(lang);
    let mut keys = std::collections::BTreeSet::new();
    for entry in fs::read_dir(dir).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        for line in text.lines() {
            if line.starts_with(|c: char| c.is_ascii_alphabetic())
                && let Some((k, _)) = line.split_once('=')
            {
                keys.insert(k.trim().to_string());
            }
        }
    }
    keys
}

#[test]
fn ac18_b_new_codes_registered_with_en_and_vi_messages() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let keys = ftl_keys(lang);
        for code in NEW_ERRORS.iter().chain(NEW_WARNINGS) {
            let key = code.replace('.', "-");
            assert!(keys.contains(&key), "locales/{lang} lacks {key}");
        }
    }
}
