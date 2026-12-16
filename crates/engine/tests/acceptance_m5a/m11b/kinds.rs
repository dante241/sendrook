//! The other plugin kinds and the edges of plugin auth: exports and request templates
//! of a request with plugin auth, template functions (template crate and a send),
//! importers, and themes. AC-29.f is the `plugins_store` runner test's.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-25.a | `ac25_a_exports_drop_plugin_auth_with_a_warning` |
//! | AC-25.b | `ac25_b_template_blanks_secret_fields_of_the_installed_plugin` |
//! | AC-25.c | `ac25_c_template_without_the_plugin_blanks_literal_fields` |
//! | AC-26.a | `ac26_a_references_list_every_function_call` |
//! | AC-26.b | `ac26_b_resolve_calls_the_function_closure_in_order` |
//! | AC-26.c | `ac26_c_analyze_accepts_dotted_names_only` |
//! | AC-26.d | `ac26_d_send_calls_the_function_once_per_token` |
//! | AC-27.a | `ac27_a_function_without_a_plugin_stays_literal` |
//! | AC-27.b | `ac27_b_function_of_a_disabled_plugin_stays_literal` |
//! | AC-27.c | `ac27_c_variable_context_lists_enabled_functions` |
//! | AC-27.d | `ac27_d_functions_and_prefixes_are_unique` |
//! | AC-28.a | `ac28_a_importer_reads_what_detect_cannot` |
//! | AC-28.b | `ac28_b_known_formats_never_ask_the_plugin` |
//! | AC-28.c | `ac28_c_other_extensions_fail_as_before_text_asks_every_importer` |
//! | AC-28.d | `ac28_d_disabled_bad_output_and_unfit_bytes` |
//! | AC-29.a | `ac29_a_new_plugin_themes_are_not_listed` |
//! | AC-29.b | `ac29_b_approved_plugin_theme_is_listed_and_can_be_chosen` |
//! | AC-29.c | `ac29_c_disabling_hides_the_theme_in_use` |
//! | AC-29.d | `ac29_d_theme_of_an_enabled_plugin_is_there_at_restart` |
//! | AC-29.e | `ac29_e_invalid_inline_theme_is_refused` |

use std::collections::BTreeMap;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Auth, EnvironmentSelection, ExportFormat, ImportBatch, ImportFormat, PluginRef, Request,
    RequestKind, SnippetLang, TemplateContent, ThemeSource, VarScopes, Variables,
};
use sendrook_template::{ChainValue, References, TemplateValues, analyze, references, resolve};
use serde_json::json;

use super::support::*;

const AURORA: &str = "plugin:aurora-themes:aurora";
const DEFAULT: &str = "builtin:sendrook-default";
const FN_QUERY: &str = "a={{$faker.name}}&b={{$faker.name}}";

fn auth_unsupported(warnings: &[sendrook_model::Diagnostic]) -> bool {
    (warnings.iter()).any(|d| {
        d.code == "export.auth_unsupported"
            && d.args.get("auth").map(String::as_str) == Some("plugin")
    })
}

#[tokio::test]
async fn ac25_a_exports_drop_plugin_auth_with_a_warning() {
    let w = workspace_w().await;
    let e = w.engine();
    // HAR export takes a container (a single request gives `export.not_a_container`),
    // so every export uses `Shop`, the collection that holds `Get me`.
    for (what, id, format) in [
        ("postman", w.shop, ExportFormat::Postman),
        ("har", w.shop, ExportFormat::Har),
        ("openapi", w.shop, ExportFormat::Openapi3),
    ] {
        let out = must(e.export_items(id, format).await);
        assert!(
            auth_unsupported(&out.warnings),
            "{what}: {:?}",
            out.warnings
        );
        assert!(!out.text.contains("k-secret-1"), "{what} holds the key");
        if what == "har" {
            // The entry of `Get me` (its `Accept` header) is in the HAR, and the
            // warning is that request's.
            assert!(out.text.contains("\"Accept\""), "{}", out.text);
            let location = (out.warnings.iter())
                .find(|d| d.code == "export.auth_unsupported")
                .and_then(|d| d.args.get("location"));
            assert_eq!(location.map(String::as_str), Some("Shop / Get me"));
        }
    }
    let curl = must(
        e.export_snippet(w.get_me, SnippetLang::Curl, EnvironmentSelection::Id(w.dev))
            .await,
    );
    assert!(
        auth_unsupported(&curl.warnings),
        "curl: {:?}",
        curl.warnings
    );
    assert!(!curl.text.contains("k-secret-1"));
}

