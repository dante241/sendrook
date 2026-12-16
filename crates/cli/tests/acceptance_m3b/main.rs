#![cfg(feature = "acceptance")]
//! Phase M3B (auth-net) acceptance suite for the CLI, black-box through the
//! `sendrook` binary: auth inherited from the collection, OAuth2 without a
//! browser, the per-run cookie jar and `--cookie-jar FILE`, env-var proxies
//! (`HTTP_PROXY`/`NO_PROXY`), `--cacert` and the secret store chosen by
//! `SENDROOK_SECRET_STORE`. Workspaces are built with the engine's public API
//! over an in-memory `MemoryStore` (never the OS keychain); every child process
//! runs with `SENDROOK_SECRET_STORE=file` unless a test picks another store, and
//! with the proxy env vars cleared. Servers, OAuth2 providers and proxies are
//! localhost threads recording every raw request (AR-101).
//!
//! Clause → tests:
//! - AC-03.e → `ac03_e_store_none_warns_secret_unavailable_and_keeps_placeholder`,
//!   `ac03_e_store_none_with_strict_fails_before_network`,
//!   `ac03_e_file_store_with_passphrase_sends_the_real_value`,
//!   `ac03_e_file_store_without_passphrase_behaves_like_none`
//! - AC-03.f → `ac03_f_var_override_beats_secret_row_without_warning`,
//!   `ac03_f_env_file_override_beats_secret_row_without_warning`
//! - AC-11.a → `ac11_a_basic_inherited_from_collection_matches_engine_execute`
//! - AC-11.b → `ac11_b_authorization_code_without_cached_token_is_login_required`,
//!   `ac11_b_device_code_without_cached_token_is_login_required`,
//!   `ac11_b_client_credentials_fetches_token_from_local_provider`
//! - AC-11.c → `ac11_c_cookie_jar_file_carries_cookie_to_next_run`,
//!   `ac11_c_without_flag_jar_lives_for_one_run_only`,
//!   `ac11_c_broken_cookie_jar_file_is_invalid_file`
//! - AC-11.d → `ac11_d_http_proxy_env_routes_request_through_proxy`,
//!   `ac11_d_no_proxy_env_bypasses_proxy` (also AC-17 env mode, D16)
//! - AC-11.e → `ac11_e_repeated_cacert_trusts_local_tls_server`,
//!   `ac11_e_without_cacert_tls_server_is_http_tls_exit_1`
//! - AC-11.f → `ac11_f_send_help_lists_new_flags_in_english`,
//!   `ac11_f_send_help_lists_new_flags_in_vietnamese`
//!
//! Engine-level clauses (AC-03.a–d, AC-09, AC-14, AC-15, AC-17 resolver/PAC)
//! live in `crates/engine/tests/acceptance_m3b/`.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, AuthPlacement, BasicAuth, Environment, Extra, Id, KeyValue, NewItem, OAuth2Auth,
    OAuth2ClientAuth, OAuth2Grant, ParentRef, RequestEdit, SendContext, Variable,
    WorkspaceTemplate,
};
use sendrook_platform::secrets::AgeFileStore;
use sendrook_storage::{MemoryStore, SecretStore};

// ---------------------------------------------------------------- helpers

const PASSPHRASE: &str = "pw";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `id = value` messages of one `.ftl` file (continuation lines joined).
fn ftl(lang: &str, file: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(repo().join("locales").join(lang).join(file)).unwrap();
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut current = None;
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(id) = &current
                && let Some(v) = out.get_mut(id)
            {
                v.push(' ');
                v.push_str(line.trim());
            }
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            out.insert(id.trim().to_string(), value.trim().to_string());
            current = Some(id.trim().to_string());
        }
    }
    out
}

/// Longest literal run of a Fluent value (text between placeables).
fn literal(value: &str) -> String {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for c in value.chars() {
        match c {
            '{' => {
                depth += 1;
                parts.push(std::mem::take(&mut cur));
            }
            '}' => depth -= 1,
            _ if depth == 0 => cur.push(c),
            _ => {}
        }
    }
    parts.push(cur);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .max_by_key(|p| p.chars().count())
        .unwrap_or_default()
}

