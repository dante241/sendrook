//! The `dialects-api` workspace of the "Fixture chung" for the CLI, written after
//! `sendrook init dialects-api` (a workspace created on this machine is trusted): env
//! `Local` (`gqlUrl`, `sioUrl`, plain variable `apiKey` = `k-plain`), collection `Realtime`
//! with `Prices`, `Prices legacy`, `Prices once`, `SIO Notifications`, `SIO root`, against
//! `sendrook_engine::fixture`. HOME and the data folders point into temp dirs.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_model::{
    Auth, Body, Environment, Extra, GraphqlWsProtocol, GraphqlWsSpec, Id, KeyValue, Request,
    RequestKind, RequestSettings, SavedEmit, SocketioSpec, Variable, to_yaml,
};
use tempfile::TempDir;

pub const PRICES_FILE: &str = "collections/realtime/prices.req.yaml";
pub const PRICES_LEGACY_FILE: &str = "collections/realtime/prices-legacy.req.yaml";
pub const PRICES_ONCE_FILE: &str = "collections/realtime/prices-once.req.yaml";
pub const SIO_FILE: &str = "collections/realtime/sio-notifications.req.yaml";
pub const SIO_ROOT_FILE: &str = "collections/realtime/sio-root.req.yaml";

pub const ON_PRICE: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";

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

fn subscription(name: &str, query: &str, operation_name: &str) -> Request {
    let mut r = request(name, RequestKind::Graphql, "POST", "{{gqlUrl}}/graphql");
    r.body = Body::Graphql {
        query: query.into(),
        variables: String::new(),
        operation_name: Some(operation_name.into()),
        extra: Extra::new(),
    };
    r.headers = vec![KeyValue::new("Authorization", "Bearer {{apiKey}}")];
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token": "{{apiKey}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

pub struct Fixture {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub gql: GqlFixture,
    pub sio: SioFixture,
}

impl Fixture {
    pub fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("dialects-api"),
            tmp,
            home,
            gql: graphql_ws::spawn(GqlOptions::default()),
            sio: sio::spawn(SioOptions::default()),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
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

        let prices = subscription("Prices", ON_PRICE, "OnPrice");
        let mut legacy = subscription("Prices legacy", ON_PRICE, "OnPrice");
        legacy.graphql_ws.as_mut().unwrap().protocol = GraphqlWsProtocol::Legacy;
        let once = subscription(
            "Prices once",
            "subscription Once { price { value } }",
            "Once",
        );
        let mut sio = request(
            "SIO Notifications",
            RequestKind::Socketio,
            "GET",
            "{{sioUrl}}/admin",
        );
        sio.params = vec![KeyValue::new("token", "1")];
        sio.socketio = Some(SocketioSpec {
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
        let mut root = request("SIO root", RequestKind::Socketio, "GET", "{{sioUrl}}");
        root.socketio = Some(SocketioSpec::default());
        for (file, r) in [
            (PRICES_FILE, prices),
            (PRICES_LEGACY_FILE, legacy),
            (PRICES_ONCE_FILE, once),
            (SIO_FILE, sio),
            (SIO_ROOT_FILE, root),
        ] {
            fs::write(self.root.join(file), to_yaml(&r).unwrap()).unwrap();
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var(
                    "gqlUrl",
                    &format!("http://127.0.0.1:{}", self.gql.addr.port()),
                ),
                var(
                    "sioUrl",
                    &format!("http://127.0.0.1:{}", self.sio.addr.port()),
                ),
                var("apiKey", "k-plain"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
    }

    pub fn sendrook(&self) -> Command {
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

    /// `sendrook send <file> --env <env> [extra args]`.
    pub fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(&self.root)
            .arg("send")
            .arg(self.root.join(file))
            .args(["--env", env])
            .args(extra)
            .output()
            .unwrap()
    }
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
