//! AC-08.b (engine half: the cURL form payload is the body Sendrook sends), AC-08.e
//! (automatic Content-Type in exports) and AC-11 (`export_snippet` with a chosen
//! environment: variables substituted, secrets kept as `{{name}}`, credentials masked).

use std::sync::Arc;

use sendrook_engine::MemoryStore;
use sendrook_model::{
    Body, Diagnostic, EnvironmentSelection, Id, Item, KeyValue, MultipartPart, PartValue, RawLang,
    SnippetLang, Workspace,
};

use crate::common::*;

const ABC: &str = "abc123";

struct World {
    fx: Fx,
    store: Arc<MemoryStore>,
    srv: Server,
    dev: Id,
    folder: Id,
    me: Id,
    tpl: Id,
    basic: Id,
    bearer_tab: Id,
    starred: Id,
    json: Id,
    json_off: Id,
    json_user: Id,
    multi: Id,
    form: Id,
}

fn json_request(name: &str, url: &str) -> sendrook_model::Request {
    let mut r = request(name, "POST", url);
    r.body = Body::raw(RawLang::Json, "{\"a\":1}");
    r
}

async fn world() -> World {
    let srv = serve_ok();
    let mut me = with_headers(
        request("Me", "GET", "https://{{host}}/me"),
        &[("Authorization", "Bearer abc123"), ("X-Key", "{{token}}")],
    );
    me.params = vec![KeyValue::new("api_key", "zzz")];
    let tpl = with_headers(
        request("Tpl", "GET", "https://{{host}}/t"),
        &[("Authorization", "Bearer {{token}}")],
    );
    let mut basic_r = request("Basic", "GET", "https://{{host}}/b");
    basic_r.auth = basic("alice", "pw");
    let mut bearer_r = request("BearerTab", "GET", "https://{{host}}/bt");
    bearer_r.auth = bearer("tok-literal-123");
    let starred = with_headers(
        request("Starred", "GET", "https://{{host}}/s"),
        &[("X-Api-Key", "***"), ("Authorization", "Bearer ***")],
    );
    let json = json_request("Json", "https://{{host}}/j");
    let mut json_off = json_request("JsonOff", "https://{{host}}/j");
    json_off.disabled_auto_headers = vec!["Content-Type".into()];
    let json_user = with_headers(
        json_request("JsonUser", "https://{{host}}/j"),
        &[("Content-Type", "application/vnd.x+json")],
    );
    let mut multi = request("Multi", "POST", "https://{{host}}/m");
    multi.body = Body::multipart(vec![MultipartPart::new(
        "note",
        PartValue::Text {
            value: "hi".into(),
            extra: Default::default(),
        },
    )]);
    let mut form = request("Form", "POST", &format!("{}/f", srv.base));
    form.body = Body::form_urlencoded(vec![KeyValue::new("a&b", "1"), KeyValue::new("x y", "2")]);

    let ids = [
        me.id,
        tpl.id,
        basic_r.id,
        bearer_r.id,
        starred.id,
        json.id,
        json_off.id,
        json_user.id,
        multi.id,
        form.id,
    ];
    let fld = folder("Fld", vec![]);
    let folder_id = fld.id;
    let items = vec![
        Item::Folder(fld),
        Item::Request(me),
        Item::Request(tpl),
        Item::Request(basic_r),
        Item::Request(bearer_r),
        Item::Request(starred),
        Item::Request(json),
        Item::Request(json_off),
        Item::Request(json_user),
        Item::Request(multi),
        Item::Request(form),
    ];
    let env = environment(
        "Dev",
        vec![var("host", "api.dev.test"), secret_var("token")],
    );
    let dev = env.id;
    let ws: Workspace = ws_env(vec![collection("Api", items)], env);
    let store = store();
    put(
        &store,
        &store_key(ws.id, &dev.to_string(), "token"),
        "s3cr3t",
    );
    let fx = open(&ws, opts(&store)).await;
    World {
        fx,
        store,
        srv,
        dev,
        folder: folder_id,
        me: ids[0],
        tpl: ids[1],
        basic: ids[2],
        bearer_tab: ids[3],
        starred: ids[4],
        json: ids[5],
        json_off: ids[6],
        json_user: ids[7],
        multi: ids[8],
        form: ids[9],
    }
}

impl World {
    async fn snippet(&self, id: Id, lang: SnippetLang) -> sendrook_model::Snippet {
        self.fx
            .engine
            .export_snippet(id, lang, EnvironmentSelection::Id(self.dev))
            .await
            .unwrap_or_else(|e| panic!("export_snippet: {e:?}"))
    }

    async fn curl(&self, id: Id) -> sendrook_model::Snippet {
        self.snippet(id, SnippetLang::Curl).await
    }
}

fn masked<'a>(warnings: &'a [Diagnostic]) -> Vec<&'a str> {
    warnings
        .iter()
        .filter(|w| w.code == "export.credential_masked")
        .map(|w| w.args.get("location").map(String::as_str).unwrap_or(""))
        .collect()
}

