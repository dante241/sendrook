//! Fixtures for the HAR / OpenAPI export suite: the `cv-api` workspace (engine over a temp
//! dir, secret `token` in an injected store, one saved example, fixed ids) and the Postman
//! exports captured from the engine before M4C-T7.

#![allow(dead_code)]

#[path = "../acceptance_m3b/common.rs"]
mod m3b;
pub use m3b::*;

mod doc;
mod patches;
pub use doc::*;
pub use patches::*;

use sendrook_model::{
    Auth, Body, Collection, Diagnostic, DigestAuth, Example, ExampleBody, ExampleResponse,
    ExportFormat, Exported, Extra, Folder, HttpVersion, Id, Item, MultipartPart, PartValue,
    RawLang, Request,
};

/// Body of the `200 OK` example of `List users`.
pub const LIST_BODY: &[u8] = br#"[{"id":1}]"#;
/// Value of the secret `token` in the store.
pub const TOKEN_VALUE: &str = "tok-st0re-77";

/// `(container, text, warnings)` of `export_items(container, Postman)` on `cv-api`, written
/// by the engine as it was before M4C-T7.
pub const POSTMAN_BEFORE: [(&str, &str, &str); 2] = [
    (
        "CV API",
        include_str!("../fixtures/export_m4c/cv-api.postman.json"),
        include_str!("../fixtures/export_m4c/cv-api.postman.warnings.json"),
    ),
    (
        "Auth",
        include_str!("../fixtures/export_m4c/auth.postman.json"),
        include_str!("../fixtures/export_m4c/auth.postman.warnings.json"),
    ),
];

/// `CV API` (variables `baseUrl`, secret `token`; header `X-Api-Key: live-abc123`; Bearer
/// `{{token}}`) → `Users` (header `X-Team: core`: `List users`, `Get user`, `Create user`,
/// `List users (copy)`), `Auth` (`Login` Basic, `Upload` multipart, `Legacy` Digest),
/// `Ping`; plus the example `200 OK` of `List users` (header `Set-Cookie: sid=s3cr3t`).
pub fn cv_api() -> (Collection, Example) {
    let mut list = request("List users", "GET", "{{baseUrl}}/users");
    list.params = vec![kv("page", "1")];
    let mut get = request("Get user", "GET", "{{baseUrl}}/users/:id");
    get.path_params = vec![kv("id", "42")];
    let mut create = request("Create user", "POST", "{{baseUrl}}/users");
    create.body = Body::raw(RawLang::Json, r#"{"name":"Ann"}"#);
    let copy = request("List users (copy)", "GET", "{{baseUrl}}/users");
    let mut users = folder(
        "Users",
        [list, get, create, copy].map(Item::Request).to_vec(),
    );
    users.headers = vec![kv("X-Team", "core")];

    let mut login = request("Login", "POST", "{{baseUrl}}/auth/login");
    login.auth = basic("ann", "hunter2");
    let mut upload = request("Upload", "POST", "{{baseUrl}}/upload");
    upload.body = Body::multipart(vec![
        MultipartPart::new("note", PartValue::text("hi")),
        MultipartPart::new(
            "avatar",
            PartValue::File {
                path: "files/a.png".into(),
                content_type: None,
                extra: Extra::new(),
            },
        ),
    ]);
    let mut legacy = request("Legacy", "GET", "{{baseUrl}}/legacy");
    legacy.auth = Auth::Digest(DigestAuth {
        username: "ann".into(),
        password: "pw-d1gest".into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    });
    let auth = folder("Auth", [login, upload, legacy].map(Item::Request).to_vec());
    let ping = request("Ping", "GET", "https://status.cv.test/ping");

    let mut cv = collection(
        "CV API",
        vec![Item::Folder(users), Item::Folder(auth), Item::Request(ping)],
    );
    cv.variables = vec![var("baseUrl", "http://127.0.0.1:3000"), secret_var("token")];
    cv.headers = vec![kv("X-Api-Key", "live-abc123")];
    cv.auth = bearer("{{token}}");
    let mut next = fixed_ids();
    cv.id = next();
    renumber(&mut cv.items, &mut next);

    let example = Example {
        id: next(),
        request_id: request_mut(&mut cv.items, "List users").id,
        name: "200 OK".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "sid=s3cr3t".into()),
            ],
            body: ExampleBody::File {
                path: "examples/list-users.json".into(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    };
    (cv, example)
}

/// Ids `01J000…1`, `01J000…2`, …: the Postman export carries the container id.
fn fixed_ids() -> impl FnMut() -> Id {
    let mut n = 0u32;
    move || {
        n += 1;
        format!("01J{n:023}").parse().expect("ULID")
    }
}

fn renumber(items: &mut [Item], next: &mut impl FnMut() -> Id) {
    for item in items {
        match item {
            Item::Folder(f) => {
                f.id = next();
                renumber(&mut f.items, next);
            }
            Item::Request(r) => r.id = next(),
        }
    }
}

/// The top-level folder `name` of `c`.
pub fn folder_mut<'a>(c: &'a mut Collection, name: &str) -> &'a mut Folder {
    c.items
        .iter_mut()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name}"))
}

