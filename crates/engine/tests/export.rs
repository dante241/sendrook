//! T13: `export_snippet` — preview resolved with the chosen environment, automatic
//! Content-Type added like the transport does, credentials masked by `export_mask`
//! (typed sensitive header/query values → `***` + `export.credential_masked`; auth tab
//! rows, `{{…}}` references and values already holding `***` kept, no warning), then
//! rendered. Everything talks to 127.0.0.1 only (AR-101).
//!
//! Clauses: AC-08.b (engine half), AC-08.e, AC-11.a, AC-11.b, AC-11.c, AC-11.d,
//! AC-11.e, AC-11.f, AC-11.g, AC-11.h.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::sync::Arc;

use common::*;
use sendrook_model::{
    Auth, AuthPlacement, Body, Diagnostic, EnvironmentSelection, Extra, Id, Item, MultipartPart,
    OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, PartValue, RawLang, Request, Snippet, SnippetLang,
};
use sendrook_storage::MemoryStore;

const MASKED: &str = "export.credential_masked";

// ---------------------------------------------------------------- fixtures

struct W {
    fx: Fx,
    store: Arc<MemoryStore>,
    dev: Id,
    coll: Id,
}

/// One collection "C" (holding `items`) and env "Dev" with `host = api.dev.test` and
/// secret `token` (`s3cr3t` in the injected store), opened.
async fn world(items: Vec<Item>) -> W {
    let env = environment(
        "Dev",
        vec![var("host", "api.dev.test"), secret_var("token")],
    );
    let dev = env.id;
    let coll = collection("C", items);
    let coll_id = coll.id;
    let ws = ws_env(vec![coll], env);
    let store = store();
    put(
        &store,
        &store_key(ws.id, &dev.to_string(), "token"),
        "s3cr3t",
    );
    let fx = open(&ws, opts(&store)).await;
    W {
        fx,
        store,
        dev,
        coll: coll_id,
    }
}

/// World holding the single request `r`.
async fn one(r: &Request) -> W {
    world(vec![Item::Request(r.clone())]).await
}

impl W {
    async fn snippet(&self, id: Id, lang: SnippetLang) -> Snippet {
        self.fx
            .engine
            .export_snippet(id, lang, EnvironmentSelection::Id(self.dev))
            .await
            .unwrap_or_else(|e| panic!("export_snippet: {e:?}"))
    }

    async fn curl(&self, id: Id) -> Snippet {
        self.snippet(id, SnippetLang::Curl).await
    }
}

/// The AC-11 example: `https://{{host}}/me`, typed `Authorization: Bearer abc123`,
/// `X-Key: {{token}}`, query `api_key=zzz`.
fn me() -> Request {
    let mut r = with_headers(
        request("Me", "GET", "https://{{host}}/me"),
        &[("Authorization", "Bearer abc123"), ("X-Key", "{{token}}")],
    );
    r.params = vec![kv("api_key", "zzz")];
    r
}

fn json_post(name: &str) -> Request {
    let mut r = request(name, "POST", "https://{{host}}/j");
    r.body = Body::raw(RawLang::Json, "{\"a\":1}");
    r
}

/// `location` of every `export.credential_masked` warning.
fn masked(warnings: &[Diagnostic]) -> Vec<&str> {
    warnings
        .iter()
        .filter(|w| w.code == MASKED)
        .map(|w| w.args.get("location").map(String::as_str).unwrap_or(""))
        .collect()
}

/// The value of the first POSIX single-quoted argument after `flag` in `text`.
fn shell_arg(text: &str, flag: &str) -> String {
    let at = text
        .find(flag)
        .unwrap_or_else(|| panic!("no {flag} in\n{text}"));
    let mut rest = text[at + flag.len()..]
        .trim_start()
        .strip_prefix('\'')
        .unwrap_or_else(|| panic!("{flag} argument is not single-quoted in\n{text}"));
    let mut out = String::new();
    loop {
        let end = rest.find('\'').expect("unterminated quote");
        out.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix("\\''") {
            Some(r) => {
                out.push('\'');
                rest = r;
            }
            None => return out,
        }
    }
}

fn lower(text: &str) -> String {
    text.to_ascii_lowercase()
}

// ---------------------------------------------------------------- AC-08