#[tokio::test]
async fn ac08_b_form_payload_is_the_body_sendrook_sends() {
    let w = world().await;
    let text = w.curl(w.form).await.text;
    assert!(text.contains("a%26b=1"), "{text}");
    assert!(text.contains("x%20y=2"), "{text}");
    assert!(!text.contains("a&b="), "{text}");
    let payload = shell_arg(&text, "--data-raw");

    let _ = w.fx.ok(w.form).await;
    assert_eq!(w.srv.last().body_text(), payload);
}

#[tokio::test]
async fn ac08_e_automatic_content_type_only_when_transport_adds_it() {
    let w = world().await;
    let json = w.curl(w.json).await.text;
    assert!(
        json.contains("-H 'Content-Type: application/json'"),
        "{json}"
    );

    let off = w.curl(w.json_off).await.text;
    assert!(!off.to_ascii_lowercase().contains("content-type"), "{off}");

    let multi = w.curl(w.multi).await.text;
    assert!(
        !multi.to_ascii_lowercase().contains("content-type"),
        "{multi}"
    );

    let user = w.curl(w.json_user).await.text;
    assert_eq!(
        user.to_ascii_lowercase().matches("content-type").count(),
        1,
        "{user}"
    );
    assert!(user.contains("application/vnd.x+json"), "{user}");
}

#[tokio::test]
async fn ac11_a_environment_variables_substituted() {
    let w = world().await;
    let text = w.curl(w.me).await.text;
    assert!(text.contains("https://api.dev.test/me"), "{text}");
    assert!(!text.contains("{{host}}"), "{text}");
}

#[tokio::test]
async fn ac11_b_secret_variable_kept_and_store_not_read() {
    let w = world().await;
    let gets = w.store.get_calls();
    let text = w.curl(w.me).await.text;
    assert!(text.contains("X-Key: {{token}}"), "{text}");
    for lang in SnippetLang::ALL {
        let _ = w.snippet(w.me, lang).await;
    }
    assert_eq!(w.store.get_calls(), gets, "export read the secret store");
}

#[tokio::test]
async fn ac11_c_typed_credentials_masked_with_location() {
    let w = world().await;
    let s = w.curl(w.me).await;
    assert!(s.text.contains("Authorization: ***"), "{}", s.text);
    assert!(s.text.contains("api_key=***"), "{}", s.text);
    let locations = masked(&s.warnings);
    assert!(
        locations.contains(&"header Authorization"),
        "{:?}",
        s.warnings
    );
    assert!(locations.contains(&"query api_key"), "{:?}", s.warnings);
}

#[tokio::test]
async fn ac11_d_template_value_kept_and_auth_tab_never_leaks() {
    let w = world().await;
    let s = w.curl(w.tpl).await;
    assert!(
        s.text.contains("Authorization: Bearer {{token}}"),
        "{}",
        s.text
    );
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);

    let base64_alice_pw = b64(b"alice:pw");
    for lang in SnippetLang::ALL {
        let s = w.snippet(w.basic, lang).await;
        assert!(
            !s.text.contains("alice:pw") && !s.text.contains(&base64_alice_pw),
            "{}",
            s.text
        );
        assert!(
            !s.text.contains("\"pw\"") && !s.text.contains("'pw'"),
            "{}",
            s.text
        );
    }
    assert!(w.curl(w.basic).await.text.contains("***"));
}

#[tokio::test]
async fn ac11_e_no_language_leaks_typed_or_secret_values() {
    let w = world().await;
    for id in [w.me, w.tpl, w.basic] {
        for lang in SnippetLang::ALL {
            let text = w.snippet(id, lang).await.text;
            for needle in [ABC, "zzz", "s3cr3t"] {
                assert!(!text.contains(needle), "{needle} leaked:\n{text}");
            }
        }
    }
}

#[tokio::test]
async fn ac11_f_copy_curl_path_masks_typed_authorization() {
    let w = world().await;
    let s =
        w.fx.engine
            .export_snippet(w.me, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap();
    assert!(s.text.contains("Authorization: ***"), "{}", s.text);
    assert!(!s.text.contains(ABC), "{}", s.text);
}

#[tokio::test]
async fn ac11_g_folder_is_not_a_request() {
    let w = world().await;
    assert_eq!(
        err_code(
            w.fx.engine
                .export_snippet(w.folder, SnippetLang::Curl, EnvironmentSelection::Active)
                .await
        ),
        "export.not_a_request"
    );
}

#[tokio::test]
async fn ac11_h_auth_generated_and_already_masked_values_not_rewarned() {
    let w = world().await;
    let basic = w.curl(w.basic).await;
    assert!(basic.text.contains("Basic ***"), "{}", basic.text);
    assert!(masked(&basic.warnings).is_empty(), "{:?}", basic.warnings);

    let bearer = w.curl(w.bearer_tab).await;
    assert!(bearer.text.contains("Bearer ***"), "{}", bearer.text);
    assert!(!bearer.text.contains("tok-literal-123"), "{}", bearer.text);
    assert!(masked(&bearer.warnings).is_empty(), "{:?}", bearer.warnings);

    let starred = w.curl(w.starred).await;
    assert!(starred.text.contains("X-Api-Key: ***"), "{}", starred.text);
    assert!(
        starred.text.contains("Authorization: Bearer ***"),
        "{}",
        starred.text
    );
    assert!(
        masked(&starred.warnings).is_empty(),
        "{:?}",
        starred.warnings
    );
}
