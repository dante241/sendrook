//! The `shop-api` fixture of the runner clauses: made with `sendrook init` (trusted), then
//! filled by `workspace.rs`; a copy of it elsewhere is untrusted. The binary runs with
//! HOME, the XDG / AppData folders and `SENDROOK_DATA_DIR` inside the fixture and a temp
//! cwd. Output helpers parse stdout lines and JSON documents.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Stdio;
use std::process::{Command as StdCommand, Output};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use assert_cmd::Command;
use sendrook_model::Request;
use tempfile::TempDir;

pub use super::server::*;
pub use super::workspace::binary_request;
use super::workspace::{write_request, write_shop};
pub use crate::support::stderr;

pub const SHOP: &str = "collections/shop";
pub const CUSTOMERS: &str = "collections/shop/customers";
pub const GET_CUSTOMER: &str = "collections/shop/customers/get-customer.req.yaml";
pub const BINARY: &str = "collections/shop/admin/binary.req.yaml";
pub const BROKEN: &str = "collections/broken";
pub const MISSING: &str = "collections/broken/missing.req.yaml";
pub const DOWN: &str = "collections/broken/down.req.yaml";
pub const PING: &str = "collections/broken/ping.req.yaml";
pub const SLOW: &str = "collections/slow";
pub const SLOW_FILE: &str = "collections/slow/slow.req.yaml";

/// Names of every request of the fixture.
pub const REQUESTS: [&str; 13] = [
    "Get customer",
    "Create order",
    "Stats",
    "Binary",
    "Missing",
    "Down",
    "Throws",
    "Late",
    "Ping",
    "Needs prompt",
    "Never",
    "Slow",
    "After",
];

pub const CUSTOMERS_CSV: &[u8] = b"customer,tier\r\nacme,\"gold, plus\"\r\nglobex,silver\r\n";

// ---------------------------------------------------------------- fixture

pub struct Shop {
    pub tmp: TempDir,
    pub home: TempDir,
    /// Working directory of every command (`sendrook-reports/` lands here).
    pub cwd: TempDir,
    pub root: PathBuf,
    pub server: Server,
}

impl Shop {
    /// `sendrook init shop-api`, then the collections and `Staging`.
    pub fn new() -> Shop {
        let tmp = tempfile::tempdir().unwrap();
        let fx = Shop {
            server: shop_server(),
            root: tmp.path().join("shop-api"),
            tmp,
            home: tempfile::tempdir().unwrap(),
            cwd: tempfile::tempdir().unwrap(),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "shop-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        write_shop(&fx.root, &fx.server.base);
        fx
    }

    /// Writes `r` as the request file `rel`.
    pub fn write_request(&self, rel: &str, r: &Request) {
        write_request(&self.root, rel, r);
    }

    pub fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }

    /// A copy of the workspace in another folder (not trusted).
    pub fn untrusted_copy(&self) -> PathBuf {
        let to = self.tmp.path().join("clone");
        copy_tree(&self.root, &to);
        to
    }

    /// Writes `customers.csv` into the temp folder and returns its path.
    pub fn customers_csv(&self) -> String {
        let path = self.tmp.path().join("customers.csv");
        fs::write(&path, CUSTOMERS_CSV).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// The binary (std command) with HOME, XDG / AppData and the data dir in the fixture,
    /// running in `cwd`.
    pub fn std_command(&self) -> StdCommand {
        let home = self.home.path();
        let mut cmd = StdCommand::new(env!("CARGO_BIN_EXE_sendrook"));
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
            .env("SENDROOK_DATA_DIR", self.data_dir())
            .current_dir(self.cwd.path());
        cmd
    }

    pub fn sendrook(&self) -> Command {
        let mut cmd = Command::from_std(self.std_command());
        cmd.timeout(Duration::from_secs(60));
        cmd
    }

    pub fn data_dir(&self) -> PathBuf {
        self.home.path().join("sendrook-data")
    }

    /// Bytes of `settings.json` in the data dir, if any.
    pub fn settings(&self) -> Option<Vec<u8>> {
        fs::read(self.data_dir().join("settings.json")).ok()
    }

    /// `sendrook run <args…> --env Staging`.
    pub fn run(&self, args: &[&str]) -> Output {
        let mut all = args.to_vec();
        all.extend(["--env", "Staging"]);
        self.run_raw(&all)
    }

    /// `sendrook run <args…>`.
    pub fn run_raw(&self, args: &[&str]) -> Output {
        self.sendrook().arg("run").args(args).output().unwrap()
    }

    /// `sendrook send <args…> --env Staging`.
    pub fn send(&self, args: &[&str]) -> Output {
        self.sendrook()
            .arg("send")
            .args(args)
            .args(["--env", "Staging"])
            .output()
            .unwrap()
    }

    /// Runs `sendrook <args…> --env Staging`, sends SIGINT once the server received `/slow`
    /// and returns the output with the time from the signal to the exit.
    #[cfg(unix)]
    pub fn interrupted(&self, args: &[&str]) -> (Output, Duration) {
        let child = self
            .std_command()
            .args(args)
            .args(["--env", "Staging"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        self.server.wait_for("/slow");
        let at = Instant::now();
        let kill = StdCommand::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        let out = child.wait_with_output().unwrap();
        (out, at.elapsed())
    }
}

pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

// ---------------------------------------------------------------- output

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Stdout parsed as one JSON document.
pub fn json_out(out: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(out))
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{}", stdout(out)))
}

/// Stdout lines that report a sent request (they name one of the fixture's requests).
pub fn request_lines(out: &Output) -> Vec<String> {
    stdout(out)
        .lines()
        .filter(|l| !l.starts_with("[test]") && REQUESTS.iter().any(|r| l.contains(r)))
        .map(str::to_string)
        .collect()
}

/// The stdout line that reports request `name`.
pub fn line_of(out: &Output, name: &str) -> Option<String> {
    request_lines(out).into_iter().find(|l| l.contains(name))
}

pub fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

/// Every item of a `sendrook.run/1` document.
pub fn json_items(doc: &serde_json::Value) -> Vec<serde_json::Value> {
    doc["iterations"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|i| i["items"].as_array().unwrap().clone())
        .collect()
}

/// Message `id` of `locales/<lang>/cli.ftl` with its continuation lines.
pub fn ftl_message(lang: &str, id: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("cli.ftl");
    let text = fs::read_to_string(path).unwrap();
    let mut lines = text.lines().skip_while(|l| {
        l.split_once('=')
            .is_none_or(|(k, _)| k.trim() != id || l.starts_with([' ', '\t', '#']))
    });
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("{lang}/cli.ftl lacks {id}"));
    let mut value = first.split_once('=').unwrap().1.trim().to_string();
    for l in lines.take_while(|l| l.starts_with([' ', '\t'])) {
        value.push('\n');
        value.push_str(l.trim());
    }
    value
}

/// `text` with every whitespace run collapsed to one space.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
