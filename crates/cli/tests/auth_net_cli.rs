//! `sendrook send` with auth, cookies, proxies, extra CAs and the secret store
//! (M3B T17): black-box through the binary. Workspaces are built with the
//! engine's public API over a `MemoryStore`; child processes run with
//! `SENDROOK_SECRET_STORE=file` (passphrase `pw`) unless a test picks another
//! store, and with the proxy env vars cleared, so the OS keychain is never
//! touched. Servers, OAuth2 providers and proxies are localhost threads (AR-101).
//!
//! Clause → tests: AC-03.e `ac03_e_*`, AC-03.f `ac03_f_*`, AC-11.a–f `ac11_<x>_*`.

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

/// The binary without locale or proxy env, with the age-file store (`pw`).
fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-auth_net_cli"),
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

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> Option<i32> {
    out.status.code()
}

fn assert_ok(out: &Output) {
    assert_eq!(code(out), Some(0), "stderr: {}", stderr(out));
}

fn assert_exit_1(out: &Output) {
    assert_eq!(code(out), Some(1), "stderr: {}", stderr(out));
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `id = value` messages of `locales/<lang>/<file>` (continuation lines joined).
fn ftl(lang: &str, file: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(repo().join("locales").join(lang).join(file)).unwrap();
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(v) = current.as_ref().and_then(|id| out.get_mut(id)) {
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

/// Longest literal run (text outside `{ … }` placeables) of a Fluent value.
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

/// Literal text of the English translation of error/warning `code`.
fn translated(code: &str) -> String {
    let key = code.replace('.', "-");
    let value = ftl("en", "errors.ftl")
        .remove(&key)
        .unwrap_or_else(|| panic!("en/errors.ftl lacks {key}"));
    let lit = literal(&value);
    assert!(!lit.is_empty(), "{key} has literal text");
    lit
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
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
        self.head.lines().skip(1).find_map(|line| {
            let (k, v) = line.trim_end_matches('\r').split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    }
}

/// Reads one HTTP/1.1 request (head + `Content-Length` body).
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
    let probe = Hit {
        head: head.clone(),
        body: String::new(),
    };
    let len: usize = probe
        .header("content-length")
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

/// `(status line, extra header lines, content type, body)`.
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

/// Localhost HTTP server answering with `reply(&hit)` and recording each hit.
struct Server {
    base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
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

    /// The single hit whose path starts with `path`.
    fn hit(&self, path: &str) -> Hit {
        let found: Vec<Hit> = self
            .hits()
            .into_iter()
            .filter(|h| h.path().starts_with(path))
            .collect();
        assert_eq!(found.len(), 1, "one hit on {path}: {found:?}");
        found.into_iter().next().unwrap()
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

fn fresh_ca() -> rcgen::CertifiedIssuer<'static, rcgen::KeyPair> {
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Sendrook T17 CA");
    params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    rcgen::CertifiedIssuer::self_signed(params, rcgen::KeyPair::generate().unwrap()).unwrap()
}

/// Local HTTPS/1.1 server for `127.0.0.1`/`localhost` signed by a fresh CA.
struct TlsServer {
    base: String,
    ca_pem: String,
    count: Arc<Mutex<usize>>,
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
                    let Ok(conn) = rustls::ServerConnection::new(config) else {
                        return;
                    };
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
        block_on(engine.create_workspace(dir.path(), "T17", WorkspaceTemplate::Empty)).unwrap();
        let (collection, _) =
            block_on(engine.create_item(ParentRef::Workspace, NewItem::Collection, "Api", None))
                .unwrap();
        let fx = Fx {
            dir,
            engine,
            collection,
            srv,
        };
        let rev = fx.revision();
        block_on(fx.engine.set_globals(vec![var("base", &fx.srv.base)], rev)).unwrap();
        fx
    }

    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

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
            .expect("created environment");
        env.variables = vars;
        let id = env.id;
        block_on(self.engine.save_environment(env, snap.revision)).unwrap();
        id
    }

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

    /// Saved request `name` in `Api` (auth inherited); returns (id, file).
    fn request(&self, name: &str, url: &str, headers: &[(&str, &str)]) -> (Id, PathBuf) {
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
        block_on(self.engine.save_request(id)).unwrap();
        (id, self.engine.item_file(id).unwrap())
    }

    fn send(&self, file: &Path, args: &[&str]) -> Output {
        self.send_env(file, args, &[])
    }

    /// `send <file> <args…>` with extra env (`(k, None)` removes `k`).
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

    /// Env `Dev` with secret row `token`, request `Authorization: Bearer {{token}}`.
    fn secret_fixture(&self) -> (Id, PathBuf) {
        let dev = self.env(
            "Dev",
            vec![Variable {
                secret: true,
                ..var("token", "")
            }],
        );
        let (_, file) = self.request(
            "Secret",
            "{{base}}/secret",
            &[("Authorization", "Bearer {{token}}")],
        );
        (dev, file)
    }

    /// Stores `token` = `value` for env `dev` in `<root>/.sendrook/secrets.age`.
    fn age_secret(&self, dev: Id, value: &str) {
        let path = self.root().join(".sendrook").join("secrets.age");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let store = AgeFileStore::open(&path, PASSPHRASE).unwrap();
        let key = format!("sendrook/{}/{dev}/token", self.workspace_id());
        store.set(&key, value).unwrap();
    }

    fn authorization(&self) -> Option<String> {
        self.srv.hit("/secret").header("authorization")
    }
}

/// Non-empty stderr lines mentioning `code`.
fn lines_with<'a>(err: &'a str, code: &str) -> Vec<&'a str> {
    err.lines().filter(|l| l.contains(code)).collect()
}

// ---------------------------------------------------------------- AC-03.e / AC-03.f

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
    let warn = lines_with(&err, "vars.secret_unavailable");
    assert!(
        warn.iter()
            .any(|l| l.contains("token") && l.contains(&translated("vars.secret_unavailable"))),
        "translated warning line naming token: {err}"
    );
    assert_eq!(fx.authorization().as_deref(), Some("Bearer {{token}}"));
}