/// Literal text of the translation of error/warning `code` in `lang`.
fn translated(lang: &str, code: &str) -> String {
    let key = code.replace('.', "-");
    let msgs = ftl(lang, "errors.ftl");
    let value = msgs
        .get(&key)
        .unwrap_or_else(|| panic!("{lang}/errors.ftl lacks {key}"));
    let lit = literal(value);
    assert!(!lit.is_empty(), "{lang}: {key} has literal text");
    lit
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

const PROXY_VARS: [&str; 8] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
];

/// The binary with no locale, no proxy env and the age-file secret store
/// (`pw`), so no test ever reaches the OS keychain.
fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_m3b"),
    );
    cmd.env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE")
        .env("SENDROOK_SECRET_STORE", "file")
        .env("SENDROOK_SECRETS_PASSPHRASE", PASSPHRASE)
        .timeout(Duration::from_secs(60));
    for v in PROXY_VARS {
        cmd.env_remove(v);
    }
    cmd
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> Option<i32> {
    out.status.code()
}

fn assert_ok(out: &Output) {
    assert_eq!(code(out), Some(0), "stderr: {}", stderr(out));
}

fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

// ---------------------------------------------------------------- recording servers

/// One received request: raw head and body.
#[derive(Clone, Debug)]
struct Hit {
    head: String,
    body: String,
}

impl Hit {
    fn path(&self) -> String {
        self.head
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_string()
    }

    fn header(&self, name: &str) -> Option<String> {
        header_of(&self.head, name)
    }
}

/// Value of header `name` in raw request head `head`.
fn header_of(head: &str, name: &str) -> Option<String> {
    head.lines().skip(1).find_map(|line| {
        let (k, v) = line.trim_end_matches('\r').split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

/// Reads one HTTP/1.1 request (head + `Content-Length` body) from `s`.
fn read_request(s: &mut impl Read) -> Option<Hit> {
    let mut buf = [0u8; 8192];
    let mut got = Vec::new();
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    };
    let head = String::from_utf8_lossy(&got[..end]).to_string();
    let len: usize = header_of(&head, "content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = got[end..].to_vec();
    while body.len() < len {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&buf[..n]),
        }
    }
    Some(Hit {
        head,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// `(status line, extra header lines, content type, body)` of a reply.
type Reply = (&'static str, Vec<String>, &'static str, String);

fn text_reply(body: String) -> Reply {
    ("200 OK", vec![], "text/plain", body)
}

fn write_reply(s: &mut impl Write, (status, headers, ctype, body): Reply) {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for h in headers {
        out.push_str(&h);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    out.push_str(&body);
    let _ = s.write_all(out.as_bytes());
    let _ = s.flush();
}

/// Localhost HTTP server answering every request with `reply(&hit)` and
/// recording it.
struct Server {
    base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    /// Default reply: `200 text/plain` with the request path as body.
    fn start() -> Server {
        Server::with(|hit| text_reply(hit.path()))
    }

    fn with(reply: impl Fn(&Hit) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&hits);
        let reply = Arc::new(reply);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { return };
                let store = Arc::clone(&store);
                let reply = Arc::clone(&reply);
                std::thread::spawn(move || {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                    let Some(hit) = read_request(&mut s) else {
                        return;
                    };
                    store.lock().unwrap().push(hit.clone());
                    write_reply(&mut s, reply(&hit));
                });
            }
        });
        Server { base, hits }
    }

    fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    fn port(&self) -> u16 {
        self.base.rsplit(':').next().unwrap().parse().unwrap()
    }
}

/// Local OAuth2 token endpoint answering `access_token` = `at1`.
fn provider() -> Server {
    Server::with(|_| {
        (
            "200 OK",
            vec![],
            "application/json",
            r#"{"access_token":"at1","token_type":"Bearer","expires_in":3600}"#.to_string(),
        )
    })
}

// ---------------------------------------------------------------- TLS server

/// Local HTTPS/1.1 server with a certificate for `127.0.0.1`/`localhost`
/// signed by a fresh CA; `ca_pem` is that CA.
struct TlsServer {
    base: String,
    ca_pem: String,
    count: Arc<Mutex<usize>>,
}

fn fresh_ca() -> rcgen::CertifiedIssuer<'static, rcgen::KeyPair> {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Sendrook M3B CLI CA");
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap()).unwrap()
}

