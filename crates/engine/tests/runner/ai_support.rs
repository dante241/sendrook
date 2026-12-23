//! Machine E and workspace W of the assistant runner tests, over `sendrook_test_support::ai`.

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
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
    pub ai: AiService,
}

/// Workspace W: collection `Shop` holding request `Post JSON`.
pub struct Shop {
    pub collection: Id,
    pub post_json: Id,
}

/// Head limit for a send to a closed port. Windows retries a refused connect for about
/// 2 s before failing it, so a shorter limit reports a head timeout there instead of the
/// unreachable endpoint (the default head limit is a minute, far above that).
pub const REFUSAL_HEAD_MS: u64 = 10_000;

/// Machine E with no workspace open.
pub async fn machine() -> Machine {
    machine_with_head(300).await
}

/// Machine E with no workspace open and head limit `head_ms`.
pub async fn machine_with_head(head_ms: u64) -> Machine {
    let tmp = tempfile::tempdir().unwrap();
    let options = SharedOptions {
        settings_path: Some(tmp.path().join("cfg").join("settings.json")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let ai = AiService::new(AiLimits {
        head_ms,
        total_ms: 3000,
        reply_bytes: 1024,
        preview_ttl_ms: 60_000,
    });
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.ai.stream_idle_timeout_sec = 1;
    engine
        .set_user_settings_checked(settings, snapshot.revision)
        .unwrap();
    Machine { tmp, engine, ai }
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
        conversation_id: None,
        agent: false,
    }
}

/// The JWT server L answers with in a field no masking list names.
pub const L_JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIyIn0.bGVha3lzaWdu";
/// The value of `password` in the body of server L.
pub const L_PASSWORD: &str = "pw-leak-2";
/// The body of the PEM private key server L answers with.
pub const L_PEM_BODY: &str = "MIIEvQIBADANBgkqhkiG9w0BAQEF";

/// Server L: answers every request `200` with header `X-Echo: s3cret` and a JSON body
/// echoing `s3cret` in `seen`, [`L_PASSWORD`] in `password`, [`L_JWT`] in `note` and a
/// PEM private key in `cert`; returns its base URL.
pub fn leaky_server() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let body = format!(
        r#"{{"seen":"{TOKEN}","password":"{L_PASSWORD}","note":"{L_JWT}","cert":"-----BEGIN PRIVATE KEY-----\n{L_PEM_BODY}\n-----END PRIVATE KEY-----\n"}}"#
    );
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nx-echo: {TOKEN}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buf[..n]),
                }
            }
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    base
}

impl Machine {
    /// Adds `GET {base}/leak` with auth Bearer `{{token}}` to collection `Shop`.
    pub async fn leaky_request(&self, shop: &Shop, base: &str) -> Id {
        let e = &self.engine;
        let (id, _) = e
            .create_request(
                ParentRef::Collection(shop.collection),
                "Get leak",
                None,
                RequestKind::Http,
            )
            .await
            .unwrap();
        for edit in [
            RequestEdit::Url(format!("{base}/leak")),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Extra::new(),
            })),
        ] {
            e.edit_request(id, edit).await.unwrap();
        }
        id
    }
}
