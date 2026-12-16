//! Machine E and workspace W of the assistant runner tests, over `sendrook_engine::fixture::ai`.

use std::sync::Arc;

use sendrook_engine::{
    AiLimits, CancellationToken, Engine, EngineShared, MemoryStore, SharedOptions,
};
use sendrook_model::{
    AiAsk, AiAuthScheme, AiEndpoint, AiGateway, AiProvider, Auth, BearerAuth, Body, Extra, Id,
    KeyValue, NewItem, ParentRef, RawLang, RequestEdit, RequestKind, ResponseView, SecretScope,
    SendContext, Variable, WorkspaceTemplate,
};
use tempfile::TempDir;

/// Value of the secret `token` of environment `Dev`.
pub const TOKEN: &str = "s3cret";
/// Value of the `api_key` query parameter of `Post JSON`.
pub const QUERY_KEY: &str = "k-query-1";
/// Value of the `X-Api-Key` header of `Post JSON`.
pub const HEADER_KEY: &str = "k-header-1";
/// Value of `password` in the body of `Post JSON`.
pub const PASSWORD: &str = "pw-1";
/// The JWT in the body server S answers `POST /post` with.
pub const S_JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
/// The Anthropic API key of machine E.
pub const ANT_KEY: &str = "sk-ant-1";

/// Machine E: settings at `<tmp>/cfg/settings.json`, an in-memory secret store, short
/// assistant limits and a stream idle timeout of 1 s.
pub struct Machine {
    tmp: TempDir,
    pub engine: Engine,
}

/// Workspace W: collection `Shop` holding request `Post JSON`.
pub struct Shop {
    pub collection: Id,
    pub post_json: Id,
}

/// Machine E with no workspace open.
pub async fn machine() -> Machine {
    let tmp = tempfile::tempdir().unwrap();
    let options = SharedOptions {
        settings_path: Some(tmp.path().join("cfg").join("settings.json")),
        secret_store: Some(Arc::new(MemoryStore::default())),
        ai_limits: AiLimits {
            head_ms: 300,
            total_ms: 3000,
            reply_bytes: 1024,
            preview_ttl_ms: 60_000,
        },
        ..SharedOptions::default()
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.ai.stream_idle_timeout_sec = 1;
    engine
        .set_user_settings_checked(settings, snapshot.revision)
        .unwrap();
    Machine { tmp, engine }
}

/// `{"name":"Sendrook","password":"pw-1"}` as a raw JSON body.
fn post_body() -> Body {
    Body::Raw {
        lang: RawLang::Json,
        text: format!(r#"{{"name":"Sendrook","password":"{PASSWORD}"}}"#),
        extra: Extra::new(),
    }
}

impl Machine {
    /// Turns provider `provider` on with base `base` and models `["m-1"]`; the gateway
    /// also gets scheme Bearer and custom header `X-Tenant: t1`.
    pub fn enable(&self, provider: AiProvider, base: &str) {
        let snapshot = self.engine.user_settings_snapshot();
        let mut settings = snapshot.settings;
        settings.ai.provider = Some(provider);
        let endpoint = AiEndpoint {
            base_url: Some(base.into()),
            models: vec!["m-1".into()],
            ..AiEndpoint::default()
        };
        match provider {
            AiProvider::Gateway => {
                settings.ai.gateway = AiGateway {
                    base_url: base.into(),
                    auth_scheme: AiAuthScheme::Bearer,
                    custom_headers: [("X-Tenant".to_owned(), "t1".to_owned())].into(),
                    models: vec!["m-1".into()],
                    ..AiGateway::default()
                };
            }
            AiProvider::Anthropic => settings.ai.anthropic = endpoint,
            AiProvider::OpenAi => settings.ai.openai = endpoint,
            AiProvider::Ollama => settings.ai.ollama = endpoint,
        }
        self.engine
            .set_user_settings_checked(settings, snapshot.revision)
            .unwrap();
    }

    /// Saves `key` as the API key of `provider` (needs an open workspace).
    pub async fn set_key(&self, provider: AiProvider, key: &str) {
        self.engine
            .secret_set(SecretScope::Ai { provider }, "api_key".into(), key.into())
            .await
            .unwrap();
    }

    /// Creates and opens W at `<tmp>/w` through the engine API: environment `Dev`
    /// (selected) with secret `token = s3cret`, collection `Shop` and request `Post JSON`
    /// = `POST {base}/post?api_key=k-query-1`, header `X-Api-Key: k-header-1`, auth
    /// Bearer `{{token}}`, body `{"name":"Sendrook","password":"pw-1"}`.
    pub async fn workspace(&self, base: &str) -> Shop {
        let e = &self.engine;
        e.create_workspace(&self.tmp.path().join("w"), "Shop", WorkspaceTemplate::Empty)
            .await
            .unwrap();
        let revision = e.environments().await.unwrap().revision;
        let snapshot = e.create_environment("Dev".into(), revision).await.unwrap();
        let mut dev = (snapshot.environments.iter())
            .find(|env| env.name == "Dev")
            .unwrap()
            .clone();
        dev.variables = vec![Variable {
            key: "token".into(),
            value: String::new(),
            enabled: true,
            prompt: false,
            secret: true,
            description: None,
            extra: Extra::new(),
        }];
        let dev_id = dev.id;
        e.save_environment(dev, snapshot.revision).await.unwrap();
        e.secret_set(
            SecretScope::Environment { id: dev_id },
            "token".into(),
            TOKEN.into(),
        )
        .await
        .unwrap();
        e.select_environment(Some(dev_id)).await.unwrap();
        let (collection, _) = e
            .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await
            .unwrap();
        let (post_json, _) = e
            .create_request(
                ParentRef::Collection(collection),
                "Post JSON",
                None,
                RequestKind::Http,
            )
            .await
            .unwrap();
        for edit in [
            RequestEdit::Method("POST".into()),
            RequestEdit::Url(format!("{base}/post?api_key={QUERY_KEY}")),
            RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Extra::new(),
            })),
            RequestEdit::Body(post_body()),
        ] {
            e.edit_request(post_json, edit).await.unwrap();
        }
        e.save_request(post_json).await.unwrap();
        Shop {
            collection,
            post_json,
        }
    }

    /// "Send R": sends `id` for tab `t1` and returns its response (snapshot `V`).
    pub async fn send(&self, id: Id) -> ResponseView {
        self.engine
            .send_for_tab("t1", id, SendContext::default(), CancellationToken::new())
            .await
            .unwrap()
            .unwrap()
    }
}

/// "Ask Q": a question about `request_id` and its response `snapshot_id`, without the
/// body and the error, locale `en`.
pub fn ask(request_id: Option<Id>, snapshot_id: Option<Id>, question: &str) -> AiAsk {
    AiAsk {
        request_id,
        snapshot_id,
        include_body: false,
        include_error: false,
        question: question.into(),
        locale: "en".into(),
    }
}
