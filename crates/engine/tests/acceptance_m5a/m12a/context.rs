//! The masked context of a question: secrets never leave (context, body P receives,
//! anything but the key header), body included only on request and cut at 32 KiB,
//! binary bodies named, errors and failed tests only with `include_error`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-09.a–c, e | `ac09_a_b_c_e_secrets_are_masked_in_context_and_on_the_wire` |
//! | AC-09.d | `ac09_d_request_without_secrets_masks_nothing` |
//! | AC-10.a | `ac10_a_without_body_no_body_byte` |
//! | AC-10.b | `ac10_b_large_body_is_cut` |
//! | AC-10.c | `ac10_c_small_body_is_whole` |
//! | AC-10.d | `ac10_d_binary_body_is_named` |
//! | AC-11.a | `ac11_a_send_error_is_in_context` |
//! | AC-11.b | `ac11_b_failed_tests_and_error_status` |
//! | AC-11.c | `ac11_c_no_error_sections_unless_asked_and_present` |

use sendrook_engine::fixture::ai::closed_port;
use sendrook_model::{
    AiAsk, AiPreview, AiProvider, AssertOp, AssertTarget, Assertion, Auth, ConsoleFilter, Id,
    RequestEdit,
};

use super::support::{ANT_KEY, JWT, SECRET, W, ask, header, must, only, ready, workspace_w};

const LEAKS: [&str; 6] = [SECRET, "k-query-1", "k-header-1", "pw-1", JWT, ANT_KEY];

/// "Ask" about request `id` and its response `snapshot`.
fn about(id: Id, snapshot: Option<Id>, body: bool, error: bool) -> AiAsk {
    AiAsk {
        include_body: body,
        include_error: error,
        ..ask(Some(id), snapshot, "What happened?")
    }
}

/// W with Anthropic on at an unused loopback base (prepare only).
async fn w_on() -> W {
    let w = workspace_w().await;
    w.ready(AiProvider::Anthropic, "http://127.0.0.1:9").await;
    w
}

/// The context of a question about `id` after sending it.
async fn sent_context(w: &W, id: Id, body: bool, error: bool) -> AiPreview {
    let v = w.send(id).await;
    must(w.prepare(about(id, Some(v.snapshot_id), body, error)).await)
}

/// The text of section `Body:` up to `[truncated]` (or the end).
fn body_section(context: &str) -> &str {
    let at = context
        .find("Body:")
        .unwrap_or_else(|| panic!("no Body: in {context}"));
    // The body text alone: without the line break after the label and the one before `[truncated]`.
    let rest = &context[at + "Body:".len()..];
    let rest = rest.strip_prefix('\n').unwrap_or(rest);
    match rest.split_once("[truncated]") {
        Some((body, _)) => body.strip_suffix('\n').unwrap_or(body),
        None => rest,
    }
}

// ---------------------------------------------------------------- AC-09

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_b_c_e_secrets_are_masked_in_context_and_on_the_wire() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let preview = sent_context(&w, w.post_json, true, false).await;
    let ctx = &preview.context_text;
    for leak in LEAKS {
        assert!(!ctx.contains(leak), "context holds {leak}: {ctx}");
    }
    for kept in [
        "{{token}}",
        "api_key=***",
        "X-Api-Key: ***",
        r#""password":"***""#,
    ] {
        assert!(ctx.contains(kept), "context lacks {kept}: {ctx}");
    }
    let stars = ctx.matches("***").count() as u32;
    assert_eq!(preview.masked_count, stars);
    assert!(preview.masked_count >= 4, "{}", preview.masked_count);

    let (r, _) = w.send_preview(&preview.preview_id).await;
    must(r);
    let got = only(&p);
    let body = String::from_utf8_lossy(&got.body).into_owned();
    for leak in LEAKS {
        assert!(!body.contains(leak), "P body holds {leak}");
    }
    assert!(!got.path.contains(ANT_KEY));
    assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
    let others: Vec<&(String, String)> = (got.headers.iter())
        .filter(|(k, v)| k != "x-api-key" && v.contains(ANT_KEY))
        .collect();
    assert!(others.is_empty(), "{others:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_request_without_secrets_masks_nothing() {
    let w = w_on().await;
    let uuid = w.get("Get uuid", "/uuid").await;
    let preview = sent_context(&w, uuid, false, false).await;
    assert_eq!(preview.masked_count, 0, "{}", preview.context_text);
}