/// The request `name` anywhere under `items`.
pub fn request_mut<'a>(items: &'a mut [Item], name: &str) -> &'a mut Request {
    fn find<'a>(items: &'a mut [Item], name: &str) -> Option<&'a mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Folder(f) => find(&mut f.items, name),
            Item::Request(r) => (r.name == name).then_some(r),
        })
    }
    find(items, name).unwrap_or_else(|| panic!("no request {name}"))
}

/// The opened `cv-api` workspace and the collection it holds.
pub struct Cv {
    pub fx: Fx,
    pub collection: Collection,
}

/// `cv-api` opened, `patch` applied to the collection and its example first.
pub async fn cv_with(patch: impl FnOnce(&mut Collection, &mut Example)) -> Cv {
    let (mut collection, mut example) = cv_api();
    patch(&mut collection, &mut example);
    let store = store();
    let mut ws = workspace(vec![collection.clone()]);
    ws.examples.insert(example.id, example);
    put(
        &store,
        &store_key(ws.id, &collection.id.to_string(), "token"),
        TOKEN_VALUE,
    );
    let fx = open(&ws, opts(&store)).await;
    let saved = sendrook_workspace::open(fx.dir.path()).expect("saved workspace");
    for e in saved.workspace.examples.values() {
        let ExampleBody::File { path } = &e.response.body;
        write_file(&fx.path(path), LIST_BODY);
    }
    write_file(&fx.path("files/a.png"), b"\x89PNG\r\n\x1a\n");
    Cv { fx, collection }
}

pub async fn cv() -> Cv {
    cv_with(|_, _| {}).await
}

impl Cv {
    /// Id of the collection or folder `name`.
    pub fn id(&self, name: &str) -> Id {
        if self.collection.name == name {
            return self.collection.id;
        }
        self.collection
            .items
            .iter()
            .find_map(|i| match i {
                Item::Folder(f) if f.name == name => Some(f.id),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no folder {name}"))
    }

    /// `export_items(<name>, format)`, panicking with the error.
    pub async fn export(&self, name: &str, format: ExportFormat) -> Exported {
        self.fx
            .engine
            .export_items(self.id(name), format)
            .await
            .unwrap_or_else(|e| panic!("export {name} {format:?}: {e:?}"))
    }

    /// The `export.credential_masked` locations of `export_items(<name>, format)`.
    pub async fn masked(&self, name: &str, format: ExportFormat) -> Vec<String> {
        masked_locations(&self.export(name, format).await.warnings)
    }
}

/// The locations of every `export.credential_masked` warning.
pub fn masked_locations(warnings: &[Diagnostic]) -> Vec<String> {
    with_code(warnings, "export.credential_masked")
        .into_iter()
        .map(|w| w.args.get("location").cloned().unwrap_or_default())
        .collect()
}