/// The fields of the plugin auth of the request template saved from `Get me`, and
/// the save warnings.
async fn template_fields(
    w: &W,
) -> (
    BTreeMap<String, String>,
    Vec<(String, BTreeMap<String, String>)>,
) {
    let saved = must(
        w.engine()
            .template_save_from_request(w.get_me, "P", false)
            .await,
    );
    let request = match must(w.engine().template_read(&saved.info.path).await) {
        TemplateContent::Request { request } => request,
        other => panic!("not a request template: {other:?}"),
    };
    let fields = match request.auth {
        Auth::Plugin(p) => p.fields,
        other => panic!("auth {other:?}"),
    };
    let mut warnings = coded(&saved.warnings);
    warnings.sort();
    (fields, warnings)
}

fn dropped(location: &str) -> (String, BTreeMap<String, String>) {
    (
        "request_template.credential_dropped".to_owned(),
        args(&[("location", location)]),
    )
}

#[tokio::test]
async fn ac25_b_template_blanks_secret_fields_of_the_installed_plugin() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (fields, warnings) = template_fields(&w).await;
    assert_eq!(fields, args(&[("user", "{{user}}"), ("key", "")]));
    assert_eq!(warnings, [dropped("auth key")]);
}

#[tokio::test]
async fn ac25_c_template_without_the_plugin_blanks_literal_fields() {
    let w = workspace_w().await;
    w.get_me_auth(
        "auth-const",
        "token",
        &[
            ("user", "{{user}}"),
            ("key", "k-secret-1"),
            ("region", "eu"),
        ],
    )
    .await;
    let (fields, warnings) = template_fields(&w).await;
    assert_eq!(
        fields,
        args(&[("user", "{{user}}"), ("key", ""), ("region", "")])
    );
    assert_eq!(warnings, [dropped("auth key"), dropped("auth region")]);
}

fn fn_request(url: &str) -> Request {
    let mut r = Request::new_of_kind("Fn", RequestKind::Http);
    r.method = "GET".into();
    r.url = url.into();
    r
}

const FN_URL: &str = "http://h.test/echo?a={{$faker.name}}&b={{$faker.name}}";

#[test]
fn ac26_a_references_list_every_function_call() {
    let refs = references(&fn_request(FN_URL), &VarScopes::default());
    assert_eq!(refs.functions, ["faker.name", "faker.name"]);
    assert!(References::default().functions.is_empty());
}

#[test]
fn ac26_b_resolve_calls_the_function_closure_in_order() {
    let env = Variables::new();
    let responses: BTreeMap<String, ChainValue> = BTreeMap::new();
    let mut calls = Vec::new();
    let mut f = |name: &str| {
        calls.push(name.to_owned());
        Some(format!("v{}", calls.len()))
    };
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &responses,
        functions: Some(&mut f),
    };
    let r = resolve(&fn_request(FN_URL), &VarScopes::default(), &mut values);
    assert!(r.request.url.ends_with("?a=v1&b=v2"), "{}", r.request.url);
    assert_eq!(calls, ["faker.name", "faker.name"]);

    for closure in [false, true] {
        let mut none = |_: &str| None;
        let mut values = TemplateValues {
            dynamic: None,
            process_env: &env,
            responses: &responses,
            functions: if closure { Some(&mut none) } else { None },
        };
        let r = resolve(&fn_request(FN_URL), &VarScopes::default(), &mut values);
        assert!(r.request.url.ends_with(FN_QUERY), "{}", r.request.url);
        assert!(
            r.issues
                .iter()
                .all(|i| i.diagnostic.code != "template.unknown_dynamic"),
            "{:?}",
            r.issues
        );
    }
}

#[test]
fn ac26_c_analyze_accepts_dotted_names_only() {
    let ok = analyze(
        &fn_request("http://h.test/{{$faker.name}}"),
        &VarScopes::default(),
    );
    assert!(ok.is_empty(), "{ok:?}");
    let bad = analyze(
        &fn_request("http://h.test/{{$nope}}"),
        &VarScopes::default(),
    );
    assert!(
        bad.iter()
            .any(|i| i.diagnostic.code == "template.unknown_dynamic"),
        "{bad:?}"
    );
}

#[tokio::test]
async fn ac26_d_send_calls_the_function_once_per_token() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    let sent = w.completed(w.fn_req).await;
    assert_eq!(w.s.got()[0].query, "a=Ada&b=Ada");
    assert_eq!(sent.plugin_logs("faker"), ["faker.name", "faker.name"]);
}

async fn literal_send(w: &W) {
    let sent = w.completed(w.fn_req).await;
    assert_eq!(unbrace(&w.s.got().pop().unwrap().query), FN_QUERY);
    let unknown = with_code(&sent.warnings, "plugin.function_unknown");
    assert_eq!(unknown.len(), 1, "{:?}", sent.warnings);
    assert_eq!(unknown[0].args, args(&[("name", "faker.name")]));
}

