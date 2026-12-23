//! Shared fixture of the engine side: machine E (settings at `<tmp>/cfg/settings.json`,
//! history in `<tmp>/data`, a memory secret store), server S, and workspaces W (trusted)
//! and U (same shape, not trusted): environment `Dev` (selected, `base = <S>`, secret
//! `token = s3cret`) and `Prod` (`base = http://127.0.0.1:9`), collection `Shop` →
//! folder `Auth` → `Post JSON` and `Echo`, then `Get uuid`, `Big`, `Png`, `Hang`, `Chat`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, NewItem, ParentRef, RawLang, RequestEdit,
    RequestKind, SecretScope, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use tempfile::TempDir;

/// Secret `token` of `Dev`.
pub const SECRET: &str = "s3cret";
/// Typed value of header `X-Api-Key`.
pub const HEADER_KEY: &str = "k-header-1";
/// Typed value of query `api_key`.
pub const QUERY_KEY: &str = "k-query-1";
/// The JWT in the body of `Post JSON` and of the S `/post` answer.
pub const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
/// Body of the PEM private key in the body of `Post JSON`.
pub const PEM_BODY: &str = "MIIBVQ";
/// Body cap of the masked sends.
pub const CAP: usize = 32_768;

pub fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{}: {e} {:?}", e.code(), e.args()))
}

/// The code and args of an error result.
pub fn fail<T: std::fmt::Debug>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("expected an error, got {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// `text` holds none of the three typed or secret values.
pub fn assert_no_secret(text: &str) {
    for s in [SECRET, HEADER_KEY, QUERY_KEY] {
        assert!(!text.contains(s), "{s} in:\n{text}");
    }
}

// ---------------------------------------------------------------- machine E

pub struct Machine {
    _tmp: TempDir,
    pub base: PathBuf,
    pub store: Arc<MemoryStore>,
    shared: Arc<EngineShared>,
}

impl Machine {
    pub fn new() -> Machine {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "data"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let store = Arc::new(MemoryStore::default());
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: Arc::new(sendrook_storage::OneStore(
                Arc::clone(&store) as Arc<dyn SecretStore>
            )),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        Machine {
            _tmp: tmp,
            base,
            store,
            shared: EngineShared::new(options).unwrap(),
        }
    }

    /// A new engine of this machine (no workspace open).
    pub fn engine(&self) -> Engine {
        Engine::with_shared(Arc::clone(&self.shared))
    }

    pub fn settings_file(&self) -> PathBuf {
        self.base.join("cfg/settings.json")
    }
}

// ---------------------------------------------------------------- workspaces

/// A workspace of the `Shop` shape with its engine.
pub struct Shop {
    pub root: PathBuf,
    pub engine: Arc<Engine>,
    pub dev: Id,
    pub prod: Id,
    pub auth: Id,
    pub post_json: Id,
    pub echo: Id,
    pub get_uuid: Id,
    pub big: Id,
    pub png: Id,
    pub hang: Id,
    pub chat: Id,
}

fn var(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

fn credentialed(path: &str, body: String) -> Vec<RequestEdit> {
    vec![
        RequestEdit::Method("POST".into()),
        RequestEdit::Url(format!("{{{{base}}}}{path}?api_key={QUERY_KEY}")),
        RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
        RequestEdit::Auth(Auth::Bearer(BearerAuth {
            token: "{{token}}".into(),
            prefix: None,
            extra: Extra::new(),
        })),
        RequestEdit::Body(Body::Raw {
            lang: RawLang::Json,
            text: body,
            extra: Extra::new(),
        }),
    ]
}

async fn add(e: &Engine, parent: ParentRef, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = must(e.create_item(parent, NewItem::Request, name, None).await);
    for edit in edits {
        must(e.edit_request(id, edit).await);
    }
    must(e.save_request(id).await);
    id
}

async fn env(e: &Engine, name: &str, vars: Vec<Variable>) -> Id {
    let revision = must(e.environments().await).revision;
    let snap = must(e.create_environment(name.into(), revision).await);
    let mut env = (snap.environments.into_iter())
        .find(|v| v.name == name)
        .unwrap();
    env.variables = vars;
    let id = env.id;
    must(e.save_environment(env, snap.revision).await);
    id
}

/// Workspace `<E>/<dir>` of the `Shop` shape; `Hang` targets `hang_port`.
pub async fn shop(m: &Machine, dir: &str, s_url: &str, hang_port: u16, trusted: bool) -> Shop {
    let root = m.base.join(dir);
    let e = m.engine();
    must(
        e.create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
            .await,
    );
    let dev = env(
        &e,
        "Dev",
        vec![var("base", s_url, false), var("token", "", true)],
    )
    .await;
    must(
        e.secret_set(
            SecretScope::Environment { id: dev },
            "token".into(),
            SECRET.into(),
        )
        .await,
    );
    let prod = env(&e, "Prod", vec![var("base", "http://127.0.0.1:9", false)]).await;
    must(e.select_environment(Some(dev)).await);
    let (shop, _) = must(
        e.create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let (auth, _) = must(
        e.create_item(ParentRef::Collection(shop), NewItem::Folder, "Auth", None)
            .await,
    );
    let post_body = format!(
        r#"{{"name":"Sendrook","jwt":"{JWT}","key":"-----BEGIN PRIVATE KEY-----\n{PEM_BODY}\n-----END PRIVATE KEY-----"}}"#
    );
    let in_auth = ParentRef::Folder(auth);
    let post_json = add(&e, in_auth, "Post JSON", credentialed("/post", post_body)).await;
    let echo = add(
        &e,
        in_auth,
        "Echo",
        credentialed("/echo", r#"{"t":"{{token}}"}"#.into()),
    )
    .await;
    let in_shop = ParentRef::Collection(shop);
    let get = |url: String| {
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url(url),
            RequestEdit::Auth(Auth::None),
        ]
    };
    let get_uuid = add(&e, in_shop, "Get uuid", get("{{base}}/uuid".into())).await;
    let big = add(&e, in_shop, "Big", get("{{base}}/big".into())).await;
    let png = add(&e, in_shop, "Png", get("{{base}}/png".into())).await;
    let hang = add(
        &e,
        in_shop,
        "Hang",
        get(format!("http://127.0.0.1:{hang_port}/")),
    )
    .await;
    let (chat, _) = must(
        e.create_request(in_shop, "Chat", None, RequestKind::Websocket)
            .await,
    );
    must(
        e.edit_request(chat, RequestEdit::Url("ws://127.0.0.1:9/".into()))
            .await,
    );
    must(e.save_request(chat).await);
    let decision = match trusted {
        true => TrustDecision::Trust,
        false => TrustDecision::Revoke,
    };
    must(e.set_workspace_trust(decision).await);
    Shop {
        root,
        engine: Arc::new(e),
        dev,
        prod,
        auth,
        post_json,
        echo,
        get_uuid,
        big,
        png,
        hang,
        chat,
    }
}
