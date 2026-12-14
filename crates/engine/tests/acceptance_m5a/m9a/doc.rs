//! AC-13.a–f: docs preview of `PETS_V1` through `sendrook_spec::doc` and
//! `Engine::spec_doc`.

use sendrook_model::{DocBody, DocOperation, SpecDoc};
use sendrook_spec::SpecError;

use super::support::*;

fn pets() -> SpecDoc {
    sendrook_spec::doc(PETS_V1).unwrap()
}

fn op<'a>(doc: &'a SpecDoc, key: &str) -> &'a DocOperation {
    doc.tags
        .iter()
        .flat_map(|t| &t.operations)
        .find(|o| o.key == key)
        .unwrap_or_else(|| panic!("no {key}: {doc:#?}"))
}

fn code(e: &SpecError) -> (&'static str, std::collections::BTreeMap<String, String>) {
    (e.code(), e.args())
}

#[test]
fn ac13_a_title_version_raw_markdown_and_servers() {
    let doc = pets();
    assert_eq!(doc.title, "Pets API");
    assert_eq!(doc.version, "1.0.0");
    assert_eq!(doc.description, "Pets of the **demo** store.");
    let urls: Vec<&str> = doc.servers.iter().map(|s| s.url.as_str()).collect();
    assert_eq!(urls, ["https://pets.example.test/v1"]);
}

#[test]
fn ac13_b_one_pets_tag_with_three_operations_in_order() {
    let doc = pets();
    assert_eq!(doc.tags.len(), 1, "{doc:#?}");
    let tag = &doc.tags[0];
    assert_eq!(
        (tag.name.as_str(), tag.description.as_str()),
        ("pets", "Pet operations")
    );
    let keys: Vec<&str> = tag.operations.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys, ["GET /pets", "POST /pets", "GET /pets/{id}"]);
}

#[test]
fn ac13_c_list_pets_fields_params_and_pretty_example() {
    let doc = pets();
    let o = op(&doc, "GET /pets");
    assert_eq!((o.method.as_str(), o.path.as_str()), ("GET", "/pets"));
    assert_eq!(
        (o.summary.as_str(), o.operation_id.as_str(), o.line),
        ("List pets", "listPets", 13)
    );
    assert_eq!(o.params.len(), 1);
    let p = &o.params[0];
    assert_eq!(
        (
            p.name.as_str(),
            p.location.as_str(),
            p.required,
            p.schema.as_str()
        ),
        ("limit", "query", false, "integer")
    );
    assert_eq!(o.responses.len(), 1);
    let r = &o.responses[0];
    assert_eq!(
        (r.status.as_str(), r.description.as_str(), r.media.as_str()),
        ("200", "OK", "application/json")
    );
    assert_eq!(
        r.example,
        "[\n  {\n    \"id\": 1,\n    \"name\": \"Rex\"\n  }\n]"
    );
}

#[test]
fn ac13_d_create_pet_body_and_get_pet_path_parameter() {
    let doc = pets();
    assert_eq!(
        op(&doc, "POST /pets").body,
        Some(DocBody {
            media: "application/json".into(),
            example: "{\n  \"name\": \"Rex\"\n}".into(),
        })
    );
    let get = op(&doc, "GET /pets/{id}");
    let id = get.params.iter().find(|p| p.name == "id").unwrap();
    assert_eq!((id.location.as_str(), id.required), ("path", true));
}

#[test]
fn ac13_e_untagged_operation_goes_to_a_last_group_without_name() {
    let text = PETS_V1.replacen(
        "      tags: [pets]\n      operationId: createPet",
        "      operationId: createPet",
        1,
    );
    let doc = sendrook_spec::doc(&text).unwrap();
    let names: Vec<&str> = doc.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["pets", ""]);
    let last: Vec<&str> = doc.tags[1]
        .operations
        .iter()
        .map(|o| o.key.as_str())
        .collect();
    assert_eq!(last, ["POST /pets"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_unusable_texts_are_errors_also_through_the_engine() {
    let v32 = PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1);
    let broken = "openapi: 3.0.3\npaths: [\n";
    let e = sendrook_spec::doc(broken).unwrap_err();
    assert_eq!(e.code(), "spec.syntax");
    assert!(e.args().contains_key("line") && e.args().contains_key("column"));
    assert_eq!(
        code(&sendrook_spec::doc(PETS_SWAGGER2).unwrap_err()),
        ("spec.version_unsupported", args(&[("version", "2.0")]))
    );
    assert_eq!(
        code(&sendrook_spec::doc(&v32).unwrap_err()),
        ("spec.version_unsupported", args(&[("version", "3.2.0")]))
    );
    let fx = fx(&[]).await;
    assert_eq!(fx.engine.spec_doc(PETS_V1.into()).await.unwrap(), pets());
    for text in [broken, PETS_SWAGGER2, v32.as_str()] {
        let want = sendrook_spec::doc(text).unwrap_err();
        let got = fx.engine.spec_doc(text.into()).await.unwrap_err();
        assert_eq!(err(got), (want.code().to_string(), want.args()));
    }
}
