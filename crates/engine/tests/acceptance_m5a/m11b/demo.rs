//! The sample plugin `examples/plugins/token-auth.{wat,wasm}`: the committed module is
//! the build of its text, its manifest, and the flow install → approve network → send
//! on workspace W.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-37.a | `ac37_a_sample_module_is_its_text_built` |
//! | AC-37.b | `ac37_b_sample_flow_fetches_a_token_and_hides_it` |

use std::fs;
use std::path::PathBuf;

use sendrook_engine::plugins::embedded_manifest;
use serde_json::{Value, json};

use super::support::*;

fn example(ext: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../examples/plugins/token-auth.{ext}"))
}

#[test]
fn ac37_a_sample_module_is_its_text_built() {
    let wasm = fs::read(example("wasm")).unwrap();
    assert_eq!(wat::parse_file(example("wat")).unwrap(), wasm);
    let bytes = embedded_manifest(&wasm)
        .unwrap()
        .expect("embedded manifest");
    let m: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(m["id"], "token-auth");
    assert_eq!(m["provides"]["auth"][0]["type"], "token");
    let fields = m["provides"]["auth"][0]["fields"].as_array().unwrap();
    assert!(fields.iter().any(|f| f["key"] == "token_url"), "{fields:?}");
    assert_eq!(
        m["permissions"]["network"]["hosts"],
        json!(["localhost", "127.0.0.1"])
    );
}

#[tokio::test]
async fn ac37_b_sample_flow_fetches_a_token_and_hides_it() {
    let w = workspace_w().await;
    let path =
        w.m.input("token-auth.wasm", fs::read(example("wasm")).unwrap());
    let info = must(w.engine().plugin_install(path, false).await);
    must(
        w.engine()
            .plugin_approve(&info.manifest.id, grants(true, false, false))
            .await,
    );
    let token_url = w.s.url("/token");
    w.get_me_auth("token-auth", "token", &[("token_url", token_url.as_str())])
        .await;
    w.send(w.get_me).await;
    let got = w.s.got();
    let paths: Vec<&str> = got.iter().map(|g| g.path.as_str()).collect();
    assert_eq!(paths, ["/token", "/echo"]);
    assert_eq!(got[0].method, "GET");
    assert_eq!(got[1].header("authorization"), Some("Bearer tok-1"));
    // Every entry of the send: its own and the plugin's `/token` request.
    let entries: Vec<_> = (console(w.engine()).into_iter())
        .filter(|e| e.request_id == w.get_me)
        .collect();
    let names: Vec<&str> = entries.iter().map(|e| e.request_name.as_str()).collect();
    assert!(names.contains(&"token-auth: GET 127.0.0.1"), "{names:?}");
    assert!(names.contains(&"Get me"), "{names:?}");
    for e in &entries {
        let json = entry_json(e);
        assert!(!json.contains("tok-1"), "console holds the token: {json}");
    }
    for h in history(w.engine(), w.get_me).await {
        assert!(
            !history_json(&h).contains("tok-1"),
            "history holds the token"
        );
    }
}