impl TlsServer {
    fn start() -> TlsServer {
        let ca = fresh_ca();
        let mut params =
            rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
                .unwrap();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "localhost");
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.signed_by(&key, &ca).unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone(), ca.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .unwrap();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("https://{}", listener.local_addr().unwrap());
        let count = Arc::new(Mutex::new(0));
        let counter = Arc::clone(&count);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(tcp) = stream else { return };
                let config = Arc::clone(&config);
                let counter = Arc::clone(&counter);
                std::thread::spawn(move || {
                    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
                    let conn = rustls::ServerConnection::new(config).unwrap();
                    let mut tls = rustls::StreamOwned::new(conn, tcp);
                    let Some(hit) = read_request(&mut tls) else {
                        return;
                    };
                    *counter.lock().unwrap() += 1;
                    write_reply(&mut tls, text_reply(hit.path()));
                    tls.conn.send_close_notify();
                    let _ = tls.flush();
                });
            }
        });
        TlsServer {
            base,
            ca_pem: ca.pem(),
            count,
        }
    }

    fn count(&self) -> usize {
        *self.count.lock().unwrap()
    }
}

// ---------------------------------------------------------------- workspace fixture

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// A secret row: the file holds `value: ""`.
fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Extra::new(),
    }
}

fn oauth2(grant: OAuth2Grant, token_url: &str) -> OAuth2Auth {
    OAuth2Auth {
        grant,
        token_url: token_url.into(),
        auth_url: Some(format!("{token_url}/authorize")),
        device_url: Some(format!("{token_url}/device")),
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: Some("s".into()),
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: true,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    }
}

/// Workspace with collection `Api`; global `base` = the recording server.
struct Fx {
    dir: tempfile::TempDir,
    engine: Engine,
    collection: Id,
    srv: Server,
}

impl Fx {
    fn new() -> Fx {
        Fx::with_server(Server::start())
    }

    fn with_server(srv: Server) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let shared = EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            data_dir: None,
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let engine = Engine::with_shared(shared);
        block_on(engine.create_workspace(dir.path(), "M3B Cli", WorkspaceTemplate::Empty)).unwrap();
        let (collection, _) =
            block_on(engine.create_item(ParentRef::Workspace, NewItem::Collection, "Api", None))
                .unwrap();
        let fx = Fx {
            dir,
            engine,
            collection,
            srv,
        };
        fx.set_globals(vec![var("base", &fx.srv.base)]);
        fx
    }

    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    /// Workspace id from `sendrook.yaml`.
    fn workspace_id(&self) -> Id {
        let text = fs::read_to_string(self.root().join("sendrook.yaml")).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix("id:"))
            .map(|v| v.trim().trim_matches('"').parse().unwrap())
            .expect("sendrook.yaml has an id")
    }

    fn revision(&self) -> u64 {
        block_on(self.engine.environments()).unwrap().revision
    }

    fn set_globals(&self, vars: Vec<Variable>) {
        block_on(self.engine.set_globals(vars, self.revision())).unwrap();
    }

    /// Adds environment `name` holding `vars`; returns its id.
    fn env(&self, name: &str, vars: Vec<Variable>) -> Id {
        let snap = block_on(
            self.engine
                .create_environment(name.to_string(), self.revision()),
        )
        .unwrap();
        let mut env: Environment = snap
            .environments
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .expect("created environment in snapshot");
        env.variables = vars;
        let id = env.id;
        block_on(self.engine.save_environment(env, snap.revision)).unwrap();
        id
    }

    /// Sets the collection's auth (no variables, no headers).
    fn collection_auth(&self, auth: Auth) {
        block_on(self.engine.set_item_config(
            self.collection,
            vec![],
            vec![],
            auth,
            self.revision(),
        ))
        .unwrap();
    }

    /// Saved request `name` in `Api` with `url`, `headers` and `auth`
    /// (`Auth::Inherit` = default); returns (id, file).
    fn request_with(
        &self,
        name: &str,
        url: &str,
        headers: &[(&str, &str)],
        auth: Option<Auth>,
    ) -> (Id, PathBuf) {
        let (id, _) = block_on(self.engine.create_item(
            ParentRef::Collection(self.collection),
            NewItem::Request,
            name,
            None,
        ))
        .unwrap();
        block_on(self.engine.edit_request(id, RequestEdit::Url(url.into()))).unwrap();
        if !headers.is_empty() {
            let rows = headers.iter().map(|(k, v)| kv(k, v)).collect();
            block_on(self.engine.edit_request(id, RequestEdit::Headers(rows))).unwrap();
        }
        if let Some(auth) = auth {
            block_on(self.engine.edit_request(id, RequestEdit::Auth(auth))).unwrap();
        }
        block_on(self.engine.save_request(id)).unwrap();
        (id, self.engine.item_file(id).unwrap())
    }

    fn request(&self, name: &str, url: &str, headers: &[(&str, &str)]) -> (Id, PathBuf) {
        self.request_with(name, url, headers, None)
    }

    /// `send <file> <args…>` with the default (age file) store.
    fn send(&self, file: &Path, args: &[&str]) -> Output {
        self.send_env(file, args, &[])
    }

    /// `send <file> <args…>` with extra env vars (`(k, None)` removes `k`).
    fn send_env(&self, file: &Path, args: &[&str], env: &[(&str, Option<&str>)]) -> Output {
        let mut cmd = sendrook();
        cmd.current_dir(self.root())
            .arg("send")
            .arg(file)
            .args(args);
        for (k, v) in env {
            match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }
        cmd.output().unwrap()
    }

    /// Env `Dev` with secret row `token` and request `Bearer {{token}}`.
    fn secret_fixture(&self) -> (Id, PathBuf) {
        let dev = self.env("Dev", vec![secret_var("token")]);
        let (_, file) = self.request(
            "Secret",
            "{{base}}/secret",
            &[("Authorization", "Bearer {{token}}")],
        );
        (dev, file)
    }

    /// Writes `token` = `value` for env `dev` into `<root>/.sendrook/secrets.age`.
    fn age_secret(&self, dev: Id, value: &str) {
        let path = self.root().join(".sendrook").join("secrets.age");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let store = AgeFileStore::open(&path, PASSPHRASE).unwrap();
        let key = format!("sendrook/{}/{dev}/token", self.workspace_id());
        store.set(&key, value).unwrap();
    }
}

