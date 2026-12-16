//! `AiService::ai_prepare` and the masked context of a question, over machine E, workspace W
//! and server S.
//!
//! Clause map:
//! - AC-09.a: `context_text` holds none of `s3cret`, `k-query-1`, `k-header-1`, `pw-1`,
//!   the JWT of S, `sk-ant-1`
//! - AC-09.b: `context_text` holds `{{token}}`, `api_key=***`, `X-Api-Key: ***`,
//!   `"password":"***"`
//! - AC-09.c: `masked_count` = occurrences of `***` in `context_text`, ≥ 4 above
//! - AC-09.a: server L (secret echoed in a response header and in the body, a typed
//!   `password`, a JWT and a PEM private key in other fields) → none of them in the
//!   context, each caught by its own masking step; plugin auth field values masked,
//!   `{{…}}` kept
//! - AC-09.d: `GET /uuid` without secrets, `include_body false` → `masked_count 0`
//! - AC-10.a: `include_body false` → `200`, reason, line `Size: <n> bytes` (body bytes
//!   received), response headers, no body string
//! - AC-10.b: 40 960-byte JSON body, `include_body true` → body part ≤ 32 768 bytes plus a
//!   `[truncated]` line
//! - AC-10.c: 1 KiB body → whole, no `[truncated]`
//! - AC-10.d: 2 000-byte PNG → line `[binary body, 2000 bytes]`, no `\x89PNG` byte
//! - AC-11.a: send to a closed port, `include_error true` → the console entry's
//!   `error.code` (`http.…`) and `error.message`
//! - AC-11.b: failing `Status == 201` → `Failed tests:` (name and reason) without
//!   `s3cret`; `GET /fail` → `Response:` with `500`, no `Failed tests:`
//! - AC-11.b: a failing header row whose message holds the secret → masked
//! - AC-11.c: `include_error false` → no `Error:` nor `Failed tests:`; never failed and
//!   every test passing → neither; `request_id None` + `snapshot_id None` → no
//!   `Request:`/`Response:`, prepare Ok
//! - AC-19.b: the `system` of `body_text` (Anthropic) names `sendrook-request`,
//!   `sendrook-assertions`, `sendrook-test`; locale `vi` → `Reply in vi.`
//! - AC-19.c: the user message of `body_text` = `context_text + "\n\nQuestion: " + question`
//! - AC-19.d: question `"   "` → `ai.question_empty`

use sendrook_ai::AI_BODY_LIMIT;
use sendrook_engine::CancellationToken;
use sendrook_model::{
    AiAsk, AiPreview, AiProvider, AssertOp, AssertTarget, Assertion, Auth, ConsoleFilter, Extra,
    Id, ParentRef, PluginAuth, RequestEdit, RequestKind, SendContext,
};
use sendrook_test_support::ai::{EchoServer, FakeFormat, FakeProvider, FakeScript, closed_port};
use serde_json::Value;

use crate::ai_support::{
    ANT_KEY, HEADER_KEY, L_JWT, L_PASSWORD, L_PEM_BODY, Machine, PASSWORD, QUERY_KEY, S_JWT, Shop,
    TOKEN, ask, leaky_server, machine,
};

const QUESTION: &str = "Explain this response";

/// Machine E with W (`Post JSON` pointing at `base`) and Anthropic on, base P, key `sk-ant-1`.
async fn setup(base: &str) -> (Machine, Shop, FakeProvider) {
    let p = FakeProvider::start(FakeScript::default()).await;
    let m = machine().await;
    let shop = m.workspace(base).await;
    m.enable(AiProvider::Anthropic, &p.base_url());
    m.set_key(AiProvider::Anthropic, ANT_KEY).await;
    (m, shop, p)
}

/// Adds `GET {url}` named `name` to collection `Shop`.
async fn add_get(m: &Machine, collection: Id, name: &str, url: &str) -> Id {
    let (id, _) = m
        .engine
        .create_request(
            ParentRef::Collection(collection),
            name,
            None,
            RequestKind::Http,
        )
        .await
        .unwrap();
    m.engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    id
}

async fn prepare(m: &Machine, ask: AiAsk) -> AiPreview {
    m.ai.ai_prepare(&m.engine, ask).await.unwrap()
}

/// `ask` about `id` and snapshot `snapshot` with the given switches.
fn asking(id: Id, snapshot: Option<Id>, include_body: bool, include_error: bool) -> AiAsk {
    AiAsk {
        include_body,
        include_error,
        ..ask(Some(id), snapshot, QUESTION)
    }
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l.trim() == line)
}