/// AC-08.b (engine half): form `[("a&b","1"), ("x y","2")]` → the `--data-raw`
/// payload is encoded and equals the body the local server got when Sendrook sent it.
#[tokio::test]
async fn ac08_b_form_payload_equals_body_server_receives() {
    let srv = serve_ok();
    let mut r = request("Form", "POST", &format!("{}/f", srv.base));
    r.body = Body::form_urlencoded(vec![kv("a&b", "1"), kv("x y", "2")]);
    let w = one(&r).await;

    let text = w.curl(r.id).await.text;
    assert!(text.contains("a%26b=1"), "{text}");
    assert!(text.contains("x%20y=2"), "{text}");
    assert!(!text.contains("a&b="), "{text}");
    let payload = shell_arg(&text, "--data-raw");

    let _ = w.fx.ok(r.id).await;
    assert_eq!(srv.last().body_text(), payload);
}

/// AC-08.e: raw JSON without a user Content-Type → `-H 'Content-Type: application/json'`.
#[tokio::test]
async fn ac08_e_raw_json_gets_automatic_content_type() {
    let r = json_post("Json");
    let w = one(&r).await;
    let text = w.curl(r.id).await.text;
    assert!(
        text.contains("-H 'Content-Type: application/json'"),
        "{text}"
    );
}

/// AC-08.e: the automatic header disabled (`disabled_auto_headers`) → not added.
#[tokio::test]
async fn ac08_e_disabled_automatic_content_type_not_added() {
    let mut r = json_post("JsonOff");
    r.disabled_auto_headers = vec!["Content-Type".into()];
    let w = one(&r).await;
    let text = w.curl(r.id).await.text;
    assert!(!lower(&text).contains("content-type"), "{text}");
}

/// AC-08.e: multipart → no Content-Type added.
#[tokio::test]
async fn ac08_e_multipart_gets_no_content_type() {
    let mut r = request("Multi", "POST", "https://{{host}}/m");
    r.body = Body::multipart(vec![MultipartPart::new(
        "note",
        PartValue::Text {
            value: "hi".into(),
            extra: Default::default(),
        },
    )]);
    let w = one(&r).await;
    let text = w.curl(r.id).await.text;
    assert!(!lower(&text).contains("content-type"), "{text}");
}

/// AC-08.e: the user already set Content-Type → not duplicated, the user's value kept.
#[tokio::test]
async fn ac08_e_user_content_type_not_duplicated() {
    let r = with_headers(
        json_post("JsonUser"),
        &[("Content-Type", "application/vnd.x+json")],
    );
    let w = one(&r).await;
    let text = w.curl(r.id).await.text;
    assert_eq!(lower(&text).matches("content-type").count(), 1, "{text}");
    assert!(text.contains("application/vnd.x+json"), "{text}");
}

// ---------------------------------------------------------------- AC-11

/// AC-11.a: `https://{{host}}/me` with Dev `host = api.dev.test` → `https://api.dev.test/me`.
#[tokio::test]
async fn ac11_a_environment_variable_substituted() {
    let r = me();
    let w = one(&r).await;
    let text = w.curl(r.id).await.text;
    assert!(text.contains("https://api.dev.test/me"), "{text}");
    assert!(!text.contains("{{host}}"), "{text}");
}

/// AC-11.b: secret `token` → `X-Key: {{token}}` kept; the store is never read
/// during export (any language).
#[tokio::test]
async fn ac11_b_secret_kept_and_store_not_read() {
    let r = me();
    let w = one(&r).await;
    let before = w.store.get_calls();
    let s = w.curl(r.id).await;
    assert!(s.text.contains("X-Key: {{token}}"), "{}", s.text);
    for lang in SnippetLang::ALL {
        let _ = w.snippet(r.id, lang).await;
    }
    assert_eq!(w.store.get_calls(), before, "export read the secret store");
}

/// AC-11.c: typed `Authorization: Bearer abc123` → `Authorization: ***` +
/// `export.credential_masked {location: "header Authorization"}`.
#[tokio::test]
async fn ac11_c_typed_authorization_header_masked() {
    let r = me();
    let w = one(&r).await;
    let s = w.curl(r.id).await;
    assert!(s.text.contains("Authorization: ***"), "{}", s.text);
    assert!(!s.text.contains("abc123"), "{}", s.text);
    let header: Vec<_> = masked(&s.warnings)
        .into_iter()
        .filter(|l| *l == "header Authorization")
        .collect();
    assert_eq!(header.len(), 1, "{:?}", s.warnings);
}