#[tokio::test]
async fn ac27_a_function_without_a_plugin_stays_literal() {
    let w = workspace_w().await;
    literal_send(&w).await;
}

#[tokio::test]
async fn ac27_b_function_of_a_disabled_plugin_stays_literal() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    must(w.engine().plugin_set_enabled("faker", false).await);
    literal_send(&w).await;
}

#[tokio::test]
async fn ac27_c_variable_context_lists_enabled_functions() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    let ctx = must(w.engine().variable_context(w.fn_req).await);
    assert_eq!(ctx.functions, ["faker.name"]);
    must(w.engine().plugin_set_enabled("faker", false).await);
    let ctx = must(w.engine().variable_context(w.fn_req).await);
    assert!(ctx.functions.is_empty(), "{:?}", ctx.functions);
}

#[tokio::test]
async fn ac27_d_functions_and_prefixes_are_unique() {
    let m = M::new();
    m.install("fn_const", "fn_const", &[]).await;
    let mut faker2 = manifest_of("fn_const", &[]);
    faker2["id"] = json!("faker2");
    let dir = m.folder("faker2", &faker2, "fn_const", &[]);
    let (code, a) = fail(m.engine.plugin_install(dir, false).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.function_taken",
            args(&[("name", "faker.name"), ("plugin", "faker")])
        )
    );

    m.install("auth_vars", "auth_vars", &[]).await;
    let mut vars2 = manifest_of("auth_vars", &[]);
    vars2["id"] = json!("vars2");
    let dir = m.folder("vars2", &vars2, "auth_vars", &[]);
    let (code, a) = fail(m.engine.plugin_install(dir, false).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.prefix_taken",
            args(&[("prefix", "demo"), ("plugin", "auth-vars")])
        )
    );

    let again = m.wasm("fn_const", "fn_const", &[]);
    must(m.engine.plugin_install(again, true).await);
}

/// What an import preview came to: the error code and args (of the call or of its
/// only source), or `format:<format>`.
fn outcome(r: Result<ImportBatch, EngineError>) -> (String, BTreeMap<String, String>) {
    let batch = match r {
        Err(e) => return coded_err(&e),
        Ok(b) => b,
    };
    let source = &batch.sources[0];
    match (&source.error, &source.format) {
        (Some(e), _) => (e.code.clone(), e.detail.clone()),
        (None, Some(f)) => (format!("format:{}", json!(f)), BTreeMap::new()),
        (None, None) => panic!("source without format or error: {source:?}"),
    }
}

async fn preview(e: &Engine, bytes: &[u8], name: &str) -> (String, BTreeMap<String, String>) {
    outcome(e.import_preview(bytes.to_vec(), name.into()).await)
}

const TC: &[u8] = b"{\"tc\":1}";

#[tokio::test]
async fn ac28_a_importer_reads_what_detect_cannot() {
    let w = workspace_w().await;
    w.m.install("import_const", "import_const", &[]).await;
    let batch = must(
        w.engine()
            .import_preview(TC.to_vec(), "x.json".into())
            .await,
    );
    let source = &batch.sources[0];
    assert_eq!(source.format, Some(ImportFormat::Plugin), "{source:?}");
    assert_eq!(
        source.plugin,
        Some(PluginRef {
            id: "thunder".into(),
            label: "Thunder Client".into(),
        })
    );
    assert_eq!(source.items.len(), 1, "{:?}", source.items);
    assert_eq!(source.items[0].name, "Thunder");
    assert_eq!(source.items[0].requests, 1);
}