#[test]
fn ac03_e_store_none_with_strict_exits_1_before_network() {
    let fx = Fx::new();
    let (_, file) = fx.secret_fixture();
    let out = fx.send_env(
        &file,
        &["--env", "Dev", "--strict"],
        &[("SENDROOK_SECRET_STORE", Some("none"))],
    );
    assert_exit_1(&out);
    assert_eq!(fx.srv.count(), 0, "no request");
}

#[test]
fn ac03_e_file_store_with_passphrase_sends_the_real_value() {
    let fx = Fx::new();
    let (dev, file) = fx.secret_fixture();
    fx.age_secret(dev, "s3cr3t");
    let out = fx.send(&file, &["--env", "Dev"]);
    assert_ok(&out);
    assert_eq!(fx.authorization().as_deref(), Some("Bearer s3cr3t"));
    assert!(!stderr(&out).contains("vars.secret_unavailable"));
    assert!(!stderr(&out).contains("s3cr3t"), "{}", stderr(&out));
}

#[test]
fn ac03_e_file_store_without_passphrase_behaves_like_none() {
    let fx = Fx::new();
    let (dev, file) = fx.secret_fixture();
    fx.age_secret(dev, "s3cr3t");
    let no_pass = [("SENDROOK_SECRETS_PASSPHRASE", None)];
    let out = fx.send_env(&file, &["--env", "Dev"], &no_pass);
    assert_ok(&out);
    let err = stderr(&out);
    assert!(
        lines_with(&err, "vars.secret_unavailable")
            .iter()
            .any(|l| l.contains("token")),
        "{err}"
    );
    assert_eq!(fx.authorization().as_deref(), Some("Bearer {{token}}"));

    let strict = fx.send_env(&file, &["--env", "Dev", "--strict"], &no_pass);
    assert_exit_1(&strict);
    assert_eq!(fx.srv.count(), 1, "strict run sent nothing");
}

/// Default `os` mode on a headless Linux box: no Secret Service on the session
/// bus and no passphrase → same as `none`, not `secret.locked`.
#[cfg(target_os = "linux")]
#[test]
fn ac03_e_os_store_without_keychain_or_passphrase_behaves_like_none() {
    let fx = Fx::new();
    let (dev, file) = fx.secret_fixture();
    fx.age_secret(dev, "s3cr3t");
    let headless = [
        ("SENDROOK_SECRET_STORE", Some("os")),
        ("SENDROOK_SECRETS_PASSPHRASE", None),
        (
            "DBUS_SESSION_BUS_ADDRESS",
            Some("unix:path=/nonexistent/sendrook-bus"),
        ),
    ];
    let out = fx.send_env(&file, &["--env", "Dev"], &headless);
    assert_ok(&out);
    let err = stderr(&out);
    assert!(!err.contains("secret.locked"), "{err}");
    assert!(
        lines_with(&err, "vars.secret_unavailable")
            .iter()
            .any(|l| l.contains("token")),
        "{err}"
    );
    assert_eq!(fx.authorization().as_deref(), Some("Bearer {{token}}"));

    let strict = fx.send_env(&file, &["--env", "Dev", "--strict"], &headless);
    assert_exit_1(&strict);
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
        !stderr(&out).contains("vars.secret_unavailable"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fx.authorization().as_deref(), Some("Bearer x"));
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
        !stderr(&out).contains("vars.secret_unavailable"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fx.authorization().as_deref(), Some("Bearer x"));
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
    assert_ok(&fx.send(&file, &[]));
    let cli = fx.srv.hit("/me").header("authorization");
    assert_eq!(cli.as_deref(), Some("Basic dTpw"));

    block_on(
        fx.engine
            .execute(id, SendContext::default(), CancellationToken::new()),
    )
    .unwrap();
    let all: Vec<Option<String>> = fx
        .srv
        .hits()
        .iter()
        .map(|h| h.header("authorization"))
        .collect();
    assert_eq!(all.len(), 2);
    assert!(
        all.iter().all(|a| *a == cli),
        "same wire as engine: {all:?}"
    );
}

