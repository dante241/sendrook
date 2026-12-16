//! Host requests of plugins: variables, secrets and network (M11B).
//! A send of `Get me` on workspace W runs plugin auth `auth-http` (requests through
//! the engine) or `auth-vars` (variables and secrets): grants and host globs are
//! checked before anything leaves, plugin requests carry no auth, cookies or history,
//! and every value a plugin reads or writes is masked in every record.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-13.b | `ac13_b_host_wait_does_not_count_against_the_limit` |
//! | AC-17.a | `ac17_a_plugin_request_has_no_auth_cookie_or_history` |
//! | AC-17.b | `ac17_b_network_grant_off_denies_and_warns` |
//! | AC-17.c | `ac17_c_host_outside_the_globs_is_denied` |
//! | AC-17.d | `ac17_d_redirect_is_not_followed` |
//! | AC-17.e | `ac17_e_twenty_first_request_hits_the_limit` |
//! | AC-17.f | `ac17_f_big_body_is_truncated` |
//! | AC-17.g | `ac17_g_plugin_url_is_never_interpolated` |
//! | AC-18.a | `ac18_a_variable_set_by_plugin_reaches_the_next_send` |
//! | AC-18.b | `ac18_b_no_file_or_keychain_write_and_value_masked` |
//! | AC-18.c | `ac18_c_key_outside_the_prefix_is_denied` |
//! | AC-18.d | `ac18_d_variables_grant_off_denies_set` |
//! | AC-18.e | `ac18_e_unprefixed_key_needs_secrets_and_own_value_is_masked` |
//! | AC-19.a | `ac19_a_secret_read_is_masked_in_console_and_history` |
//! | AC-19.b | `ac19_b_missing_key_reads_null` |
//! | AC-19.c | `ac19_c_tracing_holds_no_secret` |
//! | AC-20.b | `ac20_b_logs_keep_500_lines_of_at_most_4096_bytes` |
//! | AC-20.d | `ac20_d_masking_happens_before_cutting` |
//! | AC-20.d | `ac20_d_send_secret_is_masked_before_cutting` |
//! | AC-37.b | `ac37_b_token_hides_in_the_plugin_request_entry` |

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};

use sendrook_engine::{CancellationToken, ExecutionResult, SecretError, SecretStore};
use sendrook_model::{
    Auth, ConsoleEntry, ConsoleFilter, ConsoleScriptLog, Diagnostic, HistoryEntry, HistoryQuery,
    Id, KeyValue, PluginAuth, PluginGrants, RequestEdit, SecretScope,
};

use crate::plugins_support::{Got, W, workspace_w};

/// The console entry name of a plugin request to S.
const PLUGIN_GET: &str = "auth-http: GET 127.0.0.1";

/// `warnings` and `script_logs` of a completed send.
fn completed(r: ExecutionResult) -> (Vec<Diagnostic>, Vec<ConsoleScriptLog>) {
    match r {
        ExecutionResult::Completed {
            warnings,
            script_logs,
            ..
        } => (warnings, script_logs),
        ExecutionResult::Cancelled => panic!("send was cancelled"),
    }
}