/// Non-empty stderr lines.
fn lines(err: &str) -> Vec<&str> {
    err.lines().filter(|l| !l.trim().is_empty()).collect()
}

// ---------------------------------------------------------------- AC-03

#[test]
fn ac03_e_store_none_warns_secret_unavailable_and_keeps_placeholder() {
    let fx = Fx::new();
    let (_, file) = fx.secret_fixture();
    let out = fx.send_env(
        &file,
        &["--env", "Dev"],
        &[("SENDROOK_SECRET_STORE", Some("none"))],
    );
    assert_ok(&out);
    let err = stderr(&out);
    let warn: Vec<&str> = lines(&err)
        .into_iter()
        .filter(|l| l.contains("vars.secret_unavailable"))
        .collect();
    assert_eq!(warn.len(), 1, "one secret_unavailable line: {err}");
    assert!(warn[0].contains("token"), "{err}");
    assert!(
        warn[0].contains(&translated("en", "vars.secret_unavailable")),
        "{err}"
    );
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some("Bearer {{token}}")
    );
}

#[test]
fn ac03_e_store_none_with_strict_fails_before_network() {
    let fx = Fx::new();
    let (_, file) = fx.secret_fixture();
    let out = fx.send_env(
        &file,
        &["--env", "Dev", "--strict"],
        &[("SENDROOK_SECRET_STORE", Some("none"))],
    );
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("vars.secret_unavailable"), "{err}");
    assert!(err.contains("token"), "{err}");
    assert_eq!(fx.srv.count(), 0, "no request before the strict error");
}

#[test]
fn ac03_e_file_store_with_passphrase_sends_the_real_value() {
    let fx = Fx::new();
    let (dev, file) = fx.secret_fixture();
    fx.age_secret(dev, "s3cr3t");
    let out = fx.send(&file, &["--env", "Dev"]);
    assert_ok(&out);
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
    assert!(!stderr(&out).contains("s3cr3t"), "{}", stderr(&out));
    assert!(!stderr(&out).contains("vars.secret_unavailable"));
    let age = fs::read(fx.root().join(".sendrook").join("secrets.age")).unwrap();
    assert!(
        !String::from_utf8_lossy(&age).contains("s3cr3t"),
        "age file is encrypted"
    );
    for (rel, bytes) in files(&fx.root()) {
        assert!(
            !String::from_utf8_lossy(&bytes).contains("s3cr3t"),
            "{rel} holds the secret value"
        );
    }
}

