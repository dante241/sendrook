//! Scripts of a collection or folder written through the engine with the same
//! revision check as the rest of the item config.
//! Clause map: AC-20.e `ac_20_e_*`.

#[path = "trust_support/mod.rs"]
mod trust_support;

use std::fs;

use sendrook_engine::EngineError;
use sendrook_model::{Id, Item};
use trust_support::*;

#[tokio::test]
async fn ac_20_e_set_item_scripts_writes_collection_file() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = scripted("team-api");
    let col = ws.collections[0].id;
    let Item::Request(me) = &ws.collections[0].items[2] else {
        panic!("expected request Me");
    };
    let me = me.id;
    let dir = save(&tmp.path().join("team-api"), &ws);
    let e = engine(&tmp.path().join("settings.yaml"));
    e.open_workspace(&dir).await.unwrap();
    let index = sendrook_workspace::open(&dir).unwrap().file_index;
    let col_file = dir.join(index.path(col).unwrap());
    let me_file = dir.join(index.path(me).unwrap());
    let me_bytes = fs::read(&me_file).unwrap();

    let rev = e.item_config(col).await.unwrap().revision;
    let new = scripts("pm.collectionVariables.set(\"calls\", \"1\");\nnext();", "");
    let cfg = e.set_item_scripts(col, new.clone(), rev).await.unwrap();
    assert_eq!(cfg.scripts, new);
    assert_eq!(cfg.revision, rev + 1);
    assert_eq!(e.item_config(col).await.unwrap().scripts, new);
    let text = fs::read_to_string(&col_file).unwrap();
    assert!(text.contains("scripts:"), "{text}");
    assert!(
        text.contains("pm.collectionVariables.set(\"calls\", \"1\");"),
        "{text}"
    );
    assert!(text.contains("next();"), "{text}");
    assert_eq!(
        fs::read(&me_file).unwrap(),
        me_bytes,
        "request file changed"
    );

    let before = fs::read(&col_file).unwrap();
    let err = e
        .set_item_scripts(col, scripts("stale();", ""), rev)
        .await
        .unwrap_err();
    assert_eq!(err.code(), "vars.stale_revision");
    assert_eq!(
        fs::read(&col_file).unwrap(),
        before,
        "stale write reached disk"
    );

    let missing = Id::new();
    let rev = e.item_config(col).await.unwrap().revision;
    let err = e
        .set_item_scripts(missing, scripts("x();", ""), rev)
        .await
        .unwrap_err();
    assert!(
        matches!(err, EngineError::NotFound(id) if id == missing),
        "{err:?}"
    );
}
