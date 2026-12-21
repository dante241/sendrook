//! The manual check (`update_check`): ignores the switch, the daily mark and the
//! skipped version; its coded errors with en + vi texts; the command surface; an app
//! without updater configuration.

use std::fs;

use serde_json::{Value, json};

use super::{AppFx, Fx, LATEST, NEW, NOTES, err, now_ms, ok, read};
use crate::support::{commands_in_source, crate_dir, permissions};

const COMMANDS: [&str; 3] = ["update_check", "update_install", "update_pending"];
const CODES: [&str; 4] = [
    "update.check_failed",
    "update.not_pending",
    "update.install_failed",
    "update.signature_invalid",
];

#[test]
fn ac04_a_manual_check_ignores_switch_and_mark() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    h.turn_off_checks();
    fx.set_mark(now_ms() - 60_000);
    let info = h.update_check().expect("update_check");
    assert_eq!(fx.hits(LATEST), 1, "{:?}", fx.requests());
    assert_eq!(info["version"], NEW, "{info}");
    assert_eq!(info["current_version"], h.current_version(), "{info}");
    assert_eq!(info["notes"], NOTES, "{info}");
    assert!(info.get("date").is_some(), "{info}");
    assert!(
        info["date"].is_string(),
        "latest.json has a pub_date: {info}"
    );
}

#[test]
fn ac04_a_manual_check_does_not_write_the_mark() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    h.update_check().expect("update_check");
    assert!(fx.mark().is_none(), "manual check wrote the daily mark");
}

#[test]
fn ac04_b_up_to_date_is_null() {
    let fx = Fx::new();
    let h = fx.app();
    fx.release(&h.current_version());
    let info = h.update_check().expect("update_check");
    assert!(info.is_null(), "{info}");
    assert_eq!(fx.hits(LATEST), 1);
}

#[test]
fn ac04_c_manual_check_offers_the_skipped_version() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    h.skip(NEW);
    let info = h.update_check().expect("update_check");
    assert_eq!(info["version"], NEW, "{info}");
}

fn assert_check_failed(e: &Value) {
    assert_eq!(e["code"], "update.check_failed", "{e}");
    let reason = e["detail"]["reason"].as_str().unwrap_or_default();
    assert!(!reason.trim().is_empty(), "no detail.reason: {e}");
}

#[test]
fn ac04_d_server_down_is_check_failed() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let fx = Fx::new();
    let mut cfg = fx.updater_config();
    cfg["endpoints"] = json!([format!("http://127.0.0.1:{port}/{LATEST}")]);
    let data = tempfile::tempdir().unwrap();
    let h = AppFx::build(data.path(), Some(cfg));
    assert_check_failed(&h.update_check().expect_err("closed port"));
}

#[test]
fn ac04_d_broken_latest_json_is_check_failed() {
    let fx = Fx::new();
    fx.server.set(LATEST, 200, br#"{"oops":1}"#.to_vec());
    let h = fx.app();
    assert_check_failed(&h.update_check().expect_err("broken latest.json"));
}

/// `key = value` lines of `locales/<lang>/errors.ftl`.
fn ftl_value(lang: &str, key: &str) -> Option<String> {
    let text = fs::read_to_string(crate_dir().join(format!("../../locales/{lang}/errors.ftl")))
        .unwrap_or_else(|e| panic!("locales/{lang}/errors.ftl: {e}"));
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

#[test]
fn ac04_e_codes_registered_and_translated() {
    for code in CODES {
        assert!(
            sendrook_engine::ERROR_CODES.contains(&code),
            "ERROR_CODES lacks {code}"
        );
        let key = code.replacen('.', "-", 1);
        for lang in ["en", "vi"] {
            let v = ftl_value(lang, &key).unwrap_or_else(|| panic!("{lang} lacks {key}"));
            assert!(!v.is_empty(), "{lang} {key} is empty");
            assert!(!v.contains('\u{2014}'), "{lang} {key} has an em dash: {v}");
            if matches!(code, "update.check_failed" | "update.install_failed") {
                assert!(
                    v.contains("{ $reason }"),
                    "{lang} {key} lacks {{ $reason }}: {v}"
                );
            }
        }
    }
    let en = ftl_value("en", "update-check_failed").unwrap();
    let vi = ftl_value("vi", "update-check_failed").unwrap();
    assert_ne!(en, vi, "vi text of update-check_failed is the en text");
}

#[test]
fn ac04_f_commands_registered_bound_permitted_thin() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let bindings = read("../ui/src/lib/bindings.ts");
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let perms = permissions();
    let found = commands_in_source();
    for cmd in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&allow), "default.json lacks {allow}");
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    assert!(
        contract.contains("M13_COMMANDS"),
        "contract.rs lacks M13_COMMANDS"
    );
}

#[test]
fn ac04_f_capabilities_main_only_and_no_updater_permission() {
    let default: Value = serde_json::from_str(&read("capabilities/default.json")).unwrap();
    assert_eq!(default["windows"], json!(["main", "workspace-*"]));
    assert_eq!(permissions().len(), 202, "default.json permission count");
    for entry in fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("\"updater:"),
            "{} grants an updater: permission",
            path.display()
        );
        if path.file_name().is_some_and(|n| n == "settings.json") {
            for cmd in COMMANDS {
                let allow = format!("allow-{}", cmd.replace('_', "-"));
                assert!(!text.contains(&allow), "settings.json grants {allow}");
            }
        }
    }
}

#[test]
fn ac04_f_permission_pins_follow_the_new_count() {
    for rel in [
        "tests/contract.rs",
        "tests/bindings.rs",
        "tests/acceptance_m5a/m8b/ipc.rs",
        "tests/acceptance_m5a/m9b/ipc.rs",
    ] {
        let text = read(rel);
        assert!(text.contains("202"), "{rel} does not pin 202 permissions");
    }
}

#[test]
fn ac04_g_app_without_updater_config_answers_coded() {
    let data = tempfile::tempdir().unwrap();
    let h = AppFx::build(data.path(), None);
    let e = err(&h.main, "update_check", json!({}));
    assert_eq!(e["code"], "update.check_failed", "{e}");
    let e = h.update_install().expect_err("install without updater");
    assert_eq!(e["code"], "update.check_failed", "{e}");
    assert!(ok(&h.main, "update_pending", json!({})).is_null());
}