#[test]
fn ac03_e_file_store_without_passphrase_behaves_like_none() {
    let fx = Fx::new();
    let (dev, file) = fx.secret_fixture();
    fx.age_secret(dev, "s3cr3t");
    let out = fx.send_env(
        &file,
        &["--env", "Dev"],
        &[("SENDROOK_SECRETS_PASSPHRASE", None)],
    );
    assert_ok(&out);
    let err = stderr(&out);
    assert!(err.contains("vars.secret_unavailable"), "{err}");
    assert!(err.contains("token"), "{err}");
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some("Bearer {{token}}")
    );

    let strict = fx.send_env(
        &file,
        &["--env", "Dev", "--strict"],
        &[("SENDROOK_SECRETS_PASSPHRASE", None)],
    );
    assert_eq!(code(&strict), Some(1));
    assert_eq!(fx.srv.count(), 1, "strict run sent nothing");
}

#[test]
fn ac03_f_var_override_beats_secret_row_without_warning() {
    let fx = Fx::new();
    let (_, file) = fx.secret_fixture();
    let out = fx.send_env(
        &file,
        &["--env", "Dev", "--var", "token=x"],
        &[("SENDROOK_SECRET_STORE", Some("none"))],
    );
    assert_ok(&out);
    assert!(
        lines(&stderr(&out)).is_empty(),
        "no warning: {}",
        stderr(&out)
    );
    assert_eq!(
        fx.srv.hits()[0].header("authorization").as_deref(),
        Some("Bearer x")
    );
}

#[test]
fn ac03_f_env_file_override_beats_secret_row_without_warning() {
    let fx = Fx::new();
    let (_, file) = fx.secret_fixture();
    let env_file = fx.root().join("ci.env");
    fs::write(&env_file, "token=x\n").unwrap();
    let out = fx.send_env(
        &file,
        &["--env", "Dev", "--env-file", env_file.to_str().unwrap()],
        &[("SENDROOK_SECRET_STORE", Some("none"))],
    );
    assert_ok(&out);
    assert!(
        lines(&stderr(&out)).is_empty(),
        "no warning: {}",
        stderr(&out)
    );
    assert_eq!(
        fx.srv.hits()[0].header("authorization").as_deref(),
        Some("Bearer x")
    );
}

/// Every file under `dir` (relative path → bytes), skipping `.sendrook/`.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

// ---------------------------------------------------------------- AC-11.a

#[test]
fn ac11_a_basic_inherited_from_collection_matches_engine_execute() {
    let fx = Fx::new();
    fx.collection_auth(Auth::Basic(BasicAuth {
        username: "u".into(),
        password: "p".into(),
        extra: Extra::new(),
    }));
    let (id, file) = fx.request("Me", "{{base}}/me", &[]);
    let out = fx.send(&file, &[]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "/me");

    block_on(
        fx.engine
            .execute(id, SendContext::default(), CancellationToken::new()),
    )
    .unwrap();

    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 2, "one CLI send + one engine execute");
    let cli = hits[0].header("authorization");
    assert_eq!(cli.as_deref(), Some("Basic dTpw"));
    assert_eq!(cli, hits[1].header("authorization"), "same wire as engine");
}

// ---------------------------------------------------------------- AC-11.b

fn assert_login_required(grant: OAuth2Grant) {
    let idp = provider();
    let fx = Fx::new();
    fx.collection_auth(Auth::Oauth2(oauth2(grant, &idp.base)));
    let (_, file) = fx.request("Me", "{{base}}/me", &[]);
    let out = fx.send(&file, &[]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("auth.oauth2_login_required"), "{err}");
    assert!(
        err.contains(&translated("en", "auth.oauth2_login_required")),
        "{err}"
    );
    assert_eq!(fx.srv.count(), 0, "target got no request");
    assert_eq!(idp.count(), 0, "CLI never starts an interactive flow");
}

#[test]
fn ac11_b_authorization_code_without_cached_token_is_login_required() {
    assert_login_required(OAuth2Grant::AuthorizationCode);
}

#[test]
fn ac11_b_device_code_without_cached_token_is_login_required() {
    assert_login_required(OAuth2Grant::DeviceCode);
}

