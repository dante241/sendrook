//! Script writes stay in memory (AC-07.e) and `--trust` for `run` and `send`
//! (AC-15.e–g).

use std::fs;

use super::support::*;

#[test]
fn ac07_e_run_writes_no_workspace_file() {
    let fx = Shop::new();
    let read = |rel: &str| fs::read(fx.root.join(rel)).unwrap_or_default();
    let env = read("environments/staging.env.yaml");
    let collection = read("collections/shop/_collection.yaml");
    let csv = fx.customers_csv();
    let out = fx.run(&[&fx.path(SHOP), "--data", &csv]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(read("environments/staging.env.yaml"), env);
    let local = String::from_utf8(read(".sendrook/local.yaml")).unwrap();
    assert!(!local.contains("last"), "{local}");
    assert_eq!(read("collections/shop/_collection.yaml"), collection);
}

#[test]
fn ac15_e_untrusted_run_skips_scripts() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let out = fx.run(&[&clone.join(SHOP).to_string_lossy()]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        stderr(&out).contains("script.skipped_untrusted"),
        "{}",
        stderr(&out)
    );
    let body = fx.server.on("/echo").pop().expect("no /echo").json();
    assert_eq!(body["json"]["seen"], "0");
}

#[test]
fn ac15_f_trust_flag_runs_scripts_without_saving_trust() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let before = fx.settings();
    let out = fx.run(&[
        &clone.join(SHOP).to_string_lossy(),
        "--trust",
        "--format",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    let has_status = json_items(&doc)
        .iter()
        .flat_map(|i| i["tests"].as_array().unwrap().clone())
        .any(|t| t["name"] == "status 200");
    assert!(has_status, "{doc:#}");
    assert_eq!(fx.settings(), before);
}

#[test]
fn ac15_g_send_trust_flag() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let file = clone.join(GET_CUSTOMER).to_string_lossy().into_owned();
    let out = fx.send(&[&file, "--trust"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        has_line(&stderr(&out), "[test] pass status 200"),
        "{}",
        stderr(&out)
    );

    let out = fx.send(&[&file]);
    let err = stderr(&out);
    assert!(!err.contains("[test]"), "{err}");
    assert!(err.contains("script.skipped_untrusted"), "{err}");
}