fn status_assertion(expected: &str) -> Assertion {
    Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: expected.into(),
        enabled: true,
        extra: Extra::new(),
    }
}

// ---- AC-09.a, AC-09.b, AC-09.c ----

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_context_of_post_json_holds_no_secret() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let view = m.send(shop.post_json).await;
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), true, false),
    )
    .await;
    let text = &preview.context_text;
    for secret in [TOKEN, QUERY_KEY, HEADER_KEY, PASSWORD, S_JWT, ANT_KEY] {
        assert!(!text.contains(secret), "{secret} in context:\n{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_context_of_post_json_keeps_templates_and_masks_values() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let view = m.send(shop.post_json).await;
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), true, false),
    )
    .await;
    let text = &preview.context_text;
    for kept in [
        "{{token}}",
        "api_key=***",
        "X-Api-Key: ***",
        r#""password":"***""#,
    ] {
        assert!(text.contains(kept), "{kept} missing from context:\n{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_masked_count_is_the_number_of_masks_in_the_context() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let view = m.send(shop.post_json).await;
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), true, false),
    )
    .await;
    let masks = preview.context_text.matches("***").count();
    assert_eq!(usize::try_from(preview.masked_count).unwrap(), masks);
    assert!(preview.masked_count >= 4, "{}", preview.context_text);
}

// ---- AC-09.d ----

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_request_without_secrets_masks_nothing() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let uuid = add_get(
        &m,
        shop.collection,
        "Get uuid",
        &format!("{}/uuid", s.url()),
    )
    .await;
    let view = m.send(uuid).await;
    let preview = prepare(&m, asking(uuid, Some(view.snapshot_id), false, false)).await;
    assert_eq!(preview.masked_count, 0, "{}", preview.context_text);
}

// ---- AC-10.a, AC-10.b ----

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_without_body_the_context_has_the_head_but_no_body() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let big = add_get(&m, shop.collection, "Get big", &format!("{}/big", s.url())).await;
    let view = m.send(big).await;
    let preview = prepare(&m, asking(big, Some(view.snapshot_id), false, false)).await;
    let text = &preview.context_text;
    assert!(text.contains("200"), "{text}");
    assert!(text.contains(&view.reason), "{text}");
    let size = format!("Size: {} bytes", view.size.wire);
    assert!(
        has_line(text, &size),
        "{size} missing from context:\n{text}"
    );
    let lower = text.to_ascii_lowercase();
    assert!(lower.contains("content-type"), "{text}");
    assert!(text.contains("application/json"), "{text}");
    assert!(!text.contains("team@example.com"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_a_large_body_is_cut_to_the_limit_with_a_truncated_line() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let big = add_get(&m, shop.collection, "Get big", &format!("{}/big", s.url())).await;
    let view = m.send(big).await;
    let preview = prepare(&m, asking(big, Some(view.snapshot_id), true, false)).await;
    let text = &preview.context_text;
    assert!(has_line(text, "[truncated]"), "{text}");
    // The body part: after the `Body:` label, up to the `[truncated]` marker.
    let cut = text.find("[truncated]").unwrap();
    let start = text[..cut].rfind("Body:").unwrap() + "Body:".len();
    let part = text[start..cut].trim();
    assert!(part.contains("team@example.com"), "{text}");
    assert_eq!(AI_BODY_LIMIT, 32_768);
    assert!(part.len() <= 32_768, "body part of {} bytes", part.len());
}

// ---- AC-10.c ----

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_a_small_body_is_whole_without_truncated() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let small = add_get(
        &m,
        shop.collection,
        "Get small",
        &format!("{}/small", s.url()),
    )
    .await;
    let view = m.send(small).await;
    let body = m.engine.response_bytes("t1", 0, 1 << 20).await.unwrap();
    assert_eq!(body.len(), 1024);
    let preview = prepare(&m, asking(small, Some(view.snapshot_id), true, false)).await;
    let text = &preview.context_text;
    assert!(text.contains(std::str::from_utf8(&body).unwrap()), "{text}");
    assert!(!text.contains("[truncated]"), "{text}");
}

// ---- AC-10.d ----

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_a_binary_body_is_a_line_without_its_bytes() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let png = add_get(&m, shop.collection, "Get png", &format!("{}/png", s.url())).await;
    let view = m.send(png).await;
    let preview = prepare(&m, asking(png, Some(view.snapshot_id), true, false)).await;
    let text = &preview.context_text;
    assert!(has_line(text, "[binary body, 2000 bytes]"), "{text}");
    assert!(
        !text.as_bytes().windows(4).any(|w| w == b"\x89PNG"),
        "{text}"
    );
}