#[test]
fn ac11_b_client_credentials_fetches_token_from_local_provider() {
    let idp = provider();
    let fx = Fx::new();
    fx.collection_auth(Auth::Oauth2(oauth2(
        OAuth2Grant::ClientCredentials,
        &format!("{}/token", idp.base),
    )));
    let (_, file) = fx.request("Me", "{{base}}/me", &[]);
    let out = fx.send(&file, &[]);
    assert_ok(&out);
    let token_calls = idp.hits();
    assert_eq!(token_calls.len(), 1, "one token request");
    assert!(token_calls[0].head.starts_with("POST "));
    assert!(
        token_calls[0]
            .body
            .contains("grant_type=client_credentials"),
        "{}",
        token_calls[0].body
    );
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some("Bearer at1")
    );
}

// ---------------------------------------------------------------- AC-11.c

/// Server setting `sid=1; Max-Age=3600` on `/login`, answering every request
/// with its `Cookie` header (or `-`) as body.
fn cookie_server() -> Server {
    Server::with(|hit| {
        let headers = if hit.path().starts_with("/login") {
            vec!["Set-Cookie: sid=1; Path=/; Max-Age=3600".to_string()]
        } else {
            vec![]
        };
        let body = hit.header("cookie").unwrap_or_else(|| "-".into());
        ("200 OK", headers, "text/plain", body)
    })
}

#[test]
fn ac11_c_cookie_jar_file_carries_cookie_to_next_run() {
    let fx = Fx::with_server(cookie_server());
    let (_, login) = fx.request("Login", "{{base}}/login", &[]);
    let (_, me) = fx.request("Me", "{{base}}/me", &[]);
    let jar = fx.root().join("jar.json");
    let jar_arg = jar.to_str().unwrap();

    assert_ok(&fx.send(&login, &["--cookie-jar", jar_arg]));
    let saved = fs::read_to_string(&jar).expect("jar.json written after run 1");
    assert!(saved.contains("sid"), "{saved}");

    let out = fx.send(&me, &["--cookie-jar", jar_arg]);
    assert_ok(&out);
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[1].header("cookie").as_deref(), Some("sid=1"));
    assert_eq!(stdout(&out), "sid=1");
}

#[test]
fn ac11_c_without_flag_jar_lives_for_one_run_only() {
    let fx = Fx::with_server(cookie_server());
    fx.request("Login", "{{base}}/login", &[]);
    let (_, me) = fx.request(
        "Me",
        "{{base}}/me",
        // Default resend policy is never (M3 AC-12.f: no cached response + resend
        // absent/never → template.chain_no_response, dependency not sent). This scenario
        // needs Login to be sent, so it uses the 'missing' policy.
        &[("X-Dep", "{{response(\"Login\", \"missing\").body}}")],
    );
    let (_, plain) = fx.request("Plain", "{{base}}/plain", &[]);

    assert_ok(&fx.send(&me, &[]));
    let hits = fx.srv.hits();
    assert_eq!(
        hits.iter().map(Hit::path).collect::<Vec<_>>(),
        vec!["/login".to_string(), "/me".to_string()],
        "chain: Login then Me"
    );
    assert_eq!(
        hits[1].header("cookie").as_deref(),
        Some("sid=1"),
        "Me got Login's cookie in the same run"
    );

    let out = fx.send(&plain, &[]);
    assert_ok(&out);
    let hits = fx.srv.hits();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[2].header("cookie"), None, "next run starts empty");
    assert!(
        !fx.root().join("jar.json").exists(),
        "no jar file without the flag"
    );
}