// ---------------------------------------------------------------- AC-11.b

fn assert_login_required(grant: OAuth2Grant) {
    let idp = provider();
    let fx = Fx::new();
    fx.collection_auth(Auth::Oauth2(oauth2(grant, &idp.base)));
    let (_, file) = fx.request("Me", "{{base}}/me", &[]);
    let out = fx.send(&file, &[]);
    assert_exit_1(&out);
    assert!(
        stderr(&out).contains("auth.oauth2_login_required"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fx.srv.count(), 0, "target got no request");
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
    assert_ok(&fx.send(&file, &[]));
    assert!(
        idp.hits()
            .iter()
            .any(|h| h.body.contains("grant_type=client_credentials")),
        "token fetched from the provider with the client_credentials grant"
    );
    assert_eq!(
        fx.srv.hit("/me").header("authorization").as_deref(),
        Some("Bearer at1")
    );
}

// ---------------------------------------------------------------- AC-11.c

/// `/login` sets `sid=1; Max-Age=3600`; every request is recorded.
fn cookie_server() -> Server {
    Server::with(|hit| {
        let headers = if hit.path().starts_with("/login") {
            vec!["Set-Cookie: sid=1; Path=/; Max-Age=3600".to_string()]
        } else {
            vec![]
        };
        ("200 OK", headers, "text/plain", "ok".to_string())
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
    assert!(jar.is_file(), "jar.json written after run 1");

    assert_ok(&fx.send(&me, &["--cookie-jar", jar_arg]));
    assert_eq!(fx.srv.hit("/me").header("cookie").as_deref(), Some("sid=1"));
}

#[cfg(unix)]
#[test]
fn ac11_c_cookie_jar_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fx::with_server(cookie_server());
    let (_, login) = fx.request("Login", "{{base}}/login", &[]);
    let jar = fx.root().join("jar.json");
    assert_ok(&fx.send(&login, &["--cookie-jar", jar.to_str().unwrap()]));
    let mode = fs::metadata(&jar).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "persistent cookies readable by the owner only");
    assert!(fs::read_to_string(&jar).unwrap().contains("sid"));
}

#[test]
fn ac11_c_without_flag_jar_lives_for_one_run_only() {
    let fx = Fx::with_server(cookie_server());
    fx.request("Login", "{{base}}/login", &[]);
    let (_, me) = fx.request(
        "Me",
        "{{base}}/me",
        &[("X-Dep", "{{response(\"Login\", \"missing\").body}}")],
    );
    let (_, plain) = fx.request("Plain", "{{base}}/plain", &[]);

    assert_ok(&fx.send(&me, &[]));
    assert_eq!(
        fx.srv.hit("/me").header("cookie").as_deref(),
        Some("sid=1"),
        "Me got Login's cookie in the same run"
    );

    assert_ok(&fx.send(&plain, &[]));
    assert_eq!(
        fx.srv.hit("/plain").header("cookie"),
        None,
        "next run starts with an empty jar"
    );
}

#[test]
fn ac11_c_broken_cookie_jar_file_is_invalid_file_exit_1() {
    let fx = Fx::with_server(cookie_server());
    let (_, me) = fx.request("Me", "{{base}}/me", &[]);
    let jar = fx.root().join("jar.json");
    fs::write(&jar, "not a cookie jar").unwrap();
    let out = fx.send(&me, &["--cookie-jar", jar.to_str().unwrap()]);
    assert_exit_1(&out);
    assert!(
        stderr(&out).contains("cookies.invalid_file"),
        "{}",
        stderr(&out)
    );
}

// ---------------------------------------------------------------- AC-11.d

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
    assert_eq!(proxy.count(), 1, "one proxy connection");
    assert_eq!(fx.srv.count(), 0, "target reached only via the proxy");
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
    assert_eq!(tls.count(), 1);
}

#[test]
fn ac11_e_without_cacert_tls_server_is_http_tls_exit_1() {
    let tls = TlsServer::start();
    let fx = Fx::new();
    let (_, file) = fx.request("Tls", &format!("{}/secure", tls.base), &[]);
    let out = fx.send(&file, &[]);
    assert_exit_1(&out);
    assert!(stderr(&out).contains("http.tls"), "{}", stderr(&out));
}

// ---------------------------------------------------------------- AC-11.f

fn assert_help_lists_flags(lang: &str, out: &Output) {
    assert_ok(out);
    let help = squash(&String::from_utf8_lossy(&out.stdout));
    let msgs = ftl(lang, "cli.ftl");
    for (flag, key) in [
        ("--cookie-jar", "cli-send-cookie-jar"),
        ("--cacert", "cli-send-cacert"),
    ] {
        let text = msgs
            .get(key)
            .unwrap_or_else(|| panic!("{lang}/cli.ftl lacks {key}"));
        assert!(help.contains(flag), "{lang}: help lacks {flag}: {help}");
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
    for key in ["cli-send-cookie-jar", "cli-send-cacert"] {
        assert_ne!(en.get(key), vi.get(key), "{key} is translated");
    }
}
