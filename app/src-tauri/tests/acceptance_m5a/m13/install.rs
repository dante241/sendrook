//! Installing the pending update: the artifact is downloaded only on request, its
//! signature checked with the configured key, then handed to the installer (here the
//! `InstallOverride` hook, so nothing restarts).

use sendrook_test_support::update::UpdateKey;

use super::{ARTIFACT, ARTIFACT_LEN, Fx, NEW, artifact, tauri_configs};

#[test]
fn ac05_a_install_hands_the_served_bytes_to_the_installer() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let installs = h.record_installs();
    h.update_check().expect("update_check");
    h.update_install().expect("update_install");
    let got = installs.lock().unwrap();
    assert_eq!(got.len(), 1, "installer called {} times", got.len());
    assert_eq!(got[0].len(), ARTIFACT_LEN);
    assert!(
        got[0] == artifact(),
        "installed bytes differ from the artifact"
    );
    assert_eq!(fx.hits(ARTIFACT), 1, "{:?}", fx.requests());
}

#[test]
fn ac05_c_install_before_any_check_is_not_pending() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let installs = h.record_installs();
    let e = h
        .update_install()
        .expect_err("install with nothing pending");
    assert_eq!(e["code"], "update.not_pending", "{e}");
    assert!(installs.lock().unwrap().is_empty());
    assert_eq!(fx.hits(ARTIFACT), 0);
}

#[test]
fn ac05_d_foreign_signature_is_refused_before_install() {
    let fx = Fx::new();
    let other = UpdateKey::generate();
    fx.release_signed_by(NEW, &other);
    let h = fx.app();
    let installs = h.record_installs();
    h.update_check().expect("update_check");
    let e = h.update_install().expect_err("foreign signature");
    assert_eq!(e["code"], "update.signature_invalid", "{e}");
    assert!(
        installs.lock().unwrap().is_empty(),
        "installer called on a bad signature"
    );
}

#[test]
fn ac05_e_missing_artifact_is_install_failed() {
    let fx = Fx::with_release(NEW);
    fx.server.set(ARTIFACT, 404, b"not found".to_vec());
    let h = fx.app();
    let installs = h.record_installs();
    h.update_check().expect("update_check");
    let e = h.update_install().expect_err("artifact 404");
    assert_eq!(e["code"], "update.install_failed", "{e}");
    let reason = e["detail"]["reason"].as_str().unwrap_or_default();
    assert!(!reason.trim().is_empty(), "no detail.reason: {e}");
    assert!(installs.lock().unwrap().is_empty());
}

#[test]
fn ac05_f_shipped_config_never_allows_plain_http() {
    let configs = tauri_configs();
    assert!(
        configs.iter().any(|(n, _)| n == "tauri.conf.json"),
        "{configs:?}"
    );
    for (name, text) in configs {
        assert!(
            !text.contains("dangerousInsecureTransportProtocol"),
            "{name} allows insecure transport"
        );
    }
}

#[test]
fn ac05_h_install_after_the_launch_check_needs_no_manual_check() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let installs = h.record_installs();
    let events = h.available();
    h.check_on_launch();
    events.wait("update://available", |v| v["version"] == NEW);
    h.update_install()
        .expect("update_install after the launch check");
    let got = installs.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert!(got[0] == artifact());
}
