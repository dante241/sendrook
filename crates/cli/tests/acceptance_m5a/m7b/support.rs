//! The `rpc-api` workspace of the "Fixture chung" for the CLI clauses, written after
//! `sendrook init rpc-api` (a workspace created on this machine is trusted): env `Local`
//! (`apiKey` a plain variable `k-plain`), collection `RPC` (Bearer `{{apiKey}}`) with the
//! nine gRPC / MCP requests, `protos/` copied from the gRPC fixture. The gRPC fixture
//! server and the MCP HTTP fixture run for the life of the fixture. HOME and the data
//! folders point into temp dirs.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_grpc::fixture::{Fixture as GrpcFixture, FixtureOptions};
use sendrook_mcp::fixture::HttpFixture;
use sendrook_model::{
    Auth, BearerAuth, Body, Environment, Extra, GrpcSource, GrpcSpec, Id, KeyValue, McpCall,
    McpCallKind, McpSpec, McpTransport, Request, RequestKind, RequestSettings, Variable, to_yaml,
};
use tempfile::TempDir;

pub const SAY_HELLO_FILE: &str = "collections/rpc/greeter-sayhello.req.yaml";
pub const SAY_HELLO_STREAM_FILE: &str = "collections/rpc/greeter-sayhellostream.req.yaml";
pub const COLLECT_FILE: &str = "collections/rpc/greeter-collect.req.yaml";
pub const CHAT_FILE: &str = "collections/rpc/greeter-chat.req.yaml";
pub const PROTO_FILE: &str = "collections/rpc/greeter-proto.req.yaml";
pub const LOCAL_TOOLS_FILE: &str = "collections/rpc/local-tools.req.yaml";
pub const MODERN_TOOLS_FILE: &str = "collections/rpc/modern-tools.req.yaml";
pub const REMOTE_TOOLS_FILE: &str = "collections/rpc/remote-tools.req.yaml";
pub const LEGACY_REMOTE_FILE: &str = "collections/rpc/legacy-remote.req.yaml";

pub const SEARCH_ARGS: &str = r#"{"pattern": "**/*.yaml", "contains": "baseUrl", "limit": 5}"#;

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

pub fn request(name: &str, kind: RequestKind, url: &str) -> Request {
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
        method: "POST".into(),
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

pub fn grpc_request(name: &str, method: &str, message: &str) -> Request {
    let mut r = request(name, RequestKind::Grpc, "grpc://{{grpcHost}}");
    r.grpc = Some(GrpcSpec {
        source: GrpcSource::Reflection,
        method: method.into(),
        message: message.into(),
        extra: Extra::new(),
    });
    r
}

pub fn search_call(arguments: &str) -> McpCall {
    McpCall {
        kind: McpCallKind::Tool,
        name: "search_files".into(),
        arguments: arguments.into(),
    }
}

pub fn stdio_request(name: &str, args: &str) -> Request {
    let mut r = request(name, RequestKind::Mcp, "");
    r.mcp = Some(McpSpec {
        transport: McpTransport::Stdio {
            command: format!(
                "node \"{}\" {args}",
                sendrook_mcp::fixture::stdio_script().display()
            ),
            env: vec![KeyValue::new("FIXTURE_TOKEN", "{{apiKey}}")],
            cwd: None,
            extra: Extra::new(),
        },
        call: Some(search_call(SEARCH_ARGS)),
        extra: Extra::new(),
    });
    r
}

pub fn http_mcp_request(name: &str, path: &str) -> Request {
    let mut r = request(name, RequestKind::Mcp, &format!("{{{{mcpUrl}}}}{path}"));
    r.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: Some(search_call(SEARCH_ARGS)),
        extra: Extra::new(),
    });
    r
}

fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

pub struct Fixture {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub grpc: GrpcFixture,
    pub mcp: HttpFixture,
}

