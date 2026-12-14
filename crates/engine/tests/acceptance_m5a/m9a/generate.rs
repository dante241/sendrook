//! AC-14.a–h: a new collection generated from `specs/pets.yaml` through
//! `spec_sync_preview(.., None)` + `spec_sync_commit`.

use std::collections::BTreeSet;

use sendrook_model::{Item, Request};
use serde_json::{Value, json};

use super::support::*;

const GROUPS: [&str; 7] = [
    "name",
    "url",
    "params",
    "headers",
    "body",
    "auth",
    "description",
];

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .cloned()
        .collect()
}

fn set(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_generate_preview_adds_three_operations_to_folder_pets() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let plan = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    assert_eq!(plan.spec, PETS);
    assert_eq!(plan.collection, None);
    assert_eq!(plan.collection_name, "Pets API");
    assert_eq!(
        plan.spec_revision,
        fx.engine.spec_read(PETS).await.unwrap().revision
    );
    let added: Vec<(&str, Option<&str>)> = plan
        .added
        .iter()
        .map(|a| (a.key.as_str(), a.folder.as_deref()))
        .collect();
    assert_eq!(
        added,
        [
            ("add:GET /pets", Some("pets")),
            ("add:POST /pets", Some("pets")),
            ("add:GET /pets/{id}", Some("pets")),
        ]
    );
    assert!(plan.updated.is_empty() && plan.conflicts.is_empty());
    assert!(plan.moved.is_empty() && plan.orphaned.is_empty());
    assert_eq!(plan.unchanged, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_commit_writes_the_imported_requests_with_base_url() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    let coll = fx.collection(report.collection);
    assert_eq!(coll.name, "Pets API");
    let base: Vec<(&str, &str)> = coll
        .variables
        .iter()
        .filter(|v| v.key == "baseUrl")
        .map(|v| (v.key.as_str(), v.value.as_str()))
        .collect();
    assert_eq!(base, [("baseUrl", "https://pets.example.test/v1")]);
    let [Item::Folder(folder)] = coll.items.as_slice() else {
        panic!("not one folder: {:?}", coll.items)
    };
    assert_eq!(folder.name, "pets");
    let root = sendrook_import::openapi::decode(PETS_V1.as_bytes()).unwrap();
    let imported = sendrook_import::openapi::from_value(&root).unwrap();
    let want: Vec<Request> = imported.collections[0]
        .items
        .iter()
        .flat_map(|i| match i {
            Item::Folder(f) => f.items.clone(),
            Item::Request(r) => vec![Item::Request(r.clone())],
        })
        .filter_map(|i| match i {
            Item::Request(r) => Some(r),
            Item::Folder(_) => None,
        })
        .collect();
    let got: Vec<Request> = folder
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Request(r) => Some(r.clone()),
            Item::Folder(_) => None,
        })
        .collect();
    assert_eq!(got.len(), 3);
    for (mut g, mut w) in got.into_iter().zip(want) {
        g.id = w.id;
        g.extra.clear();
        w.extra.clear();
        assert_eq!(g, w);
    }
    let get = fx.request(fx.id("Get pet").await);
    assert_eq!(get.url, "{{baseUrl}}/pets/:id");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_links_are_written_on_requests_collection_and_folder() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    for (name, operation) in [
        ("List pets", "GET /pets"),
        ("Create pet", "POST /pets"),
        ("Get pet", "GET /pets/{id}"),
    ] {
        let link = openapi(&fx.request(fx.id(name).await).extra);
        assert_eq!(link["operation"], json!(operation));
        assert_eq!(keys(&link["sync"]), set(&GROUPS), "{name}");
        for (_, h) in link["sync"].as_object().unwrap() {
            assert!(is_hex16(h.as_str().unwrap()), "{h}");
        }
    }
    let link = openapi(&fx.collection(report.collection).extra);
    assert_eq!(link["spec"], json!(PETS));
    assert!(is_hex16(link["spec_hash"].as_str().unwrap()), "{link}");
    assert_eq!(
        keys(&link["sync"]),
        set(&["name", "description", "base_url"])
    );
    let folder = fx.folder(fx.id("pets").await);
    assert_eq!(openapi(&folder.extra), json!({"tag": "pets"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_list_pets_example_is_written() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.generate().await;
    let list = fx.id("List pets").await;
    let examples = fx.engine.example_list(list).await.unwrap();
    assert_eq!(examples.len(), 1, "{examples:?}");
    assert_eq!(examples[0].status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_report_names_the_collection_and_the_created_requests() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    assert_eq!(report.collection, fx.id("Pets API").await);
    let created: BTreeSet<_> = report.created.iter().copied().collect();
    let want: BTreeSet<_> = [
        fx.id("List pets").await,
        fx.id("Create pet").await,
        fx.id("Get pet").await,
    ]
    .into();
    assert_eq!(created, want);
    assert_eq!(report.created.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_second_generate_is_a_second_collection_with_suffix() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let first = fx.generate().await;
    let second = fx.generate().await;
    assert_ne!(first.collection, second.collection);
    let names: Vec<String> = fx
        .model()
        .collections
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names.iter().filter(|n| *n == "Pets API").count(), 2);
    assert!(fx.path("collections/pets-api-2").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_empty_selection_without_relink_is_nothing_selected() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let before = fx.collection_files();
    let plan = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    assert!(!plan.relink);
    let e = fx.commit(&plan, vec![], vec![]).await.unwrap_err();
    assert_eq!(err(e).0, "spec.nothing_selected");
    assert_eq!(fx.collection_files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_h_importer_warnings_come_first() {
    let text = format!(
        "{}components:\n  securitySchemes:\n    oidc:\n      type: openIdConnect\n      openIdConnectUrl: https://id.example.test/.well-known/openid-configuration\n",
        PETS_V1.replacen(
            "      operationId: listPets\n",
            "      operationId: listPets\n      security:\n        - oidc: []\n",
            1
        )
    );
    let fx = fx(&[(PETS, &text)]).await;
    let plan = fx.engine.spec_sync_preview(PETS, None).await.unwrap();
    let codes: Vec<&str> = plan.warnings.iter().map(|w| w.code.as_str()).collect();
    let auth = codes
        .iter()
        .position(|c| *c == "import.auth_unsupported")
        .unwrap_or_else(|| panic!("no import.auth_unsupported: {codes:?}"));
    if let Some(sync) = codes.iter().position(|c| c.starts_with("spec.sync_")) {
        assert!(auth < sync, "{codes:?}");
    }
}