/// Lines plugin `id` logged (text after `"<id>: "`).
fn plugin_logs(logs: &[ConsoleScriptLog], id: &str) -> Vec<String> {
    let prefix = format!("{id}: ");
    logs.iter()
        .filter_map(|l| l.text.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Asserts `warnings` hold `plugin.permission_denied {plugin, permission, target}`.
fn assert_denied(warnings: &[Diagnostic], plugin: &str, permission: &str, target: &str) {
    let want = args(&[
        ("plugin", plugin),
        ("permission", permission),
        ("target", target),
    ]);
    assert!(
        warnings
            .iter()
            .any(|d| d.code == "plugin.permission_denied" && d.args == want),
        "{warnings:?}"
    );
}

/// Edits request `id` and saves it.
async fn edit(w: &W, id: Id, edits: Vec<RequestEdit>) {
    for e in edits {
        w.engine().edit_request(id, e).await.unwrap();
    }
    w.engine().save_request(id).await.unwrap();
}

/// Sets the auth of `Get me` to plugin `plugin`, auth type `auth_type`, no fields.
async fn get_me_uses(w: &W, plugin: &str, auth_type: &str) {
    let auth = Auth::Plugin(PluginAuth {
        plugin: plugin.into(),
        auth_type: auth_type.into(),
        fields: BTreeMap::new(),
        extra: Default::default(),
    });
    edit(w, w.get_me, vec![RequestEdit::Auth(auth)]).await;
}

/// W restarted with history under `<tmp>/data/` (and `store` as secret store when
/// given), W opened again with its session cookies (`sid=c1`) set again.
async fn reopened(mut w: W, store: Option<Arc<dyn SecretStore>>) -> W {
    let cookies = w.engine().cookies_list().await.unwrap().cookies;
    let data = w.m.base.join("data");
    fs::create_dir_all(&data).unwrap();
    w.m.options.data_dir = Some(data);
    if store.is_some() {
        w.m.options.secret_store = store;
    }
    w.m.engine = w.m.restart();
    w.m.engine.open_workspace(&w.root).await.unwrap();
    for cookie in cookies {
        let revision = w.engine().cookies_list().await.unwrap().revision;
        w.engine().cookie_set(cookie, revision).await.unwrap();
    }
    w
}

/// Installs and approves fixture `auth_http` with `vars` and sets it as the auth of
/// `Get me`.
async fn use_http(w: &W, vars: &[(&str, &str)]) {
    w.m.install("auth_http", "auth_http", vars).await;
    get_me_uses(w, "auth-http", "http").await;
}

/// Installs and approves fixture `auth_vars` with `vars` and sets it as the auth of
/// `Get me`.
async fn use_vars(w: &W, vars: &[(&str, &str)]) {
    w.m.install("auth_vars", "auth_vars", vars).await;
    get_me_uses(w, "auth-vars", "vars").await;
}

async fn grant(w: &W, id: &str, network: bool, variables: bool, secrets: bool) {
    let grants = PluginGrants {
        network,
        variables,
        secrets,
    };
    w.engine().plugin_set_grants(id, grants).await.unwrap();
}

/// The newest console entry of request `id` named `name`.
fn entry(w: &W, id: Id, name: &str) -> ConsoleEntry {
    let engine = w.engine();
    let list = engine.console_list(ConsoleFilter::default());
    let all: Vec<ConsoleEntry> = (list.entries.iter())
        .map(|s| engine.console_get(s.id).unwrap())
        .collect();
    (all.into_iter().rev())
        .find(|e| e.request_id == id && e.request_name == name)
        .unwrap_or_else(|| panic!("no console entry {name}"))
}

/// Every history entry of the open workspace, newest first.
async fn history(w: &W) -> Vec<HistoryEntry> {
    let engine = w.engine();
    engine.history_idle().await;
    let page = engine
        .history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let mut all = Vec::new();
    for s in page.entries {
        all.push(engine.history_get(s.id).await.unwrap());
    }
    all
}

/// "Send R" from a tab, so it goes to history.
async fn send_for_tab(w: &W, id: Id) {
    (w.engine())
        .send_for_tab("t1", id, w.ctx(), CancellationToken::new())
        .await
        .unwrap();
}

/// Requests S received from the plugin (the main request carries `X-Http: done`).
fn plugin_got(w: &W) -> Vec<Got> {
    (w.s.got().into_iter())
        .filter(|g| g.header("x-http") != Some("done"))
        .collect()
}

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.insert(path, bytes);
            }
        }
    }
    out
}

/// Percent-decodes `%7B`/`%7D` (either case) of a query value.
fn braces(value: &str) -> String {
    value
        .replace("%7B", "{")
        .replace("%7b", "{")
        .replace("%7D", "}")
        .replace("%7d", "}")
}

/// A secret store counting writes, over another store.
struct Counting {
    inner: Arc<dyn SecretStore>,
    writes: AtomicUsize,
}

impl SecretStore for Counting {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.inner.get(key)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.set(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.delete(key)
    }

    fn in_workspace_only(&self) -> bool {
        self.inner.in_workspace_only()
    }
}

// ---------------------------------------------------------------- tracing capture

/// Everything every `tracing` span and event of this test binary recorded.
static TRACED: Mutex<String> = Mutex::new(String::new());

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

/// A global subscriber writing every field into `TRACED`.
struct Capture;

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        span.record(&mut Fields(&mut TRACED.lock().unwrap()));
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut Fields(&mut TRACED.lock().unwrap()));
    }

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Fields(&mut TRACED.lock().unwrap()));
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Installs `Capture` once; returns the length of `TRACED` now.
fn trace_mark() -> usize {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| tracing::subscriber::set_global_default(Capture).unwrap());
    TRACED.lock().unwrap().len()
}

