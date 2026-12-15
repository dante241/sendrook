//! Export and copy of requests with a plugin auth (M11B).

use std::collections::BTreeMap;

use sendrook_model::{
    Auth, Diagnostic, ExportFormat, PluginAuth, RequestEdit, SnippetLang, TemplateContent,
};

use crate::plugins_support::{W, get_me_auth, workspace_w};

/// `export.auth_unsupported` warnings naming `auth "plugin"`.
fn plugin_unsupported(warnings: &[Diagnostic]) -> usize {
    (warnings.iter())
        .filter(|d| d.code == "export.auth_unsupported")
        .filter(|d| d.args.get("auth").map(String::as_str) == Some("plugin"))
        .count()
}

/// The auth of the request template at `path`.
async fn template_auth(w: &W, path: &str) -> PluginAuth {
    match w.engine().template_read(path).await.unwrap() {
        TemplateContent::Request { request } => match request.auth {
            Auth::Plugin(p) => p,
            other => panic!("auth {other:?}"),
        },
        other => panic!("template {other:?}"),
    }
}

/// `(code, location)` of each warning, sorted.
fn located(warnings: &[Diagnostic]) -> Vec<(String, String)> {
    let mut got: Vec<(String, String)> = (warnings.iter())
        .map(|d| {
            let location = d.args.get("location").cloned().unwrap_or_default();
            (d.code.clone(), location)
        })
        .collect();
    got.sort();
    got
}

/// Installs `auth-const` (left as installed, not approved).
async fn install_auth_const(w: &W) {
    let path = w.m.wasm("auth_const", "auth-const", &[]);
    w.engine().plugin_install(path, false).await.unwrap();
}

fn fields(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
    (rows.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_a_exports_warn_auth_plugin_and_leave_the_secret_out() {
    let w = workspace_w().await;
    install_auth_const(&w).await;
    let engine = w.engine();
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = engine.export_items(w.shop, format).await.unwrap();
        assert!(
            plugin_unsupported(&exported.warnings) > 0,
            "{format:?}: {:?}",
            exported.warnings
        );
        assert!(!exported.text.contains("k-secret-1"), "{format:?}");
    }
    let snippet = engine
        .export_snippet(w.get_me, SnippetLang::Curl, w.ctx().environment)
        .await
        .unwrap();
    assert!(
        plugin_unsupported(&snippet.warnings) > 0,
        "{:?}",
        snippet.warnings
    );
    assert!(!snippet.text.contains("k-secret-1"), "{}", snippet.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_b_template_blanks_the_secret_field_of_the_installed_plugin() {
    let w = workspace_w().await;
    install_auth_const(&w).await;
    let saved = w
        .engine()
        .template_save_from_request(w.get_me, "P", false)
        .await
        .unwrap();
    assert_eq!(
        located(&saved.warnings),
        [(
            "request_template.credential_dropped".to_owned(),
            "auth key".to_owned()
        )]
    );
    let auth = template_auth(&w, &saved.info.path).await;
    assert_eq!(auth.fields, fields(&[("user", "{{user}}"), ("key", "")]));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_c_without_the_plugin_every_literal_field_is_blanked() {
    let w = workspace_w().await;
    let Auth::Plugin(mut auth) = get_me_auth() else {
        unreachable!()
    };
    auth.fields.insert("region".into(), "eu".into());
    w.engine()
        .edit_request(w.get_me, RequestEdit::Auth(Auth::Plugin(auth)))
        .await
        .unwrap();
    let saved = w
        .engine()
        .template_save_from_request(w.get_me, "P", false)
        .await
        .unwrap();
    let dropped = "request_template.credential_dropped".to_owned();
    assert_eq!(
        located(&saved.warnings),
        [
            (dropped.clone(), "auth key".to_owned()),
            (dropped, "auth region".to_owned()),
        ]
    );
    let auth = template_auth(&w, &saved.info.path).await;
    assert_eq!(
        auth.fields,
        fields(&[("user", "{{user}}"), ("key", ""), ("region", "")])
    );
}
