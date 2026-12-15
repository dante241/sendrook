//! AC-24: `sendrook send` / `sendrook run` with plugin auth. Workspace W (`sendrook
//! init shop`, then `Shop` with Bearer `{{user}}`, `Get me` with plugin auth
//! `auth-const`, `Plain` inheriting, environment `Dev` with `user = ada`) is written as
//! files; `auth-const` is installed and approved through the engine API on
//! `<tmp>/cfg/settings.json`, and the binary runs with `SENDROOK_DATA_DIR = <tmp>/cfg`,
//! HOME and the XDG/AppData folders in the temp folder. Server S records every request.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-24.a | `ac24_a_send_applies_the_plugin_like_the_engine` |
//! | AC-24.b | `ac24_b_send_without_the_plugin_is_a_coded_error` |
//! | AC-24.c | `ac24_c_run_reports_the_plugin_error_and_sends_the_rest` |

use std::fs;
use std::future::Future;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::thread;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::fixture::plugin_wasm;
use sendrook_engine::{
    CancellationToken, Engine, EngineShared, MemoryStore, SecretStore, SharedOptions,
};
use sendrook_model::{
    Auth, BearerAuth, Environment, EnvironmentSelection, Extra, Id, KeyValue, PluginAuth,
    PluginGrants, Request, RequestKind, SendContext, Variable, to_yaml,
};
use serde_json::Value;
use tempfile::TempDir;

const GET_ME_FILE: &str = "collections/shop/get-me.req.yaml";

/// Runs `f` to completion on this thread; the engine's work runs on its own runtime.
fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        thread::park();
    }
}

/// One request S received: path, query and headers in order (lowercase names).
#[derive(Debug, Clone)]
struct Got {
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        (self.headers.iter())
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Server S on `127.0.0.1:<port>`: `200 {}` to everything, recording each request.
fn server() -> (String, Arc<Mutex<Vec<Got>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Arc<Mutex<Vec<Got>>> = Arc::default();
    let hits = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let hits = hits.clone();
            thread::spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    return;
                }
                let target = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((k, v)) = line.trim_end().split_once(':') {
                        headers.push((k.trim().to_lowercase(), v.trim().to_owned()));
                    }
                }
                hits.lock().unwrap().push(Got {
                    path: path.to_owned(),
                    query: query.to_owned(),
                    headers,
                });
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
            });
        }
    });
    (base, log)
}

struct Fx {
    _tmp: TempDir,
    base: PathBuf,
    root: PathBuf,
    url: String,
    log: Arc<Mutex<Vec<Got>>>,
    dev: Id,
    get_me: Id,
}

fn nested(key: &str, yaml: String) -> String {
    let body: String = yaml.lines().map(|l| format!("  {l}\n")).collect();
    format!("{key}:\n{body}")
}

fn request(name: &str, url: &str, headers: Vec<KeyValue>, auth: Auth) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Http);
    r.method = "GET".into();
    r.url = url.into();
    r.headers = headers;
    r.auth = auth;
    r
}

/// Workspace W written as files on a new temp folder, with server S running.
fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    for dir in ["cfg", "home", "in"] {
        fs::create_dir_all(base.join(dir)).unwrap();
    }
    let (url, log) = server();
    let mut fx = Fx {
        _tmp: tmp,
        root: base.join("shop"),
        base,
        url,
        log,
        dev: Id::new(),
        get_me: Id::new(),
    };
    let out = fx
        .sendrook()
        .current_dir(&fx.base)
        .args(["init", "shop"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));

    let shop = fx.root.join("collections/shop");
    fs::create_dir_all(&shop).unwrap();
    let bearer = Auth::Bearer(BearerAuth {
        token: "{{user}}".into(),
        prefix: None,
        extra: Extra::new(),
    });
    fs::write(
        shop.join("_collection.yaml"),
        format!(
            "id: {}\nname: Shop\n{}",
            Id::new(),
            nested("auth", to_yaml(&bearer).unwrap())
        ),
    )
    .unwrap();
    let plugin = Auth::Plugin(PluginAuth {
        plugin: "auth-const".into(),
        auth_type: "token".into(),
        fields: [("user", "{{user}}"), ("key", "k-secret-1")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into(),
        extra: Extra::new(),
    });
    let echo = format!("{}/echo", fx.url);
    let get_me = request(
        "Get me",
        &echo,
        vec![KeyValue::new("Accept", "application/json")],
        plugin,
    );
    fx.get_me = get_me.id;
    fs::write(fx.root.join(GET_ME_FILE), to_yaml(&get_me).unwrap()).unwrap();
    let plain = request("Plain", &echo, vec![], Auth::Inherit);
    fs::write(shop.join("plain.req.yaml"), to_yaml(&plain).unwrap()).unwrap();

    let envs = fx.root.join("environments");
    fs::create_dir_all(&envs).unwrap();
    let dev = Environment {
        id: fx.dev,
        name: "Dev".into(),
        color: None,
        variables: vec![Variable {
            key: "user".into(),
            value: "ada".into(),
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Extra::new(),
        }],
        extra: Extra::new(),
    };
    fs::write(envs.join("dev.env.yaml"), to_yaml(&dev).unwrap()).unwrap();
    fx
}

