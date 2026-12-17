//! Clause-named architecture layering checks: what left the engine, who builds the
//! secret stores and the protocol registry, and the dependency edges of the new crates
//! (`cargo metadata` plus scans of production sources).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::{allowed, cargo_metadata, normal_deps, package};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `.rs` files under `dir`, without `tests/` folders, `tests.rs` and `testkit.rs`.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                rs_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_name()
                .is_some_and(|n| n == "tests.rs" || n == "testkit.rs")
        {
            out.push(path);
        }
    }
}

/// `src` without its `#[cfg(test)] mod … { … }` regions.
fn strip_test_regions(src: &str) -> String {
    let attr = Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{").unwrap();
    let mut out = src.to_owned();
    while let Some(m) = attr.find(&out) {
        let mut depth = 0usize;
        let mut end = out.len();
        for (i, b) in out.bytes().enumerate().skip(m.end() - 1) {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.replace_range(m.start()..end, "");
    }
    out
}

/// Production sources under the workspace-relative directories `dirs`, test code removed;
/// paths are workspace-relative.
fn prod_sources(dirs: &[String]) -> Vec<(String, String)> {
    let root = root();
    let mut files = Vec::new();
    for dir in dirs {
        rs_files(&root.join(dir), &mut files);
    }
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let rel = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let src = std::fs::read_to_string(&path).unwrap();
            (rel, strip_test_regions(&src))
        })
        .collect()
}

fn engine_sources() -> Vec<(String, String)> {
    prod_sources(&["crates/engine/src".to_owned()])
}

/// Every production crate source (`crates/*/src` except `test-support`) and the app's.
fn all_prod_sources() -> Vec<(String, String)> {
    let mut dirs = vec!["app/src-tauri/src".to_owned()];
    for entry in std::fs::read_dir(root().join("crates")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != "test-support" {
            dirs.push(format!("crates/{name}/src"));
        }
    }
    prod_sources(&dirs)
}

/// `file:line` of every match of `re` in `sources`.
fn hits(sources: &[(String, String)], re: &Regex) -> Vec<String> {
    let mut out = Vec::new();
    for (path, src) in sources {
        for m in re.find_iter(src) {
            let line = src[..m.start()].lines().count().max(1);
            out.push(format!("{path}:{line}: {}", m.as_str()));
        }
    }
    out
}

/// Names of the packages with a normal dependency matching `keep`.
fn normal_users(
    meta: &serde_json::Value,
    keep: impl Fn(&serde_json::Value) -> bool,
) -> BTreeSet<String> {
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["kind"].is_null() && keep(d))
        })
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

// ---- the engine holds no implementation parts ----

#[test]
fn ac02_a_feature_modules_left_the_engine() {
    let src = root().join("crates/engine/src");
    let mut present = Vec::new();
    for dir in ["fixture", "ai", "mock", "load", "report"] {
        if src.join(dir).is_dir() {
            present.push(format!("crates/engine/src/{dir}/"));
        }
    }
    for file in [
        "fixture", "ai", "mock", "load", "report", "monitor", "schedule", "saved", "data_dir",
    ] {
        if src.join(format!("{file}.rs")).exists() {
            present.push(format!("crates/engine/src/{file}.rs"));
        }
    }
    assert!(present.is_empty(), "still in the engine: {present:?}");
}

#[test]
fn ac02_b_no_fixture_feature_and_test_support_is_dev_only() {
    let meta = cargo_metadata(true);
    let features = package(&meta, "sendrook-engine")["features"]
        .as_object()
        .unwrap();
    assert!(
        !features.contains_key("fixture"),
        "sendrook-engine still has a `fixture` feature"
    );
    let users = normal_users(&meta, |d| d["name"] == "sendrook-test-support");
    assert!(
        users.is_empty(),
        "normal dependency on sendrook-test-support: {users:?}"
    );
}