impl Fixture {
    pub fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("rpc-api"),
            tmp,
            home,
            grpc: sendrook_grpc::fixture::spawn(FixtureOptions::default()),
            mcp: sendrook_mcp::fixture::http(),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "rpc-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    fn write_files(&self) {
        let dir = self.root.join("collections/rpc");
        fs::create_dir_all(&dir).unwrap();
        let auth = Auth::Bearer(BearerAuth {
            token: "{{apiKey}}".into(),
            prefix: None,
            extra: Extra::new(),
        });
        fs::write(
            dir.join("_collection.yaml"),
            format!(
                "id: {}\nname: RPC\n{}",
                Id::new(),
                nested("auth", to_yaml(&auth).unwrap())
            ),
        )
        .unwrap();

        let mut say_hello = grpc_request(
            "Greeter.SayHello",
            "helloworld.Greeter/SayHello",
            r#"{"name": "{{who}}"}"#,
        );
        say_hello.headers = vec![KeyValue::new("X-Trace", "t1")];
        let mut proto = grpc_request(
            "Greeter proto",
            "helloworld.Greeter/SayHello",
            r#"{"name": "{{who}}"}"#,
        );
        proto.grpc.as_mut().unwrap().source = GrpcSource::Proto {
            files: vec!["protos/greeter.proto".into()],
            import_paths: vec![],
        };
        let requests = [
            (SAY_HELLO_FILE, say_hello),
            (
                SAY_HELLO_STREAM_FILE,
                grpc_request(
                    "Greeter.SayHelloStream",
                    "helloworld.Greeter/SayHelloStream",
                    r#"{"name": "{{who}}", "times": 3}"#,
                ),
            ),
            (
                COLLECT_FILE,
                grpc_request(
                    "Greeter.Collect",
                    "helloworld.Greeter/Collect",
                    r#"{"name": "a"}"#,
                ),
            ),
            (
                CHAT_FILE,
                grpc_request("Greeter.Chat", "helloworld.Greeter/Chat", ""),
            ),
            (PROTO_FILE, proto),
            (
                LOCAL_TOOLS_FILE,
                stdio_request("Local tools", "--era legacy"),
            ),
            (
                MODERN_TOOLS_FILE,
                stdio_request("Modern tools", "--era modern"),
            ),
            (REMOTE_TOOLS_FILE, http_mcp_request("Remote tools", "/mcp")),
            (
                LEGACY_REMOTE_FILE,
                http_mcp_request("Legacy remote", "/legacy"),
            ),
        ];
        for (file, r) in requests {
            self.write_request(file, &r);
        }

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![
                var("grpcHost", &self.grpc.addr.to_string()),
                var("mcpUrl", &self.mcp.base_url),
                var("who", "Sendrook"),
                var("apiKey", "k-plain"),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();

        let from = sendrook_grpc::fixture::proto_dir();
        let protos = self.root.join("protos");
        fs::create_dir_all(protos.join("common")).unwrap();
        for rel in ["greeter.proto", "common/meta.proto", "broken.proto"] {
            fs::copy(from.join(rel), protos.join(rel)).unwrap();
        }
    }

    /// Writes `r` to `<root>/<rel>`.
    pub fn write_request(&self, rel: &str, r: &Request) {
        fs::write(self.root.join(rel), to_yaml(r).unwrap()).unwrap();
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

    /// `sendrook send <root>/<file> --env Local [extra args]`, run in `root`.
    pub fn send(&self, file: &str, extra: &[&str]) -> Output {
        self.send_in(&self.root, file, extra)
    }

    /// `sendrook send <dir>/<file> --env Local [extra args]`, run in `dir`.
    pub fn send_in(&self, dir: &Path, file: &str, extra: &[&str]) -> Output {
        self.sendrook()
            .current_dir(dir)
            .arg("send")
            .arg(dir.join(file))
            .args(["--env", "Local"])
            .args(extra)
            .output()
            .unwrap()
    }

    /// A copy of the workspace in a folder this machine never saw (not trusted).
    pub fn untrusted_copy(&self) -> (TempDir, PathBuf) {
        let other = tempfile::tempdir().unwrap();
        let dir = other.path().join("rpc-copy");
        copy_dir(&self.root, &dir);
        (other, dir)
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            if e.file_name() != ".git" {
                copy_dir(&e.path(), &target);
            }
        } else {
            fs::copy(e.path(), &target).unwrap();
        }
    }
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
