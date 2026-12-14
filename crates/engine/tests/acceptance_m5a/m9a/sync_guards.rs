//! AC-19.a–g: a commit is refused when the spec, the preview or the variables moved on;
//! unusable specs are refused at preview; nothing is ever written by itself; group hashes.

use std::time::Duration;

use sendrook_model::KeyValue;
use sendrook_spec::hash::{fnv1a64, group_hash};
use serde_json::{Value, json};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_spec_changed_after_preview_expires_the_commit() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let before = fx.collection_files();
    let plan = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    fx.put(PETS, format!("{PETS_V1}# changed\n").as_bytes());
    let e = fx
        .commit(&plan, default_include(&plan), vec![])
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "spec.sync_expired");
    assert_eq!(fx.collection_files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_newer_preview_expires_the_older_one() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let old = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    let new = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    assert_ne!(old.id, new.id);
    let e = fx
        .commit(&old, default_include(&old), vec![])
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "spec.sync_expired");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_wrong_vars_revision_is_stale() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let plan = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    let wrong = fx.vars().await + 1;
    let e = fx
        .engine
        .spec_sync_commit(plan.id, default_include(&plan), vec![], wrong)
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "vars.stale_revision");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_unusable_specs_are_refused_at_preview() {
    let v32 = PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1);
    let fx = fx(&[
        ("specs/broken.yaml", "openapi: 3.0.3\npaths: [\n"),
        ("specs/old.json", PETS_SWAGGER2),
        ("specs/next.yaml", &v32),
        ("specs/readme.yaml", "title: x\n"),
    ])
    .await;
    let preview = |path: &'static str| fx.engine.spec_sync_preview(path, None);
    let (code, a) = err(preview("specs/broken.yaml").await.unwrap_err());
    assert_eq!(code, "spec.syntax");
    assert_eq!(a.get("line").map(String::as_str), Some("2"));
    assert_eq!(
        err(preview("specs/old.json").await.unwrap_err()),
        (
            "spec.version_unsupported".into(),
            args(&[("version", "2.0")])
        )
    );
    assert_eq!(
        err(preview("specs/next.yaml").await.unwrap_err()),
        (
            "spec.version_unsupported".into(),
            args(&[("version", "3.2.0")])
        )
    );
    assert_eq!(
        err(preview("specs/readme.yaml").await.unwrap_err()).0,
        "spec.not_openapi"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_spec_change_on_disk_never_writes_collections() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.generate().await;
    let before = fx.collection_files();
    fx.put(PETS, PETS_V2.as_bytes());
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(fx.collection_files(), before);
}

#[test]
fn ac19_f_fnv1a64_vectors_and_hex_group_hash() {
    assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
    assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    let re = regex::Regex::new("^[0-9a-f]{16}$").unwrap();
    for v in [json!(null), json!("x"), json!([["a", "", true, null]])] {
        let h = group_hash(&v);
        assert!(re.is_match(&h), "{h}");
    }
}

fn rows(params: &[KeyValue]) -> Value {
    Value::Array(
        params
            .iter()
            .map(|p| json!([p.key, p.value, p.enabled, p.description]))
            .collect(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_g_params_hash_of_list_pets_is_the_golden() {
    assert_eq!(
        group_hash(&json!("a")),
        format!("{:016x}", fnv1a64(b"\"a\""))
    );
    let golden = json!([["limit", "", false, null]]);
    assert_eq!(group_hash(&golden), "203f3cab1f97dd42");
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.generate().await;
    let list = fx.request(fx.id("List pets").await);
    assert_eq!(rows(&list.params), golden);
    assert_eq!(
        openapi(&list.extra)["sync"]["params"],
        json!("203f3cab1f97dd42")
    );
}
