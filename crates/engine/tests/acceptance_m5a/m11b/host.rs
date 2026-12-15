//! What a plugin may do through the host while `Get me` is sent on workspace W:
//! network requests (grant + host globs, no workspace cookies/auth, no redirects, 20
//! requests, 8 MiB bodies, never interpolated), variables under its prefix (in memory,
//! masked), secrets, and its log lines (masked before cut, 4 096 bytes, 500 lines).
//! AC-19.c (`tracing` output) has no subscriber this binary can install; it is the
//! `plugins_host` runner test's.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-17.a | `ac17_a_plugin_request_skips_workspace_auth_cookies_and_history` |
//! | AC-17.b | `ac17_b_network_grant_off_is_denied_with_a_warning` |
//! | AC-17.c | `ac17_c_host_outside_the_globs_is_denied` |
//! | AC-17.d | `ac17_d_redirects_are_not_followed` |
//! | AC-17.e | `ac17_e_twenty_requests_per_call` |
//! | AC-17.f | `ac17_f_large_bodies_are_cut_for_the_guest` |
//! | AC-17.g | `ac17_g_plugin_strings_are_never_interpolated` |
//! | AC-18.a | `ac18_a_var_set_reaches_a_later_send` |
//! | AC-18.b | `ac18_b_plugin_variables_stay_in_memory_and_masked` |
//! | AC-18.c | `ac18_c_keys_outside_the_prefix_are_denied` |
//! | AC-18.d | `ac18_d_variables_grant_off_denies_var_set` |
//! | AC-18.e | `ac18_e_other_keys_need_secrets_prefix_keys_do_not` |
//! | AC-19.a | `ac19_a_secret_values_reach_the_guest_masked_in_logs` |
//! | AC-19.b | `ac19_b_unknown_key_reads_null` |
//! | AC-20.a | `ac20_a_plugin_log_lines_join_the_script_logs` |
//! | AC-20.b | `ac20_b_log_lines_and_length_are_capped` |
//! | AC-20.c | `ac20_c_secret_fields_are_masked_in_the_logged_input` |
//! | AC-20.d | `ac20_d_masking_happens_before_cutting` |

use sendrook_model::{ConsoleLevel, Id, KeyValue, PluginGrants, RequestEdit};

use super::support::*;

