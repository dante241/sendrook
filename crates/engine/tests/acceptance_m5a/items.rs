//! Scripts of a collection or folder written through the engine (AC-20.e).

use std::collections::BTreeMap;

use sendrook_model::Id;

use crate::support::*;

fn request_files(t: &Team) -> BTreeMap<String, Vec<u8>> {
    t.files()
        .into_iter()
        .filter(|(k, _)| k.ends_with(".req.yaml"))
        .collect()
}

#[tokio::test]
async fn ac20_e_set_item_scripts_writes_the_collection_file() {
    let t = team().await;
    let before = t.engine.item_config(t.ids.team).await.unwrap();
    let requests = request_files(&t);
    let scripts = both("next_pre();\nmore();", "next_post();");
    let after = t
        .engine
        .set_item_scripts(t.ids.team, scripts.clone(), before.revision)
        .await
        .unwrap();
    assert_eq!(after.scripts, scripts);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(
        t.engine.item_config(t.ids.team).await.unwrap().scripts,
        scripts
    );
    let file = text(&find_meta_file(t.root(), "_collection.yaml", "Team API"));
    assert!(file.contains("scripts:"), "{file}");
    assert!(
        file.contains("next_pre();") && file.contains("next_post();"),
        "{file}"
    );
    assert_eq!(request_files(&t), requests);

    let stale = t
        .engine
        .set_item_scripts(t.ids.team, pre("stale();"), before.revision)
        .await;
    assert_eq!(err_code(stale), "vars.stale_revision");
    assert!(!text(&find_meta_file(t.root(), "_collection.yaml", "Team API")).contains("stale();"));

    let missing = t
        .engine
        .set_item_scripts(Id::new(), pre("x();"), after.revision)
        .await;
    assert!(
        matches!(missing, Err(sendrook_engine::EngineError::NotFound(_))),
        "{missing:?}"
    );
}
