//! AC-22.a (crate layering with `sendrook-auth`), AC-22.b (banned crypto/HTTP crates,
//! cargo-deny) and AC-22.d (every new code is in `ERROR_CODES`/`WARNING_CODES` with an
//! en + vi key).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};
use serde_json::Value;

use crate::m3b::common::repo_root;

fn cargo() -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(repo_root());
    c
}

fn metadata() -> Value {
    let out = cargo()
        .args(["metadata", "--format-version", "1"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Package name → names of its normal (non-dev, non-build) dependencies.
fn normal_graph() -> BTreeMap<String, BTreeSet<String>> {
    let meta = metadata();
    let names: BTreeMap<&str, &str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let deps = graph
            .entry(names[node["id"].as_str().unwrap()].to_string())
            .or_default();
        for dep in node["deps"].as_array().unwrap() {
            if dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null())
            {
                deps.insert(names[dep["pkg"].as_str().unwrap()].to_string());
            }
        }
    }
    graph
}

fn internal(graph: &BTreeMap<String, BTreeSet<String>>, pkg: &str) -> BTreeSet<String> {
    graph[pkg]
        .iter()
        .filter(|d| d.starts_with("sendrook-"))
        .cloned()
        .collect()
}

fn reachable(graph: &BTreeMap<String, BTreeSet<String>>, from: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![from.to_string()];
    while let Some(p) = todo.pop() {
        for d in graph.get(&p).into_iter().flatten() {
            if seen.insert(d.clone()) {
                todo.push(d.clone());
            }
        }
    }
    seen
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn ac22_a_layering_with_sendrook_auth() {
    let g = normal_graph();
    assert_eq!(internal(&g, "sendrook-auth"), set(&["sendrook-model"]));
    assert_eq!(
        internal(&g, "sendrook-http"),
        set(&["sendrook-model", "sendrook-auth"])
    );
    assert!(internal(&g, "sendrook-engine").contains("sendrook-auth"));
    for pkg in ["sendrook-cli", "sendrook-app"] {
        if let Some(deps) = g.get(pkg) {
            assert!(
                !deps.contains("sendrook-auth"),
                "{pkg} must not depend on sendrook-auth"
            );
        }
    }
    assert!(!reachable(&g, "sendrook-auth").contains("tokio"));

    // The workspace layering test itself encodes the rule.
    let src = fs::read_to_string(repo_root().join("crates/engine/tests/layering.rs")).unwrap();
    assert!(
        src.contains("\"sendrook-auth\""),
        "layering.rs::allowed lacks sendrook-auth"
    );
    assert!(
        src.contains("(\"sendrook-auth\", \"tokio\")"),
        "layering.rs lacks the pure-crate ban (\"sendrook-auth\", \"tokio\")"
    );
}

#[test]
fn ac22_b_banned_crates_absent_and_cargo_deny_green() {
    let g = normal_graph();
    for banned in ["aws-lc-rs", "aws-lc-sys", "openssl-sys", "rsa"] {
        assert!(
            !g.contains_key(banned),
            "{banned} is in the dependency graph"
        );
    }
    for root in [
        "sendrook-auth",
        "sendrook-http",
        "sendrook-engine",
        "sendrook-cli",
    ] {
        assert!(
            !reachable(&g, root).contains("reqwest"),
            "reqwest reachable from {root}"
        );
    }
    let out = cargo()
        .args(["deny", "check", "licenses", "bans"])
        .output()
        .expect("cargo-deny must be installed");
    assert!(
        out.status.success(),
        "cargo deny check licenses bans failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const NEW_CODES: &[&str] = &[
    "secret.store_unavailable",
    "secret.locked",
    "secret.bad_passphrase",
    "secret.backend",
    "secret.not_secret",
    "secret.name_taken",
    "secret.span_invalid",
    "secret.plaintext",
    "vars.secret_unavailable",
    "vars.secret_in_file",
    "auth.header_overridden",
    "auth.oauth2_login_required",
    "auth.oauth2_token_failed",
    "auth.oauth2_state_mismatch",
    "auth.oauth2_timeout",
    "auth.oauth2_callback_unsupported",
    "auth.oauth2_denied",
    "auth.oauth2_expired",
    "auth.flow_unknown",
    "auth.digest_challenge_invalid",
    "auth.jwt_key_invalid",
    "auth.jwt_claims_invalid",
    "auth.sigv4_invalid",
    "auth.oauth1_invalid",
    "cookies.stale_revision",
    "cookies.invalid_file",
    "http.pac",
    "http.proxy_auth",
];

fn ftl_ids(lang: &str) -> BTreeSet<String> {
    let src =
        fs::read_to_string(repo_root().join("locales").join(lang).join("errors.ftl")).unwrap();
    src.lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|l| l.split_once('='))
        .map(|(id, _)| id.trim().to_string())
        .collect()
}

#[test]
fn ac22_d_new_codes_listed_with_en_and_vi_keys() {
    let all: BTreeSet<&str> = ERROR_CODES.iter().chain(WARNING_CODES).copied().collect();
    let missing: Vec<&&str> = NEW_CODES.iter().filter(|c| !all.contains(**c)).collect();
    assert!(
        missing.is_empty(),
        "not in ERROR_CODES/WARNING_CODES: {missing:?}"
    );
    for lang in ["en", "vi"] {
        let ids = ftl_ids(lang);
        let missing: Vec<&&str> = NEW_CODES
            .iter()
            .filter(|c| !ids.contains(&c.replace('.', "-")))
            .collect();
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
}
