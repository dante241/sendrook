//! The check calls only the release URL and sends nothing about the user.

use serde_json::Value;

use super::{ARTIFACT, Fx, LATEST, NEW, RELEASE_URL, json_file};

const HEADERS: [&str; 5] = [
    "host",
    "user-agent",
    "accept",
    "accept-encoding",
    "connection",
];

#[test]
fn ac03_a_shipped_endpoint_is_only_the_release_file() {
    let conf = json_file("tauri.conf.json");
    assert_eq!(
        conf["plugins"]["updater"]["endpoints"],
        serde_json::json!([RELEASE_URL]),
        "{}",
        conf["plugins"]
    );
    if let Ok(text) =
        std::fs::read_to_string(crate::support::crate_dir().join("tauri.macos.conf.json"))
    {
        let mac: Value = serde_json::from_str(&text).unwrap();
        assert!(
            mac["plugins"]["updater"].is_null(),
            "macOS overlay overrides the updater: {}",
            mac["plugins"]
        );
    }
}

fn checked() -> Fx {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let info = h.update_check().expect("update_check");
    assert_eq!(info["version"], NEW, "{info}");
    fx
}

#[test]
fn ac03_b_request_is_a_bare_get_of_the_configured_path() {
    let fx = checked();
    let reqs = fx.requests();
    assert_eq!(reqs.len(), 1, "{reqs:?}");
    let r = &reqs[0];
    assert_eq!(r.method, "GET");
    assert_eq!(r.path.trim_start_matches('/'), LATEST, "{r:?}");
    assert!(r.query.as_deref().unwrap_or("").is_empty(), "{r:?}");
    assert_eq!(r.body_len, 0, "{r:?}");
}

#[test]
fn ac03_c_only_plain_transport_headers() {
    let fx = checked();
    for r in fx.requests() {
        for (name, _) in &r.headers {
            let lower = name.to_ascii_lowercase();
            assert!(
                HEADERS.contains(&lower.as_str()),
                "header {name} sent: {r:?}"
            );
        }
    }
}

#[test]
fn ac03_d_check_never_downloads_the_artifact() {
    let fx = checked();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(fx.hits(ARTIFACT), 0, "{:?}", fx.requests());
}