/// AC-11.c: query `api_key=zzz` → `api_key=***` +
/// `export.credential_masked {location: "query api_key"}`.
#[tokio::test]
async fn ac11_c_typed_sensitive_query_masked() {
    let r = me();
    let w = one(&r).await;
    let s = w.curl(r.id).await;
    assert!(s.text.contains("api_key=***"), "{}", s.text);
    assert!(!s.text.contains("zzz"), "{}", s.text);
    let query: Vec<_> = masked(&s.warnings)
        .into_iter()
        .filter(|l| *l == "query api_key")
        .collect();
    assert_eq!(query.len(), 1, "{:?}", s.warnings);
}

/// AC-11.c: only the values of the sensitive rows (`Authorization`, `api_key`) are
/// masked; a non-sensitive header or query value is left alone, no warning for it.
#[tokio::test]
async fn ac11_c_non_sensitive_rows_untouched() {
    let mut r = with_headers(
        me(),
        &[
            ("Authorization", "Bearer abc123"),
            ("X-Plain", "plain-keep-3"),
        ],
    );
    r.params = vec![kv("api_key", "zzz"), kv("page", "plain-keep-5")];
    let w = one(&r).await;
    let s = w.curl(r.id).await;
    assert!(!s.text.contains("abc123"), "{}", s.text);
    assert!(!s.text.contains("zzz"), "{}", s.text);
    assert!(s.text.contains("plain-keep-3"), "{}", s.text);
    assert!(s.text.contains("plain-keep-5"), "{}", s.text);
    let locations = masked(&s.warnings);
    assert!(
        locations.contains(&"header Authorization"),
        "{:?}",
        s.warnings
    );
    assert!(locations.contains(&"query api_key"), "{:?}", s.warnings);
    assert!(
        !locations
            .iter()
            .any(|l| l.contains("X-Plain") || l.contains("page")),
        "{:?}",
        s.warnings
    );
}