#[test]
fn ac02_c_engine_has_no_keychain_age_sqlite_cron_or_mqtt_dependency() {
    let meta = cargo_metadata(true);
    let deps = normal_deps(&meta, "sendrook-engine");
    let banned = [
        "keyring-core",
        "apple-native-keyring-store",
        "windows-native-keyring-store",
        "zbus-secret-service-keyring-store",
        "age",
        "rusqlite",
        "croner",
        "rumqttc",
    ];
    let found: Vec<_> = banned.iter().filter(|b| deps.contains(*b)).collect();
    assert!(found.is_empty(), "sendrook-engine depends on {found:?}");
}

#[test]
fn ac02_c_only_mock_test_support_and_mcp_server_run_a_hyper_server() {
    let meta = cargo_metadata(true);
    let users = normal_users(&meta, |d| {
        d["name"] == "hyper"
            && d["features"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f == "server")
    });
    assert_eq!(
        users,
        BTreeSet::from([
            "sendrook-mock".to_owned(),
            "sendrook-test-support".to_owned(),
            "sendrook-mcp-server".to_owned()
        ])
    );
}

#[test]
fn ac02_d_engine_defines_no_store_implementations() {
    let re = Regex::new(
        r"\bstruct\s+(KeyringStore|AgeFileStore|FallbackStore|MemoryStore|UnavailableStore)\b|\btrait\s+(SecretStore|HistoryStore|DataDirFs)\b|\bfn\s+default_store\b",
    )
    .unwrap();
    let found = hits(&engine_sources(), &re);
    assert!(
        found.is_empty(),
        "store implementations in the engine:\n{}",
        found.join("\n")
    );
}

#[test]
fn ac02_d_cookie_runtime_does_no_jar_file_io() {
    let src = strip_test_regions(&read("crates/engine/src/cookies.rs"));
    let sources = [("crates/engine/src/cookies.rs".to_owned(), src)];
    let re = Regex::new(
        r"\bfn\s+(load|save|file)\b|\bcreate_dir_all\b|\bfs::rename\b|\bfs::remove_file\b|\bOpenOptions\b",
    )
    .unwrap();
    let found = hits(&sources, &re);
    assert!(
        found.is_empty(),
        "jar file I/O in cookies.rs:\n{}",
        found.join("\n")
    );
}

#[test]
fn ac02_h_app_and_cli_build_the_secret_stores_the_engine_does_not() {
    for file in ["app/src-tauri/src/lib.rs", "crates/cli/src/main.rs"] {
        let src = read(file);
        assert!(
            src.contains("PlatformSecretStores") || src.contains("stores_for_mode"),
            "{file} does not build the platform secret stores"
        );
    }
    let re = Regex::new(r"PlatformSecretStores|os_store").unwrap();
    let found = hits(&engine_sources(), &re);
    assert!(
        found.is_empty(),
        "engine builds OS stores:\n{}",
        found.join("\n")
    );
}

#[test]
fn ac02_i_shared_options_has_no_default() {
    let lib = read("crates/engine/src/lib.rs");
    assert!(
        !Regex::new(r"impl\s+Default\s+for\s+SharedOptions\b")
            .unwrap()
            .is_match(&lib),
        "impl Default for SharedOptions"
    );
    let derived = Regex::new(
        r"#\[derive\([^)]*\bDefault\b[^)]*\)\]\s*(?:#\[[^\]]*\]\s*|///[^\n]*\n\s*)*pub\s+struct\s+SharedOptions\b",
    )
    .unwrap();
    assert!(!derived.is_match(&lib), "SharedOptions derives Default");
}

#[test]
fn ac02_i_engine_reexports_nothing_of_storage_or_test_support() {
    let re = Regex::new(r"\bpub\s+use\s+(?:::)?sendrook_(?:storage|test_support)\b").unwrap();
    let found = hits(&engine_sources(), &re);
    assert!(
        found.is_empty(),
        "re-exports left in the engine:\n{}",
        found.join("\n")
    );
}

// ---- spawning lives in the process crate ----