/// "Send R" from a tab (only those go to history); gives the lines plugin `plugin`
/// logged, read from the console entry `name` of the send.
async fn tab_send(w: &W, id: Id, name: &str, plugin: &str) -> Vec<String> {
    let cancel = sendrook_engine::CancellationToken::new();
    must(w.engine().send_for_tab("t1", id, w.ctx(), cancel).await);
    let prefix = format!("{plugin}: ");
    (entry(w.engine(), id, name).script_logs.iter())
        .filter_map(|l| l.text.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

/// W with fixture `auth_http` (`vars`, `__URL__` = `url`) installed with `g` and set
/// as the auth of `Get me`.
async fn http_w(w: W, url: &str, more: &[(&str, &str)], g: PluginGrants) -> W {
    let mut vars = vec![("__URL__", url)];
    vars.extend_from_slice(more);
    w.m.install_with("auth_http", "auth_http", &vars, g).await;
    w.get_me_auth("auth-http", "http", &[]).await;
    w
}

/// W with fixture `auth_vars` (`vars`) installed with `g` as the auth of `Get me`.
async fn vars_w(vars: &[(&str, &str)], g: PluginGrants) -> W {
    let w = workspace_w().await;
    w.m.install_with("auth_vars", "auth_vars", vars, g).await;
    w.get_me_auth("auth-vars", "vars", &[]).await;
    w
}

fn denied(sent: &Sent, permission: &str, target: &str, plugin: &str) {
    assert!(
        has(
            &sent.warnings,
            "plugin.permission_denied",
            &[
                ("plugin", plugin),
                ("permission", permission),
                ("target", target)
            ]
        ),
        "{:?}",
        sent.warnings
    );
}

const DENIED: &str = r#"{"error":{"code":"plugin.permission_denied","#;

#[tokio::test]
async fn ac17_a_plugin_request_skips_workspace_auth_cookies_and_history() {
    let w = workspace_w().await;
    let url = w.s.url("/echo?set=1");
    let w = http_w(w, &url, &[], ALL).await;
    let before = history_count(w.engine()).await;
    let logs = tab_send(&w, w.get_me, "Get me", "auth-http").await;

    let plugin = w.s.got_at("/echo", "set=1");
    assert_eq!(plugin.len(), 1, "{:?}", w.s.got());
    assert_eq!(plugin[0].method, "GET");
    assert_eq!(plugin[0].header("authorization"), None);
    assert_eq!(plugin[0].header("cookie"), None);
    let main = w.s.got_at("/echo", "");
    assert_eq!(main.len(), 1, "{:?}", w.s.got());
    assert_eq!(main[0].header("x-http"), Some("done"));
    assert!(
        main[0]
            .header("cookie")
            .is_some_and(|c| c.contains("sid=c1")),
        "{:?}",
        main[0].headers
    );

    assert!(
        logs[0].starts_with(r#"{"ok":{"status":200,"truncated":false,"#),
        "{logs:?}"
    );
    assert_eq!(history_count(w.engine()).await, before + 1);
    let jar = must(w.engine().cookies_list().await);
    assert!(
        jar.cookies.iter().all(|c| c.name != "p"),
        "{:?}",
        jar.cookies
    );
    entry(w.engine(), w.get_me, "auth-http: GET 127.0.0.1");
}

#[tokio::test]
async fn ac17_b_network_grant_off_is_denied_with_a_warning() {
    let w = workspace_w().await;
    let url = w.s.url("/echo");
    let w = http_w(w, &url, &[], grants(false, true, true)).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-http");
    assert!(logs[0].starts_with(DENIED), "{logs:?}");
    denied(&sent, "network", &url, "auth-http");
    assert_eq!(w.s.got().len(), 1, "only the main request: {:?}", w.s.got());
}

#[tokio::test]
async fn ac17_c_host_outside_the_globs_is_denied() {
    let w = workspace_w().await;
    let url = format!("http://127.0.0.2:{}/echo", w.s.port);
    let w = http_w(w, &url, &[], ALL).await;
    let sent = w.completed(w.get_me).await;
    denied(&sent, "network", &url, "auth-http");
    assert_eq!(w.s.got().len(), 1, "{:?}", w.s.got());
}

#[tokio::test]
async fn ac17_d_redirects_are_not_followed() {
    let w = workspace_w().await;
    let url = w.s.url("/redirect");
    let w = http_w(w, &url, &[], ALL).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-http");
    assert!(logs[0].contains(r#""status":302"#), "{logs:?}");
    assert!(w.s2.got().is_empty(), "{:?}", w.s2.got());
}

#[tokio::test]
async fn ac17_e_twenty_requests_per_call() {
    let w = workspace_w().await;
    let url = w.s.url("/echo?p=1");
    let w = http_w(w, &url, &[("__COUNT__", "21")], ALL).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(w.s.got_at("/echo", "p=1").len(), 20);
    let logs = sent.plugin_logs("auth-http");
    assert_eq!(logs.len(), 21, "{logs:?}");
    assert!(
        logs[20].contains(r#""code":"plugin.network_limit""#),
        "{}",
        logs[20]
    );
}

#[tokio::test]
async fn ac17_f_large_bodies_are_cut_for_the_guest() {
    let w = workspace_w().await;
    let url = w.s.url("/big");
    let w = http_w(w, &url, &[], ALL).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-http");
    assert!(
        logs[0].starts_with(r#"{"ok":{"status":200,"truncated":true,"#),
        "{}",
        &logs[0][..logs[0].len().min(80)]
    );
    let e = entry(w.engine(), w.get_me, "auth-http: GET 127.0.0.1");
    let response = e.response.expect("response of the plugin request");
    assert_eq!(response.body.original_bytes, 8_388_608);
}

#[tokio::test]
async fn ac17_g_plugin_strings_are_never_interpolated() {
    let w = workspace_w().await;
    let url = w.s.url("/echo?k={{api_secret}}");
    let w = http_w(w, &url, &[], grants(true, true, false)).await;
    w.completed(w.get_me).await;
    let plugin: Vec<Got> = (w.s.got().into_iter())
        .filter(|g| g.query.starts_with("k="))
        .collect();
    assert_eq!(plugin.len(), 1, "{:?}", w.s.got());
    assert_eq!(unbrace(&plugin[0].query), "k={{api_secret}}");
    for g in w.s.got() {
        assert!(!g.query.contains("s3cret"), "{g:?}");
        assert!(g.headers.values().all(|v| !v.contains("s3cret")), "{g:?}");
    }
}

/// Request `B` (`X-T: {{demo.token}}`, no auth) on `/echo?b=1`.
async fn request_b(w: &W) -> sendrook_model::Id {
    w.add_request(
        "B",
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url(w.s.url("/echo?b=1")),
            RequestEdit::Headers(vec![KeyValue::new("X-T", "{{demo.token}}")]),
            RequestEdit::Auth(sendrook_model::Auth::None),
        ],
    )
    .await
}

#[tokio::test]
async fn ac18_a_var_set_reaches_a_later_send() {
    let w = vars_w(&[], ALL).await;
    let b = request_b(&w).await;
    let a = w.completed(w.get_me).await;
    w.completed(b).await;
    let got = w.s.got_at("/echo", "b=1");
    assert_eq!(got.len(), 1, "{:?}", w.s.got());
    assert_eq!(got[0].header("x-t"), Some("t-1"));
    assert_eq!(a.plugin_logs("auth-vars")[0], r#"{"ok":null}"#);
}

#[tokio::test]
async fn ac18_b_plugin_variables_stay_in_memory_and_masked() {
    let w = vars_w(&[], ALL).await;
    let b = request_b(&w).await;
    let files = w.files();
    let writes = w.m.secrets.writes();
    w.completed(w.get_me).await;
    tab_send(&w, b, "B", "auth-vars").await;
    assert_eq!(w.files(), files, "files under W changed");
    assert_eq!(w.m.secrets.writes(), writes, "secret store written");
    let e = entry(w.engine(), b, "B");
    assert_eq!(sent_header(e.sent.as_ref().unwrap(), "X-T"), Some("***"));
    let h = history(w.engine(), b).await;
    assert_eq!(sent_header(h[0].sent.as_ref().unwrap(), "X-T"), Some("***"));
    assert!(!entry_json(&e).contains("t-1") && !history_json(&h[0]).contains("t-1"));
}

#[tokio::test]
async fn ac18_c_keys_outside_the_prefix_are_denied() {
    let w = vars_w(&[("__SET_KEY__", "other.x")], ALL).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-vars");
    assert!(logs[0].starts_with(DENIED), "{logs:?}");
    denied(&sent, "variables", "other.x", "auth-vars");
}

#[tokio::test]
async fn ac18_d_variables_grant_off_denies_var_set() {
    let w = vars_w(&[], grants(true, false, true)).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-vars");
    assert!(logs[0].starts_with(DENIED), "{logs:?}");
    denied(&sent, "variables", "demo.token", "auth-vars");
}

#[tokio::test]
async fn ac18_e_other_keys_need_secrets_prefix_keys_do_not() {
    let w = vars_w(&[("__GET_KEY__", "user")], grants(true, true, false)).await;
    let sent = w.completed(w.get_me).await;
    assert!(sent.plugin_logs("auth-vars")[1].starts_with(DENIED));
    denied(&sent, "secrets", "user", "auth-vars");

    let w = vars_w(&[("__GET_KEY__", "demo.token")], grants(true, true, false)).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(sent.plugin_logs("auth-vars")[1], r#"{"ok":"***"}"#);
    let e = entry(w.engine(), w.get_me, "Get me");
    assert!(
        e.script_logs
            .iter()
            .any(|l| l.text == r#"auth-vars: {"ok":"***"}"#),
        "{:?}",
        e.script_logs
    );
}

#[tokio::test]
async fn ac19_a_secret_values_reach_the_guest_masked_in_logs() {
    let w = vars_w(&[], ALL).await;
    let logs = tab_send(&w, w.get_me, "Get me", "auth-vars").await;
    assert_eq!(logs[1], r#"{"ok":"***"}"#);
    let e = entry(w.engine(), w.get_me, "Get me");
    assert!(!entry_json(&e).contains("s3cret"));
    let h = history(w.engine(), w.get_me).await;
    assert!(!history_json(&h[0]).contains("s3cret"));
}

#[tokio::test]
async fn ac19_b_unknown_key_reads_null() {
    let w = vars_w(&[("__GET_KEY__", "missing")], ALL).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(sent.plugin_logs("auth-vars")[1], r#"{"ok":null}"#);
}

#[tokio::test]
async fn ac20_a_plugin_log_lines_join_the_script_logs() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(sent.script_logs.len(), 1, "{:?}", sent.script_logs);
    assert_eq!(sent.script_logs[0].level, ConsoleLevel::Log);
    assert!(sent.script_logs[0].text.starts_with("auth-const: {"));
    let e = entry(w.engine(), w.get_me, "Get me");
    assert_eq!(e.script_logs, sent.script_logs);
}

#[tokio::test]
async fn ac20_b_log_lines_and_length_are_capped() {
    let w = workspace_w().await;
    let url = w.s.url("/echo?p=1");
    let w = http_w(w, &url, &[("__COUNT__", "501")], grants(false, true, true)).await;
    let sent = w.completed(w.get_me).await;
    assert_eq!(sent.plugin_logs("auth-http").len(), 500);
    assert_eq!(w.s.got().len(), 1, "no plugin request went out");

    let w = workspace_w().await;
    let url = w.s.url("/big");
    let w = http_w(w, &url, &[], ALL).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-http");
    assert!(logs[0].len() <= 4096, "{}", logs[0].len());
}

#[tokio::test]
async fn ac20_c_secret_fields_are_masked_in_the_logged_input() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let sent = w.completed(w.get_me).await;
    let line = &sent.plugin_logs("auth-const")[0];
    assert!(
        line.contains(r#""fields":{"key":"***","user":"ada"}"#),
        "{line}"
    );
}

#[tokio::test]
async fn ac20_d_masking_happens_before_cutting() {
    let w = vars_w(&[], ALL).await;
    let value = format!("{}s3cret", "x".repeat(4090));
    w.set_api_secret(&value).await;
    let sent = w.completed(w.get_me).await;
    let line = sent.plugin_logs("auth-vars")[1].replace("***", "");
    assert!(
        !line.contains("xxxx"),
        "a prefix of the secret survived: {line}"
    );
    assert!(!line.contains("s3cret"), "{line}");
}