// ---- AC-11.a ----

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_a_failed_send_puts_the_console_error_in_the_context() {
    let (m, shop, _p) = setup(&format!("http://127.0.0.1:{}", closed_port())).await;
    let sent = m
        .engine
        .send_for_tab(
            "t1",
            shop.post_json,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await;
    assert!(sent.is_err(), "{sent:?}");
    let summary = (m.engine.console_list(ConsoleFilter::default()).entries)
        .into_iter()
        .find(|e| e.request_id == shop.post_json)
        .unwrap();
    let error = m.engine.console_get(summary.id).unwrap().error.unwrap();
    assert!(error.code.starts_with("http."), "{}", error.code);
    let preview = prepare(&m, asking(shop.post_json, None, false, true)).await;
    let text = &preview.context_text;
    assert!(text.contains("Error:"), "{text}");
    assert!(text.contains(&error.code), "{text}");
    assert!(text.contains(&error.message), "{text}");
}

// ---- AC-11.b ----

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_a_failed_assertion_is_listed_under_failed_tests() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    m.engine
        .edit_request(
            shop.post_json,
            RequestEdit::Assertions(vec![status_assertion("201")]),
        )
        .await
        .unwrap();
    let view = m.send(shop.post_json).await;
    assert_eq!(view.status, 200);
    let failed = view.tests.iter().find(|t| !t.passed).unwrap();
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), false, true),
    )
    .await;
    let text = &preview.context_text;
    assert!(text.contains("Failed tests:"), "{text}");
    assert!(text.contains(&failed.name), "{text}");
    assert!(text.contains(failed.error.as_deref().unwrap()), "{text}");
    assert!(!text.contains(TOKEN), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_a_500_response_shows_its_status_without_failed_tests() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let fail = add_get(
        &m,
        shop.collection,
        "Get fail",
        &format!("{}/fail", s.url()),
    )
    .await;
    let view = m.send(fail).await;
    assert_eq!(view.status, 500);
    let preview = prepare(&m, asking(fail, Some(view.snapshot_id), false, true)).await;
    let text = &preview.context_text;
    assert!(text.contains("Response:"), "{text}");
    assert!(text.contains("500"), "{text}");
    assert!(text.contains(&view.reason), "{text}");
    assert!(!text.contains("Failed tests:"), "{text}");
}