/// AC-11.d: `Authorization: Bearer {{token}}` kept as written, no warning.
#[tokio::test]
async fn ac11_d_template_reference_kept_without_warning() {
    let mut r = with_headers(
        request("Tpl", "GET", "https://{{host}}/t"),
        &[("Authorization", "Bearer {{token}}")],
    );
    r.params = vec![kv("access_token", "{{token}}")];
    let w = one(&r).await;
    let s = w.curl(r.id).await;
    assert!(
        s.text.contains("Authorization: Bearer {{token}}"),
        "{}",
        s.text
    );
    assert!(s.text.contains("access_token={{token}}"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);
}

/// AC-11.d: auth tab Basic `alice`/`pw` → no `pw` nor base64 of `alice:pw` in any
/// language; cURL shows `***`.
#[tokio::test]
async fn ac11_d_basic_auth_tab_never_leaks() {
    let mut r = request("Basic", "GET", "https://{{host}}/b");
    r.auth = basic("alice", "pw");
    let w = one(&r).await;
    let encoded = b64(b"alice:pw");
    for lang in SnippetLang::ALL {
        let text = w.snippet(r.id, lang).await.text;
        assert!(!text.contains("alice:pw"), "{lang:?}:\n{text}");
        assert!(!text.contains(&encoded), "{lang:?}:\n{text}");
        assert!(
            !text.contains("\"pw\"") && !text.contains("'pw'"),
            "{lang:?}:\n{text}"
        );
    }
    assert!(w.curl(r.id).await.text.contains("***"));
}

/// AC-11.e: the same request through all 12 `SnippetLang` → none contains `abc123`,
/// `zzz` or `s3cr3t`.
#[tokio::test]
async fn ac11_e_no_language_leaks() {
    let r = me();
    let w = one(&r).await;
    for lang in SnippetLang::ALL {
        let text = w.snippet(r.id, lang).await.text;
        for needle in ["abc123", "zzz", "s3cr3t"] {
            assert!(!text.contains(needle), "{lang:?} leaked {needle}:\n{text}");
        }
    }
}

/// AC-11.f: Copy cURL path (`EnvironmentSelection::Active`) masks the typed
/// `Authorization` too (behaviour change vs M3B, D5).
#[tokio::test]
async fn ac11_f_copy_curl_active_masks_typed_authorization() {
    let r = me();
    let w = one(&r).await;
    let s =
        w.fx.engine
            .export_snippet(r.id, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap();
    assert!(s.text.contains("Authorization: ***"), "{}", s.text);
    assert!(!s.text.contains("abc123"), "{}", s.text);
    assert!(
        masked(&s.warnings).contains(&"header Authorization"),
        "{:?}",
        s.warnings
    );
}

/// AC-11.g: `export_snippet(<folder id>, Curl, Active)` → `export.not_a_request`.
#[tokio::test]
async fn ac11_g_folder_is_not_a_request() {
    let fld = folder("Fld", vec![]);
    let id = fld.id;
    let w = world(vec![Item::Folder(fld)]).await;
    assert_eq!(
        err_code(
            w.fx.engine
                .export_snippet(id, SnippetLang::Curl, EnvironmentSelection::Active)
                .await
        ),
        "export.not_a_request"
    );
}

/// AC-11.g: any id that is not a request (here a collection) → `export.not_a_request`.
#[tokio::test]
async fn ac11_g_collection_is_not_a_request() {
    let w = world(vec![]).await;
    let collection = w.coll;
    assert_eq!(
        err_code(
            w.fx.engine
                .export_snippet(collection, SnippetLang::Curl, EnvironmentSelection::Active)
                .await
        ),
        "export.not_a_request"
    );
}

/// AC-11.h: auth tab values (origin `HeaderOriginKind::Auth`) kept as previewed —
/// Basic → `Basic ***`, Bearer → `Bearer ***` — no `export.credential_masked`.
#[tokio::test]
async fn ac11_h_auth_tab_rows_kept_without_warning() {
    let mut b = request("Basic", "GET", "https://{{host}}/b");
    b.auth = basic("alice", "pw");
    let mut t = request("Bearer", "GET", "https://{{host}}/t");
    t.auth = bearer("tok-literal-123");
    let mut k = request("Key", "GET", "https://{{host}}/k");
    k.auth = api_key("X-Api-Key", "key-literal-456", AuthPlacement::Header);
    let w = world(vec![
        Item::Request(b.clone()),
        Item::Request(t.clone()),
        Item::Request(k.clone()),
    ])
    .await;

    let s = w.curl(b.id).await;
    assert!(s.text.contains("Basic ***"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);

    let s = w.curl(t.id).await;
    assert!(s.text.contains("Bearer ***"), "{}", s.text);
    assert!(!s.text.contains("tok-literal-123"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);

    let s = w.curl(k.id).await;
    assert!(!s.text.contains("key-literal-456"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);
}

/// AC-11.h: OAuth2 with a cached token → `Authorization: Bearer ***`, no warning.
#[tokio::test]
async fn ac11_h_oauth2_cached_token_kept_without_warning() {
    let provider = serve(|h| {
        if h.path() == "/token" {
            Reply::json(
                200,
                r#"{"access_token":"at-cached-1","token_type":"Bearer","expires_in":3600}"#,
            )
        } else {
            Reply::new(404, "")
        }
    });
    let target = serve_ok();
    let mut r = request("O", "GET", &format!("{}/api", target.base));
    r.auth = Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: format!("{}/token", provider.base),
        auth_url: None,
        device_url: None,
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    });
    let w = one(&r).await;
    let _ = w.fx.ok(r.id).await;
    assert_eq!(provider.count_path("/token"), 1);

    let s =
        w.fx.engine
            .export_snippet(r.id, SnippetLang::Curl, EnvironmentSelection::Active)
            .await
            .unwrap();
    assert!(s.text.contains("Authorization: Bearer ***"), "{}", s.text);
    assert!(!s.text.contains("at-cached-1"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);
}

/// AC-11.h: typed values already containing `***` are kept verbatim, no warning.
#[tokio::test]
async fn ac11_h_values_already_masked_kept_without_warning() {
    let mut r = with_headers(
        request("Starred", "GET", "https://{{host}}/s"),
        &[
            ("X-Api-Key", "***"),
            ("Authorization", "Bearer ***"),
            ("Cookie", "sid=ab***cd"),
        ],
    );
    r.params = vec![kv("token", "pre***post")];
    let w = one(&r).await;
    let s = w.curl(r.id).await;
    assert!(s.text.contains("X-Api-Key: ***"), "{}", s.text);
    assert!(s.text.contains("Authorization: Bearer ***"), "{}", s.text);
    assert!(s.text.contains("Cookie: sid=ab***cd"), "{}", s.text);
    assert!(s.text.contains("token=pre***post"), "{}", s.text);
    assert!(masked(&s.warnings).is_empty(), "{:?}", s.warnings);
}

// ---------------------------------------------------------------- contract

/// T13 contract: `Snippet.warnings` = masking warnings first, then the renderer's
/// (checked in every language; the order is only observable when both exist).
#[tokio::test]
async fn contract_mask_warnings_precede_renderer_warnings() {
    let r = me();
    let w = one(&r).await;
    for lang in SnippetLang::ALL {
        let s = w.snippet(r.id, lang).await;
        let last_mask = s
            .warnings
            .iter()
            .rposition(|d| d.code == MASKED)
            .unwrap_or_else(|| panic!("{lang:?}: no mask warning: {:?}", s.warnings));
        if let Some(first_other) = s.warnings.iter().position(|d| d.code != MASKED) {
            assert!(last_mask < first_other, "{lang:?}: {:?}", s.warnings);
        }
    }
}

// ---------------------------------------------------------------- GraphQL / realtime

/// Snippets and collection exports of the `Protocols` requests: `Countries` (GraphQL),
/// `Chat stream` (WebSocket), `Live prices` (SSE).
///
/// Clauses: AC-17.b, AC-17.c, AC-17.d (engine half).
mod m7a {
    use super::*;
    use sendrook_engine::EngineError;
    use sendrook_model::{ExportFormat, RealtimeSpec, RequestKind, SendContext};
    use serde_json::{Value, json};

    const QUERY: &str =
        "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n  }\n}";

    struct P {
        fx: Fx,
        local: Id,
        coll: Id,
        countries: Id,
        chat: Id,
        live: Id,
    }

    /// Collection `Protocols` with the three requests aimed at `base`; env `Local` with
    /// `continent = AS`.
    async fn protocols(base: &str) -> P {
        let mut countries = request("Countries", "POST", &format!("{base}/graphql"));
        countries.kind = RequestKind::Graphql;
        countries.body = Body::Graphql {
            query: QUERY.into(),
            variables: "{\"continent\": \"{{continent}}\"}".into(),
            operation_name: Some("Countries".into()),
            extra: Extra::new(),
        };
        let ws_base = base.replacen("http://", "ws://", 1);
        let mut chat = with_headers(
            request("Chat stream", "GET", &format!("{ws_base}/ws/chat?room=ops")),
            &[("Sec-WebSocket-Protocol", "chat.v2"), ("X-Trace", "t1")],
        );
        chat.kind = RequestKind::Websocket;
        chat.realtime = Some(RealtimeSpec::default());
        let mut live = request("Live prices", "GET", &format!("{base}/sse/prices"));
        live.kind = RequestKind::Sse;
        live.realtime = Some(RealtimeSpec::default());

        let env = environment("Local", vec![var("continent", "AS")]);
        let local = env.id;
        let (countries_id, chat_id, live_id) = (countries.id, chat.id, live.id);
        let coll = collection(
            "Protocols",
            vec![
                Item::Request(countries),
                Item::Request(chat),
                Item::Request(live),
            ],
        );
        let coll_id = coll.id;
        let fx = open(&ws_env(vec![coll], env), opts(&store())).await;
        P {
            fx,
            local,
            coll: coll_id,
            countries: countries_id,
            chat: chat_id,
            live: live_id,
        }
    }

    impl P {
        async fn snippet(&self, id: Id, lang: SnippetLang) -> Result<Snippet, EngineError> {
            self.fx
                .engine
                .export_snippet(id, lang, EnvironmentSelection::Id(self.local))
                .await
        }
    }

    /// The Python string literal right after `data=` in `text`, decoded.
    fn python_data(text: &str) -> String {
        let at = text
            .find("data=\"")
            .unwrap_or_else(|| panic!("no data= string in\n{text}"));
        let mut chars = text[at + "data=\"".len()..].chars();
        let mut out = String::new();
        loop {
            match chars.next().expect("unterminated Python string") {
                '"' => return out,
                '\\' => match chars.next().expect("dangling escape") {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
    }

    /// AC-17.b: cURL `Countries` → `-X POST`, `--data-raw` = the wire body (keys
    /// `query`, `variables`, `operationName` in that order, variables resolved), equal to
    /// what the server receives when Sendrook sends it; the Python snippet sends the same body.
    #[tokio::test]
    async fn ac17_b_curl_and_python_post_the_wire_body() {
        let srv = serve_ok();
        let p = protocols(&srv.base).await;

        let curl = p
            .snippet(p.countries, SnippetLang::Curl)
            .await
            .unwrap_or_else(|e| panic!("curl: {e:?}"));
        assert!(curl.text.contains("-X POST"), "{}", curl.text);
        let payload = shell_arg(&curl.text, "--data-raw");
        let (q, v, o) = (
            payload.find("\"query\""),
            payload.find("\"variables\""),
            payload.find("\"operationName\""),
        );
        assert!(
            q.is_some() && q < v && v < o,
            "key order query, variables, operationName: {payload}"
        );
        let doc: Value = serde_json::from_str(&payload)
            .unwrap_or_else(|e| panic!("--data-raw is not JSON ({e}): {payload}"));
        assert_eq!(
            doc,
            json!({
                "query": QUERY,
                "variables": {"continent": "AS"},
                "operationName": "Countries"
            })
        );

        let ctx = SendContext {
            environment: EnvironmentSelection::Id(p.local),
            ..Default::default()
        };
        let _ = p.fx.ok_ctx(p.countries, ctx).await;
        let hit = srv.last();
        assert_eq!(hit.path(), "/graphql");
        assert_eq!(hit.body_text(), payload);

        let python = p
            .snippet(p.countries, SnippetLang::PythonRequests)
            .await
            .unwrap_or_else(|e| panic!("python: {e:?}"));
        assert_eq!(python_data(&python.text), payload, "{}", python.text);
    }

    /// AC-17.c: cURL `Live prices` → a plain `GET` (no `-X`, no body).
    #[tokio::test]
    async fn ac17_c_curl_live_prices_is_plain_get() {
        let p = protocols("http://127.0.0.1:9").await;
        let curl = p
            .snippet(p.live, SnippetLang::Curl)
            .await
            .unwrap_or_else(|e| panic!("curl: {e:?}"));
        assert!(
            curl.text.contains("http://127.0.0.1:9/sse/prices"),
            "{}",
            curl.text
        );
        assert!(!curl.text.contains("-X"), "{}", curl.text);
        assert!(!curl.text.contains("--data"), "{}", curl.text);
    }

    /// AC-17.c: cURL and every snippet language for `Chat stream` →
    /// `export.kind_unsupported {kind: websocket}`.
    #[tokio::test]
    async fn ac17_c_chat_stream_snippet_is_kind_unsupported() {
        let p = protocols("http://127.0.0.1:9").await;
        for lang in SnippetLang::ALL {
            let err = match p.snippet(p.chat, lang).await {
                Ok(s) => panic!("{lang:?}: rendered\n{}", s.text),
                Err(e) => e,
            };
            assert_eq!(err.code(), "export.kind_unsupported", "{lang:?}");
            assert_eq!(
                err.args().get("kind").map(String::as_str),
                Some("websocket"),
                "{lang:?}"
            );
        }
    }

    /// AC-17.d (engine half): exporting collection `Protocols` as Postman, HAR or
    /// OpenAPI leaves out `Chat stream` and `Live prices` with exactly two
    /// `export.kind_skipped` warnings (websocket, sse); `Countries` stays.
    #[tokio::test]
    async fn ac17_d_collection_export_skips_realtime_requests() {
        let p = protocols("http://127.0.0.1:9").await;
        for format in [
            ExportFormat::Postman,
            ExportFormat::Har,
            ExportFormat::Openapi3,
        ] {
            let exported =
                p.fx.engine
                    .export_items(p.coll, format)
                    .await
                    .unwrap_or_else(|e| panic!("{format:?}: {e:?}"));
            let mut kinds: Vec<&str> = with_code(&exported.warnings, "export.kind_skipped")
                .iter()
                .map(|d| d.args.get("kind").map(String::as_str).unwrap_or(""))
                .collect();
            kinds.sort_unstable();
            assert_eq!(
                kinds,
                ["sse", "websocket"],
                "{format:?}: {:?}",
                exported.warnings
            );
            let text = &exported.text;
            assert!(!text.contains("Chat stream"), "{format:?}: {text}");
            assert!(!text.contains("Live prices"), "{format:?}: {text}");
            assert!(!text.contains("/ws/chat"), "{format:?}: {text}");
            assert!(!text.contains("/sse/prices"), "{format:?}: {text}");
            assert!(text.contains("/graphql"), "{format:?}: {text}");
        }
    }
}