#[test]
fn ac03_d_process_is_a_leaf_and_git_only_owns_the_spawner_port() {
    let meta = cargo_metadata(true);
    let process: Vec<_> = normal_deps(&meta, "sendrook-process")
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert!(
        process.is_empty(),
        "sendrook-process depends on {process:?}"
    );
    assert_eq!(
        allowed()["sendrook-git"],
        BTreeSet::from(["sendrook-model"])
    );
    assert!(
        !normal_deps(&meta, "sendrook-git").contains("tokio"),
        "sendrook-git depends on tokio"
    );
    assert!(
        Regex::new(r"\bpub\s+trait\s+GitSpawner\b")
            .unwrap()
            .is_match(&read("crates/git/src/ports.rs")),
        "crates/git/src/ports.rs has no `pub trait GitSpawner`"
    );
}

#[test]
fn ac03_e_platform_not_the_app_depends_on_process() {
    let meta = cargo_metadata(true);
    assert!(
        !normal_deps(&meta, "sendrook-app").contains("sendrook-process"),
        "sendrook-app depends on sendrook-process"
    );
    assert!(
        normal_deps(&meta, "sendrook-platform").contains("sendrook-process"),
        "sendrook-platform does not depend on sendrook-process"
    );
}

// ---- protocols through the registry ----

#[test]
fn ac06_c_proto_mqtt_reaches_only_the_model_and_no_tokio() {
    let meta = cargo_metadata(true);
    let deps = normal_deps(&meta, "sendrook-proto-mqtt");
    let internal: BTreeSet<&str> = deps
        .iter()
        .copied()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    let l3_may_use = BTreeSet::from(["sendrook-model", "sendrook-http", "sendrook-script"]);
    assert!(
        internal.is_subset(&l3_may_use),
        "sendrook-proto-mqtt reaches {internal:?}"
    );
    assert_eq!(internal, BTreeSet::from(["sendrook-model"]));
    assert!(
        !deps.contains("tokio"),
        "sendrook-proto-mqtt depends on tokio directly"
    );
}

#[test]
fn ac06_d_engine_names_no_mqtt_implementation() {
    let re = Regex::new(r"proto_mqtt|MqttState|rumqttc").unwrap();
    let found = hits(&engine_sources(), &re);
    assert!(
        found.is_empty(),
        "MQTT implementation in the engine:\n{}",
        found.join("\n")
    );
    let meta = cargo_metadata(true);
    let deps = normal_deps(&meta, "sendrook-engine");
    assert!(
        !deps.contains("sendrook-proto-mqtt") && !deps.contains("rumqttc"),
        "sendrook-engine [dependencies] holds an MQTT crate"
    );
}

#[test]
fn ac06_e_only_the_platform_registers_mqtt() {
    let protocols = strip_test_regions(&read("crates/platform/src/protocols.rs"));
    let registered = Regex::new(r"register\(\s*(?:Arc::new\(\s*)?(?:\w+::)*MqttProtocol\b")
        .unwrap()
        .find_iter(&protocols)
        .count();
    assert_eq!(registered, 1, "MqttProtocol registrations in protocols.rs");

    let use_protocols =
        Regex::new(r"use\s+sendrook_platform::(?:protocols\b|\{[^}]*\bprotocols\b)").unwrap();
    for file in ["app/src-tauri/src/lib.rs", "crates/cli/src/main.rs"] {
        let src = read(file);
        let full = src.contains("sendrook_platform::protocols::registry()");
        let imported = src.contains("protocols::registry()") && use_protocols.is_match(&src);
        assert!(
            full || imported,
            "{file} does not take the registry from sendrook_platform::protocols::registry()"
        );
    }

    let mentions: Vec<_> = hits(
        &all_prod_sources(),
        &Regex::new("sendrook_proto_mqtt").unwrap(),
    )
    .into_iter()
    .filter(|h| !h.starts_with("crates/platform/"))
    .collect();
    assert!(
        mentions.is_empty(),
        "sendrook_proto_mqtt named outside the platform:\n{}",
        mentions.join("\n")
    );
}