// ---------------------------------------------------------------- tests

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_host_wait_does_not_count_against_the_limit() {
    // Machine M limits plugin calls to 200 ms; `/slow` answers after 400 ms.
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/slow"))]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-http");
    // AC-13.b: the send succeeds, the log has `"status":200`.
    assert!(
        lines.iter().any(|l| l.contains("\"status\":200")),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_plugin_request_has_no_auth_cookie_or_history() {
    let w = reopened(workspace_w().await, None).await;
    use_http(&w, &[("__URL__", &w.s.url("/echo?set=1"))]).await;
    let before = history(&w).await.len();
    send_for_tab(&w, w.get_me).await;
    let logs = entry(&w, w.get_me, "Get me").script_logs;

    let mine = plugin_got(&w);
    // AC-17.a: S receives one `GET /echo?set=1` from the plugin.
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_eq!(mine[0].method, "GET");
    assert_eq!(mine[0].path, "/echo");
    assert_eq!(mine[0].query, "set=1");
    // AC-17.a: no `Authorization` (collection Bearer) and no `Cookie` (jar `sid=c1`).
    assert_eq!(mine[0].header("authorization"), None);
    assert_eq!(mine[0].header("cookie"), None);
    let main: Vec<Got> = (w.s.got().into_iter())
        .filter(|g| g.header("x-http") == Some("done"))
        .collect();
    // AC-17.a: the main request carries `X-Http: done` and `Cookie: sid=c1`.
    assert_eq!(main.len(), 1, "{:?}", w.s.got());
    assert!(
        main[0]
            .header("cookie")
            .is_some_and(|c| c.contains("sid=c1")),
        "{:?}",
        main[0]
    );
    // AC-17.a: log line `auth-http: {"ok":{"status":200,"truncated":false,…`.
    let lines = plugin_logs(&logs, "auth-http");
    assert!(
        lines[0].starts_with(r#"{"ok":{"status":200,"truncated":false,"#),
        "{lines:?}"
    );
    // AC-17.a: history gains exactly one entry (the main request).
    let after = history(&w).await;
    assert_eq!(after.len(), before + 1, "{after:?}");
    assert_eq!(after[0].summary.request_id, w.get_me);
    // AC-17.a: `Set-Cookie: p=1` of the plugin request is not in the jar.
    let jar = w.engine().cookies_list().await.unwrap();
    assert!(!jar.cookies.iter().any(|c| c.name == "p"), "{jar:?}");
    // AC-17.a: a console entry `auth-http: GET 127.0.0.1` of `Get me`.
    entry(&w, w.get_me, PLUGIN_GET);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_network_grant_off_denies_and_warns() {
    let w = workspace_w().await;
    let url = w.s.url("/echo");
    use_http(&w, &[("__URL__", &url)]).await;
    grant(&w, "auth-http", false, true, true).await;
    let (warnings, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-http");
    // AC-17.b: log `auth-http: {"error":{"code":"plugin.permission_denied",…`.
    assert!(
        lines[0].starts_with(r#"{"error":{"code":"plugin.permission_denied","#),
        "{lines:?}"
    );
    // AC-17.b: warning `plugin.permission_denied {plugin, permission:"network", target}`.
    assert_denied(&warnings, "auth-http", "network", &url);
    // AC-17.b: S receives only the main request.
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].header("x-http"), Some("done"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_host_outside_the_globs_is_denied() {
    let w = workspace_w().await;
    let url = w.s.url("/echo").replace("127.0.0.1", "127.0.0.2");
    use_http(&w, &[("__URL__", &url)]).await;
    let (warnings, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-http");
    // AC-17.c: denied like a missing grant, `target` = that URL.
    assert!(
        lines[0].starts_with(r#"{"error":{"code":"plugin.permission_denied","#),
        "{lines:?}"
    );
    assert_denied(&warnings, "auth-http", "network", &url);
    // AC-17.c: no connection: S receives only the main request.
    assert_eq!(w.s.got().len(), 1, "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_redirect_is_not_followed() {
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/redirect"))]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-http");
    // AC-17.d: log `"status":302`.
    assert!(lines[0].contains("\"status\":302"), "{lines:?}");
    // AC-17.d: S2 receives 0 requests.
    assert!(w.s2.got().is_empty(), "{:?}", w.s2.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_twenty_first_request_hits_the_limit() {
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/echo")), ("__COUNT__", "21")]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-17.e: S receives exactly 20 `/echo` requests of the plugin.
    let mine = plugin_got(&w);
    assert_eq!(mine.len(), 20, "{mine:?}");
    assert!(mine.iter().all(|g| g.path == "/echo"), "{mine:?}");
    // AC-17.e: log line 21 has `"code":"plugin.network_limit"`.
    let lines = plugin_logs(&logs, "auth-http");
    assert_eq!(lines.len(), 21, "{lines:?}");
    assert!(
        lines[20].contains("\"code\":\"plugin.network_limit\""),
        "{}",
        lines[20]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_big_body_is_truncated() {
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/big"))]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-http");
    // AC-17.f: log line starts `auth-http: {"ok":{"status":200,"truncated":true,`.
    assert!(
        lines[0].starts_with(r#"{"ok":{"status":200,"truncated":true,"#),
        "{}",
        &lines[0][..lines[0].len().min(200)]
    );
    // AC-17.f: the plugin entry has `response.body.original_bytes == 8388608` (the
    // contract's count of bytes received = the body handed to the guest; the log line
    // is cut at 4 096 bytes, so the body length is not measurable there).
    let e = entry(&w, w.get_me, PLUGIN_GET);
    let response = e.response.expect("a response");
    assert_eq!(response.body.original_bytes, 8_388_608);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_big_body_entry_keeps_its_preview() {
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/big"))]).await;
    completed(w.send(w.get_me).await);
    // The entry ends after the call, from a kept prefix only: the preview is still
    // the first 16 KiB of what the plugin received.
    let e = entry(&w, w.get_me, PLUGIN_GET);
    let body = e.response.expect("a response").body;
    assert_eq!(body.text.as_deref(), Some("a".repeat(16 * 1024).as_str()));
    assert!(body.truncated && !body.omitted, "{body:?}");
    assert_eq!(body.original_bytes, 8_388_608);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_g_plugin_url_is_never_interpolated() {
    let w = workspace_w().await;
    let url = w.s.url("/echo?k={{api_secret}}");
    use_http(&w, &[("__URL__", &url)]).await;
    grant(&w, "auth-http", true, true, false).await;
    w.send(w.get_me).await;
    let mine = plugin_got(&w);
    assert_eq!(mine.len(), 1, "{mine:?}");
    let k = (mine[0].query.split('&'))
        .find_map(|p| p.strip_prefix("k="))
        .expect("query k");
    // AC-17.g: S receives query `k` as the literal `{{api_secret}}`.
    assert_eq!(braces(k), "{{api_secret}}");
    // AC-17.g: never `s3cret`.
    for g in w.s.got() {
        assert!(!format!("{g:?}").contains("s3cret"), "{g:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_variable_set_by_plugin_reaches_the_next_send() {
    let w = workspace_w().await;
    use_vars(&w, &[]).await;
    let b = vec![
        RequestEdit::Headers(vec![KeyValue::new("X-T", "{{demo.token}}")]),
        RequestEdit::Auth(Auth::None),
    ];
    edit(&w, w.plain, b).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-18.a: log of A has `{"ok":null}` for `var_set`.
    assert_eq!(plugin_logs(&logs, "auth-vars")[0], r#"{"ok":null}"#);
    w.send(w.plain).await;
    // AC-18.a: S receives B with `X-T: t-1`.
    let last = w.s.got().pop().unwrap();
    assert_eq!(last.header("x-t"), Some("t-1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_no_file_or_keychain_write_and_value_masked() {
    let w = workspace_w().await;
    let store = Arc::new(Counting {
        inner: w.m.options.secret_store.clone().unwrap(),
        writes: AtomicUsize::new(0),
    });
    let w = reopened(w, Some(Arc::clone(&store) as Arc<dyn SecretStore>)).await;
    use_vars(&w, &[]).await;
    let b = vec![
        RequestEdit::Headers(vec![KeyValue::new("X-T", "{{demo.token}}")]),
        RequestEdit::Auth(Auth::None),
    ];
    edit(&w, w.plain, b).await;
    let before = files(&w.root);
    let writes = store.writes.load(Ordering::SeqCst);
    send_for_tab(&w, w.get_me).await;
    send_for_tab(&w, w.plain).await;
    // AC-18.b: no file under W changed a byte.
    assert_eq!(files(&w.root), before);
    // AC-18.b: the secret store received no write.
    assert_eq!(store.writes.load(Ordering::SeqCst), writes);
    // AC-18.b: the console entry of B has `X-T: ***`.
    let e = entry(&w, w.plain, "Plain");
    let sent = e.sent.expect("sent");
    let x_t = (sent.headers.iter())
        .find(|h| h.name.eq_ignore_ascii_case("x-t"))
        .expect("X-T sent");
    assert_eq!(x_t.value, "***");
    // AC-18.b: the history entry of B has `X-T: ***`, no `t-1`.
    let all = history(&w).await;
    let hb = (all.iter())
        .find(|h| h.summary.request_id == w.plain)
        .expect("history of B");
    let json = serde_json::to_string(hb).unwrap();
    assert!(!json.contains("t-1"), "{json}");
    assert!(json.contains("***"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_key_outside_the_prefix_is_denied() {
    let w = workspace_w().await;
    use_vars(&w, &[("__SET_KEY__", "other.x")]).await;
    let (warnings, logs) = completed(w.send(w.get_me).await);
    // AC-18.c: log `{"error":{"code":"plugin.permission_denied",…`.
    let lines = plugin_logs(&logs, "auth-vars");
    assert!(
        lines[0].starts_with(r#"{"error":{"code":"plugin.permission_denied","#),
        "{lines:?}"
    );
    // AC-18.c: warning `{permission:"variables", target:"other.x"}`.
    assert_denied(&warnings, "auth-vars", "variables", "other.x");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_d_variables_grant_off_denies_set() {
    let w = workspace_w().await;
    use_vars(&w, &[]).await;
    grant(&w, "auth-vars", false, false, true).await;
    let (warnings, logs) = completed(w.send(w.get_me).await);
    // AC-18.d: `var_set("demo.token")` is denied (`permission:"variables"`).
    let lines = plugin_logs(&logs, "auth-vars");
    assert!(
        lines[0].starts_with(r#"{"error":{"code":"plugin.permission_denied","#),
        "{lines:?}"
    );
    assert_denied(&warnings, "auth-vars", "variables", "demo.token");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_unprefixed_key_needs_secrets_and_own_value_is_masked() {
    let w = workspace_w().await;
    use_vars(&w, &[("__GET_KEY__", "user")]).await;
    grant(&w, "auth-vars", false, true, false).await;
    let (warnings, logs) = completed(w.send(w.get_me).await);
    // AC-18.e: grant secrets false, `var_get("user")` is denied (`var_set` of
    // `demo.token` is allowed, so the only refusal is the read).
    let lines = plugin_logs(&logs, "auth-vars");
    assert!(
        (lines.iter()).any(|l| l.starts_with(r#"{"error":{"code":"plugin.permission_denied","#)),
        "{lines:?}"
    );
    assert_denied(&warnings, "auth-vars", "secrets", "user");

    let w = workspace_w().await;
    use_vars(&w, &[("__GET_KEY__", "demo.token")]).await;
    grant(&w, "auth-vars", false, true, false).await;
    w.send(w.get_me).await;
    // AC-18.e: `var_get("demo.token")` after the set → `{"ok":"***"}` in the console.
    let e = entry(&w, w.get_me, "Get me");
    let lines = plugin_logs(&e.script_logs, "auth-vars");
    assert!(lines.iter().any(|l| l == r#"{"ok":"***"}"#), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_secret_read_is_masked_in_console_and_history() {
    let w = reopened(workspace_w().await, None).await;
    use_vars(&w, &[("__GET_KEY__", "api_secret")]).await;
    grant(&w, "auth-vars", false, true, true).await;
    send_for_tab(&w, w.get_me).await;
    let e = entry(&w, w.get_me, "Get me");
    // AC-19.a: the console log of `var_get(api_secret)` is `{"ok":"***"}`.
    let lines = plugin_logs(&e.script_logs, "auth-vars");
    assert!(lines.iter().any(|l| l == r#"{"ok":"***"}"#), "{lines:?}");
    let all = history(&w).await;
    let h = (all.iter())
        .find(|h| h.summary.request_id == w.get_me)
        .expect("history of Get me");
    // AC-19.a: no `s3cret` in the JSON of the console entry and the history entry.
    for (what, json) in [
        ("console", serde_json::to_string(&e).unwrap()),
        ("history", serde_json::to_string(h).unwrap()),
    ] {
        assert!(!json.contains("s3cret"), "{what}: {json}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_missing_key_reads_null() {
    let w = workspace_w().await;
    // `var_set` of `other.x` is refused, so the only `{"ok":null}` answer is the read.
    let vars = [("__GET_KEY__", "missing"), ("__SET_KEY__", "other.x")];
    use_vars(&w, &vars).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-19.b: `var_get("missing")` → `{"ok":null}`.
    let lines = plugin_logs(&logs, "auth-vars");
    assert!(lines.iter().any(|l| l == r#"{"ok":null}"#), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_tracing_holds_no_secret() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    w.m.install("auth_vars", "auth_vars", &[]).await;
    let mark = trace_mark();
    w.send(w.get_me).await;
    get_me_uses(&w, "auth-vars", "vars").await;
    w.send(w.get_me).await;
    let traced = TRACED.lock().unwrap()[mark..].to_owned();
    // AC-19.c: the `tracing` log of the sends holds no `s3cret`, `c-1`, `k-secret-1`.
    for secret in ["s3cret", "c-1", "k-secret-1"] {
        assert!(!traced.contains(secret), "tracing holds {secret}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_logs_keep_500_lines_of_at_most_4096_bytes() {
    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/echo")), ("__COUNT__", "501")]).await;
    grant(&w, "auth-http", false, true, true).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-20.b: no plugin request leaves; the plugin keeps the first 500 lines.
    assert!(plugin_got(&w).is_empty(), "{:?}", plugin_got(&w));
    assert_eq!(plugin_logs(&logs, "auth-http").len(), 500);

    let w = workspace_w().await;
    use_http(&w, &[("__URL__", &w.s.url("/big"))]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-20.b: `/big` with the grant → the line after `auth-http: ` is ≤ 4 096 bytes.
    let lines = plugin_logs(&logs, "auth-http");
    assert!(lines[0].len() <= 4096, "{}", lines[0].len());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_send_secret_is_masked_before_cutting() {
    let w = workspace_w().await;
    let secret = "q".repeat(5000);
    (w.engine())
        .secret_set(
            SecretScope::Environment { id: w.dev },
            "api_secret".into(),
            secret,
        )
        .await
        .unwrap();
    let headers = vec![
        KeyValue::new("Accept", "application/json"),
        KeyValue::new("X-K", "{{api_secret}}"),
    ];
    edit(&w, w.get_me, vec![RequestEdit::Headers(headers)]).await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // The logged input carries the send's secret header: masked before the 4 096 cut.
    let lines = plugin_logs(&logs, "auth-const");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#"["X-K","***"]"#), "{}", lines[0]);
    assert!(!lines[0].contains("qqqq"), "{}", lines[0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac37_b_token_hides_in_the_plugin_request_entry() {
    let w = workspace_w().await;
    let sample =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/token-auth.wasm");
    let path = w.m.base.join("in/token-auth.wasm");
    fs::copy(sample, &path).unwrap();
    let info = w.engine().plugin_install(path, false).await.unwrap();
    let grants = PluginGrants {
        network: true,
        variables: false,
        secrets: false,
    };
    (w.engine())
        .plugin_approve(&info.manifest.id, grants)
        .await
        .unwrap();
    let auth = Auth::Plugin(PluginAuth {
        plugin: "token-auth".into(),
        auth_type: "token".into(),
        fields: [("token_url".to_owned(), w.s.url("/token"))].into(),
        extra: Default::default(),
    });
    edit(&w, w.get_me, vec![RequestEdit::Auth(auth)]).await;
    w.send(w.get_me).await;
    // The plugin fetched `tok-1` and made it the credential: its own request entry
    // (response body included) hides it like the send's entry does.
    let fetch = entry(&w, w.get_me, "token-auth: GET 127.0.0.1");
    assert!(fetch.response.is_some(), "{fetch:?}");
    entry(&w, w.get_me, "Get me");
    let engine = w.engine();
    for s in engine.console_list(ConsoleFilter::default()).entries {
        let e = engine.console_get(s.id).unwrap();
        let json = serde_json::to_string(&e).unwrap();
        assert!(!json.contains("tok-1"), "{json}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_masking_happens_before_cutting() {
    let w = workspace_w().await;
    let secret = format!("{}s3cret", "x".repeat(4090));
    (w.engine())
        .secret_set(
            SecretScope::Environment { id: w.dev },
            "api_secret".into(),
            secret.clone(),
        )
        .await
        .unwrap();
    use_vars(&w, &[("__GET_KEY__", "api_secret")]).await;
    let (_, logs) = completed(w.send(w.get_me).await);
    // AC-20.d: no kept line holds a prefix of ≥ 4 characters of the secret.
    for line in plugin_logs(&logs, "auth-vars") {
        for n in 4..=secret.len() {
            assert!(!line.contains(&secret[..n]), "{line}");
        }
    }
}