#[test]
fn ac11_c_broken_cookie_jar_file_is_invalid_file() {
    let fx = Fx::with_server(cookie_server());
    let (_, me) = fx.request("Me", "{{base}}/me", &[]);
    let jar = fx.root().join("jar.json");
    fs::write(&jar, "not a cookie jar").unwrap();
    let out = fx.send(&me, &["--cookie-jar", jar.to_str().unwrap()]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    assert!(
        stderr(&out).contains("cookies.invalid_file"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fx.srv.count(), 0);
}

// ---------------------------------------------------------------- AC-11.d / AC-17 (env mode)

/// Proxy answering every request itself with `200 proxied`.
fn proxy() -> Server {
    Server::with(|_| text_reply("proxied".into()))
}

#[test]
fn ac11_d_http_proxy_env_routes_request_through_proxy() {
    let fx = Fx::new();
    let proxy = proxy();
    let (_, file) = fx.request("Get", "{{base}}/x", &[]);
    let out = fx.send_env(&file, &[], &[("HTTP_PROXY", Some(&proxy.base))]);
    assert_ok(&out);
    let seen = proxy.hits();
    assert_eq!(seen.len(), 1, "one proxy connection");
    assert!(
        seen[0]
            .head
            .starts_with(&format!("GET http://127.0.0.1:{}/x ", fx.srv.port())),
        "absolute-form via proxy: {}",
        seen[0].head
    );
    assert_eq!(stdout(&out), "proxied");
    assert_eq!(fx.srv.count(), 0);
}

#[test]
fn ac11_d_no_proxy_env_bypasses_proxy() {
    let fx = Fx::new();
    let proxy = proxy();
    let (_, file) = fx.request("Get", "{{base}}/x", &[]);
    let out = fx.send_env(
        &file,
        &[],
        &[
            ("HTTP_PROXY", Some(&proxy.base)),
            ("NO_PROXY", Some("127.0.0.1")),
        ],
    );
    assert_ok(&out);
    assert_eq!(proxy.count(), 0, "NO_PROXY host goes direct");
    assert_eq!(fx.srv.count(), 1);
    assert_eq!(stdout(&out), "/x");
}

// ---------------------------------------------------------------- AC-11.e

#[test]
fn ac11_e_repeated_cacert_trusts_local_tls_server() {
    let tls = TlsServer::start();
    let fx = Fx::new();
    let other = fx.root().join("other-ca.pem");
    fs::write(&other, fresh_ca().pem()).unwrap();
    let ca = fx.root().join("ca.pem");
    fs::write(&ca, &tls.ca_pem).unwrap();
    let (_, file) = fx.request("Tls", &format!("{}/secure", tls.base), &[]);
    let out = fx.send(
        &file,
        &[
            "--cacert",
            other.to_str().unwrap(),
            "--cacert",
            ca.to_str().unwrap(),
        ],
    );
    assert_ok(&out);
    assert_eq!(stdout(&out), "/secure");
    assert_eq!(tls.count(), 1);
}

#[test]
fn ac11_e_without_cacert_tls_server_is_http_tls_exit_1() {
    let tls = TlsServer::start();
    let fx = Fx::new();
    let (_, file) = fx.request("Tls", &format!("{}/secure", tls.base), &[]);
    let out = fx.send(&file, &[]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
    assert!(stderr(&out).contains("http.tls"), "{}", stderr(&out));
    assert_eq!(tls.count(), 0, "handshake refused, no request");
}

// ---------------------------------------------------------------- AC-11.f

fn assert_help_lists_flags(lang: &str, out: &Output) {
    assert_ok(out);
    let help = squash(&stdout(out));
    let msgs = ftl(lang, "cli.ftl");
    for (flag, key) in [
        ("--cookie-jar", "cli-send-cookie-jar"),
        ("--cacert", "cli-send-cacert"),
    ] {
        let text = msgs
            .get(key)
            .unwrap_or_else(|| panic!("{lang}/cli.ftl lacks {key}"));
        assert!(
            help.contains(&format!("{flag} ")),
            "{lang}: help lacks {flag}: {help}"
        );
        assert!(
            help.contains(&squash(text)),
            "{lang}: help lacks {key} text {text:?}: {help}"
        );
    }
}

#[test]
fn ac11_f_send_help_lists_new_flags_in_english() {
    let out = sendrook().args(["send", "--help"]).output().unwrap();
    assert_help_lists_flags("en", &out);
}

#[test]
fn ac11_f_send_help_lists_new_flags_in_vietnamese() {
    let out = sendrook()
        .args(["send", "--lang", "vi", "--help"])
        .output()
        .unwrap();
    assert_help_lists_flags("vi", &out);
    let en = ftl("en", "cli.ftl");
    let vi = ftl("vi", "cli.ftl");
    assert_ne!(en.get("cli-send-cookie-jar"), vi.get("cli-send-cookie-jar"));
    assert_ne!(en.get("cli-send-cacert"), vi.get("cli-send-cacert"));
}
