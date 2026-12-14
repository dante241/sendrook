//! AC-02.a–d: `extra.openapi` links survive load → save byte for byte, keep format 10,
//! and are dropped from duplicates (other `extra` keys kept).

use sendrook_model::{Extra, Id, Item, NewItem, ParentRef, Workspace};
use serde_json::{Value, json};

use super::support::*;

fn collection_link() -> Value {
    json!({
        "spec": "specs/pets.yaml",
        "spec_hash": "0123456789abcdef",
        "sync": {"name": "1111111111111111", "description": "2222222222222222", "base_url": "3333333333333333"},
    })
}

fn request_link() -> Value {
    json!({
        "operation": "GET /pets/{id}",
        "sync": {
            "name": "1111111111111111", "url": "2222222222222222", "params": "3333333333333333",
            "headers": "4444444444444444", "body": "5555555555555555", "auth": "6666666666666666",
            "description": "7777777777777777",
        },
    })
}

fn set(extra: &mut Extra, link: Value) {
    extra.insert("openapi".into(), link);
    extra.insert("x-team".into(), json!("core"));
}

struct Linked {
    fx: Fx,
    collection: Id,
    folder: Id,
    request: Id,
}

/// Collection `Pets API` › folder `pets` › request `Get pet`, all linked, format 10.
async fn linked() -> Linked {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let e = &fx.engine;
    let (collection, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "Pets API", None)
        .await
        .unwrap();
    let (folder, _) = e
        .create_item(
            ParentRef::Collection(collection),
            NewItem::Folder,
            "pets",
            None,
        )
        .await
        .unwrap();
    let (request, _) = e
        .create_item(ParentRef::Folder(folder), NewItem::Request, "Get pet", None)
        .await
        .unwrap();
    let fx = fx
        .reopen(|ws: &mut Workspace| {
            ws.format_version = 10;
            let c = &mut ws.collections[0];
            set(&mut c.extra, collection_link());
            let Item::Folder(f) = &mut c.items[0] else {
                panic!("no folder")
            };
            set(&mut f.extra, json!({"tag": "pets"}));
            let Item::Request(r) = &mut f.items[0] else {
                panic!("no request")
            };
            set(&mut r.extra, request_link());
        })
        .await;
    Linked {
        fx,
        collection,
        folder,
        request,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_a_links_survive_load_and_save_byte_for_byte() {
    let l = linked().await;
    let before = l.fx.collection_files();
    let ws = l.fx.model();
    assert_eq!(openapi(&ws.collections[0].extra), collection_link());
    assert_eq!(
        openapi(&l.fx.folder(l.folder).extra),
        json!({"tag": "pets"})
    );
    assert_eq!(openapi(&l.fx.request(l.request).extra), request_link());
    let mut opened = sendrook_workspace::open(&l.fx.root).unwrap();
    sendrook_workspace::save(&opened.workspace, &l.fx.root, &mut opened.file_index).unwrap();
    assert_eq!(l.fx.collection_files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_b_saving_a_linked_workspace_keeps_format_10() {
    let l = linked().await;
    assert_eq!(l.fx.model().format_version, 10);
    l.fx.engine.rename_item(l.request, "Pet").await.unwrap();
    let ws = l.fx.model();
    assert_eq!(ws.format_version, 10);
    assert_eq!(openapi(&ws.collections[0].extra), collection_link());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_c_duplicates_drop_the_link_originals_keep_it() {
    let l = linked().await;
    let e = &l.fx.engine;
    let (req_copy, _) = e.duplicate_item(l.request, "Get pet copy").await.unwrap();
    let (folder_copy, _) = e.duplicate_item(l.folder, "pets copy").await.unwrap();
    let (coll_copy, _) = e
        .duplicate_item(l.collection, "Pets API copy")
        .await
        .unwrap();
    let ws = l.fx.model();
    assert_eq!(
        openapi(&find_request(&ws, req_copy).unwrap().extra),
        Value::Null
    );
    let folder = l.fx.folder(folder_copy);
    assert_eq!(openapi(&folder.extra), Value::Null);
    for id in request_ids(&folder.items) {
        assert_eq!(openapi(&find_request(&ws, id).unwrap().extra), Value::Null);
    }
    let coll = l.fx.collection(coll_copy);
    assert_eq!(openapi(&coll.extra), Value::Null);
    for item in &coll.items {
        if let Item::Folder(f) = item {
            assert_eq!(openapi(&f.extra), Value::Null);
        }
    }
    for id in request_ids(&coll.items) {
        assert_eq!(openapi(&find_request(&ws, id).unwrap().extra), Value::Null);
    }
    assert_eq!(
        openapi(&l.fx.collection(l.collection).extra),
        collection_link()
    );
    assert_eq!(
        openapi(&l.fx.folder(l.folder).extra),
        json!({"tag": "pets"})
    );
    assert_eq!(openapi(&l.fx.request(l.request).extra), request_link());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_d_duplicates_keep_other_extra_keys() {
    let l = linked().await;
    let e = &l.fx.engine;
    let (req_copy, _) = e.duplicate_item(l.request, "Get pet copy").await.unwrap();
    let (coll_copy, _) = e
        .duplicate_item(l.collection, "Pets API copy")
        .await
        .unwrap();
    assert_eq!(
        l.fx.request(req_copy).extra.get("x-team"),
        Some(&json!("core"))
    );
    let coll = l.fx.collection(coll_copy);
    assert_eq!(coll.extra.get("x-team"), Some(&json!("core")));
    let Item::Folder(f) = &coll.items[0] else {
        panic!("no folder copy")
    };
    assert_eq!(f.extra.get("x-team"), Some(&json!("core")));
}