// ---------------------------------------------------------------- AC-10

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_without_body_no_body_byte() {
    let w = w_on().await;
    let preview = sent_context(&w, w.post_json, false, false).await;
    let ctx = &preview.context_text;
    for want in ["200", "OK", "application/json"] {
        assert!(ctx.contains(want), "context lacks {want}: {ctx}");
    }
    assert!(!ctx.contains("team@example.com"), "{ctx}");
    assert!(!ctx.contains("Body:"), "{ctx}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_large_body_is_cut() {
    let w = w_on().await;
    let big = w.get("Big", "/big").await;
    let preview = sent_context(&w, big, true, false).await;
    let ctx = &preview.context_text;
    assert!(ctx.contains("[truncated]"), "no [truncated]");
    let body = body_section(ctx);
    assert!(
        body.len() <= sendrook_engine::AI_BODY_LIMIT,
        "{} bytes",
        body.len()
    );
    assert!(!body.trim().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_small_body_is_whole() {
    let w = w_on().await;
    let small = w.get("Small", "/small").await;
    let preview = sent_context(&w, small, true, false).await;
    let ctx = &preview.context_text;
    assert!(!ctx.contains("[truncated]"), "{ctx}");
    assert!(!body_section(ctx).trim().is_empty(), "{ctx}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_binary_body_is_named() {
    let w = w_on().await;
    let png = w.get("Png", "/png").await;
    let preview = sent_context(&w, png, true, false).await;
    let ctx = &preview.context_text;
    assert!(ctx.contains("[binary body, 2000 bytes]"), "{ctx}");
    assert!(
        !ctx.contains("\u{FFFD}PNG") && !ctx.contains("\u{89}PNG"),
        "{ctx}"
    );
}

// ---------------------------------------------------------------- AC-11

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_send_error_is_in_context() {
    let w = w_on().await;
    let down = w
        .add_request(
            "Down",
            vec![
                RequestEdit::Method("POST".into()),
                RequestEdit::Url(format!("http://127.0.0.1:{}/post", closed_port())),
                RequestEdit::Auth(Auth::None),
            ],
        )
        .await;
    let _ = w.try_send("t1", down).await;
    let engine = w.engine();
    let summary = (engine
        .console_list(ConsoleFilter::default())
        .entries
        .into_iter())
    .rev()
    .find(|e| e.request_id == down)
    .expect("no console entry of the failed send");
    let error = must(engine.console_get(summary.id))
        .error
        .expect("the console entry has no error");
    assert!(error.code.starts_with("http."), "{}", error.code);
    let preview = must(w.prepare(about(down, None, false, true)).await);
    let ctx = &preview.context_text;
    assert!(ctx.contains("Error:"), "{ctx}");
    assert!(ctx.contains(&error.code), "{ctx}");
    assert!(ctx.contains(&error.message), "{ctx}");
}

fn status_is(expected: &str) -> Assertion {
    Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: expected.into(),
        enabled: true,
        extra: Default::default(),
    }
}

/// Adds `Status == 201` to `Post JSON` and saves it.
async fn failing(w: &W) {
    let engine = w.engine();
    must(
        engine
            .edit_request(w.post_json, RequestEdit::Assertions(vec![status_is("201")]))
            .await,
    );
    must(engine.save_request(w.post_json).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_failed_tests_and_error_status() {
    let w = w_on().await;
    failing(&w).await;
    let preview = sent_context(&w, w.post_json, false, true).await;
    let ctx = &preview.context_text;
    assert!(ctx.contains("Failed tests:"), "{ctx}");
    assert!(!ctx.contains(SECRET), "{ctx}");

    let fail = w.get("Fail", "/fail").await;
    let preview = sent_context(&w, fail, false, true).await;
    let ctx = &preview.context_text;
    let response = &ctx[ctx.find("Response:").unwrap_or_else(|| panic!("{ctx}"))..];
    assert!(response.contains("500"), "{ctx}");
    assert!(!ctx.contains("Failed tests:"), "{ctx}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_no_error_sections_unless_asked_and_present() {
    let w = w_on().await;
    failing(&w).await;
    let preview = sent_context(&w, w.post_json, false, false).await;
    for section in ["Error:", "Failed tests:"] {
        assert!(
            !preview.context_text.contains(section),
            "{}",
            preview.context_text
        );
    }

    let uuid = w.get("Get uuid", "/uuid").await;
    must(
        w.engine()
            .edit_request(uuid, RequestEdit::Assertions(vec![status_is("200")]))
            .await,
    );
    must(w.engine().save_request(uuid).await);
    let preview = sent_context(&w, uuid, false, true).await;
    for section in ["Error:", "Failed tests:"] {
        assert!(
            !preview.context_text.contains(section),
            "{}",
            preview.context_text
        );
    }

    let preview = must(w.prepare(ask(None, None, "Make a request")).await);
    for section in ["Request:", "Response:"] {
        assert!(
            !preview.context_text.contains(section),
            "{}",
            preview.context_text
        );
    }
}
