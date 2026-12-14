//! `sendrook send` on Socket.IO and GraphQL subscription requests.
//!
//! Fixture: `sendrook init dialects-api`, then env `Local` (`gqlUrl`, `sioUrl` pointing at
//! the graphql-ws and Socket.IO fixture servers, `apiKey` a plain variable `k-plain`) and
//! collection `Realtime` with `Prices` (subscription `OnPrice`) and `SIO Notifications`
//! (`kind: socketio`), written to the paths the CLI is called with.

use std::fs;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_model::{
    Auth, Body, Environment, Extra, GraphqlWsSpec, Id, KeyValue, Request, RequestKind,
    RequestSettings, SavedEmit, SocketioSpec, Variable, to_yaml,
};
use serde_json::Value;
use tempfile::TempDir;

const PRICES_FILE: &str = "collections/realtime/prices.req.yaml";
const SIO_FILE: &str = "collections/realtime/sio-notifications.req.yaml";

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

fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Default::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

struct Fixture {
    _tmp: TempDir,
    home: TempDir,
    root: PathBuf,
    gql: GqlFixture,
    sio: SioFixture,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("dialects-api"),
            home: tempfile::tempdir().unwrap(),
            gql: graphql_ws::spawn(GqlOptions::default()),
            sio: sio::spawn(SioOptions::default()),
            _tmp: tmp,
        };
        let out = fx
            .sendrook()
            .current_dir(fx.root.parent().unwrap())
            .args(["init", "dialects-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    fn write_files(&self) {
        let dir = self.root.join("collections/realtime");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("_collection.yaml"),
            format!("id: {}\nname: Realtime\n", Id::new()),
        )
        .unwrap();

        let mut prices = request("Prices", RequestKind::Graphql, "POST", "{{gqlUrl}}/graphql");
        prices.body = Body::Graphql {
            query: "subscription OnPrice { price(symbol: \"BTC\") { value at } }".into(),
            variables: String::new(),
            operation_name: Some("OnPrice".into()),
            extra: Extra::new(),
        };
        prices.headers = vec![KeyValue::new("Authorization", "Bearer {{apiKey}}")];
        prices.graphql_ws = Some(GraphqlWsSpec {
            init_payload: r#"{"token": "{{apiKey}}"}"#.into(),
            ..GraphqlWsSpec::default()
        });
        let mut notifications = request(
            "SIO Notifications",
            RequestKind::Socketio,
            "GET",
            "{{sioUrl}}/admin?token=1",
        );
        notifications.socketio = Some(SocketioSpec {
            auth: r#"{"token": "{{apiKey}}"}"#.into(),
            listeners: vec!["notify".into()],
            messages: vec![SavedEmit {
                name: "Join ops".into(),
                event: "join".into(),
                args: r#"["ops"]"#.into(),
                ack: true,
            }],
            ..SocketioSpec::default()
        });
        for (file, r) in [(PRICES_FILE, prices), (SIO_FILE, notifications)] {
            fs::write(self.root.join(file), to_yaml(&r).unwrap()).unwrap();
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let gql_url = self.gql.url();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var("gqlUrl", gql_url.trim_end_matches("/graphql")),
                var("sioUrl", &self.sio.url("")),
                var("apiKey", "k-plain"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
    }

    fn sendrook(&self) -> Command {
        let home = self.home.path();
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", home.join("sendrook-data"))
            .timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook send <root>/<file> --env <env> [extra args]`, run in `root`.
    fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(&self.root)
            .arg("send")
            .arg(self.root.join(file))
            .args(["--env", env])
            .args(extra)
            .output()
            .unwrap()
    }

    /// The exit code of the setup error `env.not_found` (an environment that does not
    /// exist), the code a refused kind exits with.
    fn setup_exit(&self) -> Option<i32> {
        let out = self.send(PRICES_FILE, "Nowhere", &[]);
        assert!(stderr(&out).contains("env.not_found"), "{}", stderr(&out));
        out.status.code()
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `file` sent in text and `--format json`: setup exit, `send.kind_unsupported {kind}`.
fn assert_refused(fx: &Fixture, file: &str, kind: &str) {
    let setup = fx.setup_exit();
    let out = fx.send(file, "Local", &[]);
    assert_eq!(out.status.code(), setup, "{}", stderr(&out));
    assert!(
        stderr(&out).contains("send.kind_unsupported"),
        "{}",
        stderr(&out)
    );

    let out = fx.send(file, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), setup, "{}", stderr(&out));
    let doc: Value = serde_json::from_str(&stdout(&out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(&out), stderr(&out)));
    assert_eq!(doc["schema"], "sendrook.send/1", "{doc}");
    assert_eq!(doc["error"]["code"], "send.kind_unsupported", "{doc}");
    assert_eq!(doc["error"]["args"]["kind"], kind, "{doc}");
}

#[test]
fn ac16_a_socketio_request_is_refused_with_the_setup_exit() {
    let fx = Fixture::new();
    assert_refused(&fx, SIO_FILE, "socketio");
    assert!(fx.sio.handshakes().is_empty(), "{:?}", fx.sio.handshakes());
}

#[test]
fn ac16_b_subscription_request_is_refused_with_the_setup_exit() {
    let fx = Fixture::new();
    assert_refused(&fx, PRICES_FILE, "graphql_subscription");
    assert!(fx.gql.handshakes().is_empty(), "{:?}", fx.gql.handshakes());
}