impl Fx {
    /// An engine on `<tmp>/cfg/settings.json` (the CLI's `SENDROOK_DATA_DIR`).
    fn engine(&self) -> Engine {
        let options = SharedOptions {
            settings_path: Some(self.base.join("cfg/settings.json")),
            secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
            ..SharedOptions::default()
        };
        Engine::with_shared(EngineShared::new(options).unwrap())
    }

    /// Installs and approves `auth-const` through the engine API.
    fn install(&self) {
        let path = self.base.join("in/auth_const.wasm");
        fs::write(&path, plugin_wasm("auth_const", &[])).unwrap();
        let engine = self.engine();
        let info = block_on(engine.plugin_install(path, false))
            .unwrap_or_else(|e| panic!("install: {} {:?}", e.code(), e.args()));
        let all = PluginGrants {
            network: true,
            variables: true,
            secrets: true,
        };
        block_on(engine.plugin_approve(&info.manifest.id, all))
            .unwrap_or_else(|e| panic!("approve: {} {:?}", e.code(), e.args()));
    }

    fn got(&self) -> Vec<Got> {
        self.log.lock().unwrap().clone()
    }

    /// The binary with HOME, the XDG / AppData folders and the data folder in `<tmp>`.
    fn sendrook(&self) -> Command {
        let home = self.base.join("home");
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", self.base.join("cfg"))
            .timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook send <W>/collections/shop/get-me.req.yaml --env Dev --format json`.
    fn send_get_me(&self) -> Output {
        self.sendrook()
            .arg("send")
            .arg(self.root.join(GET_ME_FILE))
            .args(["--env", "Dev", "--format", "json"])
            .output()
            .unwrap()
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout_json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            stderr(out)
        )
    })
}

/// The headers of `got` that the request and its auth set, in order.
fn own_headers(got: &Got) -> Vec<(String, String)> {
    (got.headers.iter())
        .filter(|(k, _)| ["accept", "x-const", "authorization"].contains(&k.as_str()))
        .cloned()
        .collect()
}

fn sig(got: &Got) -> Option<&str> {
    got.query.split('&').find(|p| p.starts_with("sig="))
}

#[test]
fn ac24_a_send_applies_the_plugin_like_the_engine() {
    let fx = fx();
    fx.install();
    let out = fx.send_get_me();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let cli = fx.got().pop().expect("S got the CLI send");
    assert_eq!(cli.header("x-const"), Some("c-1"));
    assert_eq!(sig(&cli), Some("sig=s-1"));

    let engine = fx.engine();
    block_on(engine.open_workspace(&fx.root))
        .unwrap_or_else(|e| panic!("open: {} {:?}", e.code(), e.args()));
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(fx.dev),
        ..SendContext::default()
    };
    block_on(engine.execute(fx.get_me, ctx, CancellationToken::new()))
        .unwrap_or_else(|e| panic!("execute: {} {:?}", e.code(), e.args()));
    let app = fx.got().pop().expect("S got the engine send");
    assert_eq!(own_headers(&cli), own_headers(&app));
    assert_eq!(sig(&cli), sig(&app));
}

#[test]
fn ac24_b_send_without_the_plugin_is_a_coded_error() {
    let fx = fx();
    let out = fx.send_get_me();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let v = stdout_json(&out);
    assert_eq!(v["schema"], "sendrook.send/1", "{v}");
    assert_eq!(v["error"]["code"], "plugin.not_installed", "{v}");
    assert!(fx.got().is_empty(), "{:?}", fx.got());
}

#[test]
fn ac24_c_run_reports_the_plugin_error_and_sends_the_rest() {
    let fx = fx();
    let report = fx.base.join("r.json");
    let out = fx
        .sendrook()
        .arg("run")
        .arg(&fx.root)
        .args([
            "--env",
            "Dev",
            "--reporter",
            "json",
            "--reporter-json-export",
        ])
        .arg(&report)
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(
        &fs::read(&report)
            .unwrap_or_else(|e| panic!("{}: {e}\n{}", report.display(), stderr(&out))),
    )
    .unwrap();
    let items = r["iterations"][0]["items"].as_array().expect("items");
    let item = |name: &str| {
        (items.iter())
            .find(|i| i["name"] == name)
            .unwrap_or_else(|| panic!("no item {name} in {items:?}"))
            .clone()
    };
    assert_eq!(item("Get me")["error"]["code"], "plugin.not_installed");
    assert_eq!(item("Plain")["status"], 200);
    let got = fx.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].path, "/echo");
}