// ---- AC-11.c ----

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_without_include_error_no_error_nor_failed_tests() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    m.engine
        .edit_request(
            shop.post_json,
            RequestEdit::Assertions(vec![status_assertion("201")]),
        )
        .await
        .unwrap();
    let view = m.send(shop.post_json).await;
    assert!(view.tests.iter().any(|t| !t.passed));
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), false, false),
    )
    .await;
    let text = &preview.context_text;
    assert!(!text.contains("Error:"), "{text}");
    assert!(!text.contains("Failed tests:"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_without_include_error_a_failed_send_adds_no_error() {
    let (m, shop, _p) = setup(&format!("http://127.0.0.1:{}", closed_port())).await;
    let sent = m
        .engine
        .send_for_tab(
            "t1",
            shop.post_json,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await;
    assert!(sent.is_err(), "{sent:?}");
    let preview = prepare(&m, asking(shop.post_json, None, false, false)).await;
    let text = &preview.context_text;
    assert!(!text.contains("Error:"), "{text}");
    assert!(!text.contains("Failed tests:"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_no_error_and_passing_tests_add_neither_section() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    m.engine
        .edit_request(
            shop.post_json,
            RequestEdit::Assertions(vec![status_assertion("200")]),
        )
        .await
        .unwrap();
    let view = m.send(shop.post_json).await;
    assert!(!view.tests.is_empty() && view.tests.iter().all(|t| t.passed));
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), false, true),
    )
    .await;
    let text = &preview.context_text;
    assert!(!text.contains("Error:"), "{text}");
    assert!(!text.contains("Failed tests:"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_no_request_nor_snapshot_gives_no_request_nor_response() {
    let s = EchoServer::start().await;
    let (m, _shop, _p) = setup(&s.url()).await;
    let preview = prepare(&m, ask(None, None, "GET uuid with Accept json")).await;
    let text = &preview.context_text;
    assert!(!text.contains("Request:"), "{text}");
    assert!(!text.contains("Response:"), "{text}");
}

// ---- AC-19.b, AC-19.c ----

/// The `body_text` of an Anthropic preview as JSON.
fn wire_body(preview: &AiPreview) -> Value {
    serde_json::from_str(&preview.body_text).unwrap()
}

/// The content of the last `user` message of an Anthropic body.
fn last_user(body: &Value) -> &str {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|message| message["role"] == "user")
        .unwrap()["content"]
        .as_str()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_system_names_the_fences_and_the_reply_locale() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let view = m.send(shop.post_json).await;
    let preview = prepare(
        &m,
        AiAsk {
            locale: "vi".into(),
            ..asking(shop.post_json, Some(view.snapshot_id), false, false)
        },
    )
    .await;
    let body = wire_body(&preview);
    let system = body["system"].as_str().unwrap();
    for fence in ["sendrook-request", "sendrook-assertions", "sendrook-test"] {
        assert!(
            system.contains(fence),
            "{fence} missing from system:\n{system}"
        );
    }
    assert!(system.contains("Reply in vi."), "{system}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_user_message_is_context_then_question() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let view = m.send(shop.post_json).await;
    let preview = prepare(
        &m,
        asking(shop.post_json, Some(view.snapshot_id), true, false),
    )
    .await;
    let body = wire_body(&preview);
    assert_eq!(
        last_user(&body),
        format!("{}\n\nQuestion: {QUESTION}", preview.context_text)
    );
}

// ---- AC-19.d ----

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_a_blank_question_is_question_empty() {
    let p = FakeProvider::start(FakeScript {
        format: FakeFormat::Ollama,
        ..FakeScript::default()
    })
    .await;
    let m = machine().await;
    m.enable(AiProvider::Ollama, &p.base_url());
    let err =
        m.ai.ai_prepare(&m.engine, ask(None, None, "   "))
            .await
            .unwrap_err();
    assert_eq!(err.code(), "ai.question_empty");
}

// ---- AC-09.a: one fixture per masking step ----

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_secrets_of_server_l_are_masked_in_head_and_body() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let leak = m.leaky_request(&shop, &leaky_server()).await;
    let view = m.send(leak).await;
    let preview = prepare(&m, asking(leak, Some(view.snapshot_id), true, false)).await;
    let text = &preview.context_text;
    for secret in [TOKEN, L_PASSWORD, L_JWT, L_PEM_BODY] {
        assert!(!text.contains(secret), "{secret} in context:\n{text}");
    }
    assert!(has_line(text, "x-echo: ***"), "{text}");
    assert!(text.contains(r#""seen":"***""#), "{text}");
    assert!(text.contains(r#""password":"***""#), "{text}");
    assert!(text.contains(r#""note":"***""#), "{text}");
    assert!(text.contains(r#""cert":"***"#), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_plugin_auth_field_values_are_masked_and_references_kept() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let id = add_get(&m, shop.collection, "Plugin", &format!("{}/uuid", s.url())).await;
    let auth = PluginAuth {
        plugin: "acme".into(),
        auth_type: "hmac".into(),
        fields: [
            ("apiSecret".to_owned(), "plug-secret-1".to_owned()),
            ("region".to_owned(), "{{region}}".to_owned()),
        ]
        .into(),
        extra: Extra::new(),
    };
    m.engine
        .edit_request(id, RequestEdit::Auth(Auth::Plugin(auth)))
        .await
        .unwrap();
    let preview = prepare(&m, asking(id, None, false, false)).await;
    let text = &preview.context_text;
    assert!(!text.contains("plug-secret-1"), "{text}");
    assert!(text.contains(r#""apiSecret":"***""#), "{text}");
    assert!(text.contains("{{region}}"), "{text}");
}

// ---- AC-11.b: secret in a failed test ----

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_a_failed_test_holding_a_secret_is_masked() {
    let s = EchoServer::start().await;
    let (m, shop, _p) = setup(&s.url()).await;
    let leak = m.leaky_request(&shop, &leaky_server()).await;
    let row = Assertion {
        target: AssertTarget::Header {
            name: "X-Echo".into(),
        },
        ..status_assertion("nope")
    };
    m.engine
        .edit_request(leak, RequestEdit::Assertions(vec![row]))
        .await
        .unwrap();
    let view = m.send(leak).await;
    assert!(view.tests.iter().any(|t| !t.passed), "{:?}", view.tests);
    let preview = prepare(&m, asking(leak, Some(view.snapshot_id), false, true)).await;
    let text = &preview.context_text;
    assert!(text.contains("Failed tests:"), "{text}");
    assert!(!text.contains(TOKEN), "{text}");
}