#[tokio::test]
async fn ac28_b_known_formats_never_ask_the_plugin() {
    let w = workspace_w().await;
    w.m.install("import_const", "import_const", &[]).await;
    let postman = json!({
        "info": {
            "name": "P",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": []
    })
    .to_string();
    let batch = must(
        w.engine()
            .import_preview(postman.into_bytes(), "x.json".into())
            .await,
    );
    assert_eq!(
        batch.sources[0].format,
        Some(ImportFormat::PostmanCollection)
    );
    assert_eq!(batch.sources[0].plugin, None);
}

#[tokio::test]
async fn ac28_c_other_extensions_fail_as_before_text_asks_every_importer() {
    let w = workspace_w().await;
    let before = preview(w.engine(), TC, "x.yaml").await;
    assert!(!before.0.starts_with("format:"), "{before:?}");
    w.m.install("import_const", "import_const", &[]).await;
    assert_eq!(preview(w.engine(), TC, "x.yaml").await, before);
    let text = outcome(
        w.engine()
            .import_preview_text(String::from_utf8(TC.to_vec()).unwrap())
            .await,
    );
    assert_eq!(text.0, "format:\"plugin\"");
}

#[tokio::test]
async fn ac28_d_disabled_bad_output_and_unfit_bytes() {
    let w = workspace_w().await;
    let mut big = TC.to_vec();
    big.resize(8_388_609, b' ');
    let latin1: &[u8] = b"{\"tc\":\"\xe9\"}";
    let mut baseline = Vec::new();
    for bytes in [TC, latin1, &big] {
        baseline.push(preview(w.engine(), bytes, "x.json").await);
    }
    w.m.install("import_const", "import_const", &[]).await;
    must(w.engine().plugin_set_enabled("thunder", false).await);
    assert_eq!(preview(w.engine(), TC, "x.json").await, baseline[0]);
    must(w.engine().plugin_set_enabled("thunder", true).await);
    assert_eq!(preview(w.engine(), latin1, "x.json").await, baseline[1]);
    assert_eq!(preview(w.engine(), &big, "x.json").await, baseline[2]);

    let m = M::new();
    m.install(
        "import_const",
        "import_const",
        &[("__PARSE__", r#"{"collections":7}"#)],
    )
    .await;
    let (code, a) = preview(&m.engine, TC, "x.json").await;
    assert_eq!(code, "plugin.abi", "{a:?}");
    assert_eq!(a["plugin"], "thunder");
    assert!(a.contains_key("reason"), "{a:?}");
}

fn lists_aurora(themes: &sendrook_model::ThemeCatalog) -> bool {
    themes.themes.iter().any(|t| t.id == AURORA)
}

/// Chooses colour theme `id` on `engine`.
fn choose(engine: &Engine, id: &str) {
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings.clone();
    settings.color_theme = Some(id.into());
    must(engine.set_user_settings_checked(settings, snap.revision));
}

#[tokio::test]
async fn ac29_a_new_plugin_themes_are_not_listed() {
    let m = M::new();
    m.install_new("theme_only", "theme_only", &[]).await;
    assert!(!lists_aurora(&must(m.engine.themes().await)));
}

#[tokio::test]
async fn ac29_b_approved_plugin_theme_is_listed_and_can_be_chosen() {
    let m = M::new();
    m.install("theme_only", "theme_only", &[]).await;
    let themes = must(m.engine.themes().await);
    let t = (themes.themes.iter())
        .find(|t| t.id == AURORA)
        .expect("Aurora listed");
    assert_eq!(t.name, "Aurora");
    assert_eq!(
        t.source,
        ThemeSource::Plugin {
            plugin_id: "aurora-themes".into()
        }
    );
    assert!(t.dark);
    choose(&m.engine, AURORA);
    assert_eq!(m.engine.active_theme().info.id, AURORA);
}

#[tokio::test]
async fn ac29_c_disabling_hides_the_theme_in_use() {
    let m = M::new();
    m.install("theme_only", "theme_only", &[]).await;
    choose(&m.engine, AURORA);
    must(m.engine.plugin_set_enabled("aurora-themes", false).await);
    let themes = must(m.engine.themes().await);
    assert!(!lists_aurora(&themes));
    assert_eq!(themes.active.info.id, DEFAULT);
    assert!(
        has(&themes.warnings, "color_theme.missing", &[("id", AURORA)]),
        "{:?}",
        themes.warnings
    );
    assert_eq!(
        m.engine
            .user_settings_snapshot()
            .settings
            .color_theme
            .as_deref(),
        Some(AURORA)
    );
}

#[tokio::test]
async fn ac29_d_theme_of_an_enabled_plugin_is_there_at_restart() {
    let m = M::new();
    m.install("theme_only", "theme_only", &[]).await;
    choose(&m.engine, AURORA);
    must(m.engine.plugin_set_enabled("aurora-themes", false).await);
    must(m.engine.plugin_set_enabled("aurora-themes", true).await);
    let engine = m.restart();
    let themes = must(engine.themes().await);
    assert!(lists_aurora(&themes));
    assert_eq!(themes.active.info.id, AURORA);
}

#[tokio::test]
async fn ac29_e_invalid_inline_theme_is_refused() {
    let m = M::new();
    let mut manifest = manifest_of("theme_only", &[]);
    manifest["id"] = json!("badtheme");
    manifest["provides"]["themes"] = json!([{"schema": "sendrook.theme/1"}]);
    let dir = m.folder("badtheme", &manifest, "theme_only", &[]);
    let (code, a) = fail(m.engine.plugin_install(dir, false).await);
    assert_eq!(code, "plugin.manifest_invalid");
    assert_eq!(a["reason"], "provides.themes[0]");
}
