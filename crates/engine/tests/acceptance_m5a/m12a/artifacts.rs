//! Replies split into segments and the artifacts they carry, through
//! `sendrook_engine::ai::output`, `sendrook_script::check` and the engine: a cURL
//! request opened as an unsaved draft (never sent by itself), assertion rows checked
//! and dry-run on the response, test scripts checked for syntax only.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-15.a | `ac15_a_text_and_code_segments` |
//! | AC-15.b | `ac15_b_artifact_fences` |
//! | AC-15.c | `ac15_c_at_most_five_artifacts` |
//! | AC-15.d | `ac15_d_unclosed_fence_and_empty_text` |
//! | AC-16.a | `ac16_a_curl_fence_is_a_request` |
//! | AC-16.b, c | `ac16_b_c_open_unsaved_is_a_draft_that_sends_only_when_asked` |
//! | AC-16.d | `ac16_d_not_curl_is_a_problem` |
//! | AC-16.e | `ac16_e_open_unsaved_refuses_other_kinds` |
//! | AC-17.a, b | `ac17_a_b_rows_are_dry_run_on_the_response` |
//! | AC-17.c | `ac17_c_added_rows_run_on_the_next_send` |
//! | AC-17.d | `ac17_d_bad_rows_are_problems` |
//! | AC-17.e | `ac17_e_without_response_no_results` |
//! | AC-18.a–c | `ac18_a_b_c_script_check` |
//! | AC-18.c, d | `ac18_c_d_test_fence_is_checked` |
//! | AC-18.e | `ac18_e_added_test_is_skipped_when_untrusted` |

use sendrook_engine::ai::output;
use sendrook_engine::fixture::ai::FakeProvider;
use sendrook_model::{
    AiArtifact, AiArtifactKind, AiProvider, AiSegment, AssertOp, AssertTarget, Assertion,
    RequestEdit, RequestKind, Scripts, TestSource, TrustDecision,
};
use sendrook_script::{CHECK_LIMIT, check};

use super::support::{
    MOCKUP_ROWS, W, ask, codes, fail, has, must, reply, send_preview, workspace_w,
};

fn fence(kind: &str, body: &str) -> String {
    format!("```{kind}\n{body}\n```")
}

/// The artifacts of `segments`.
fn artifacts(segments: &[AiSegment]) -> Vec<AiArtifact> {
    (segments.iter())
        .filter_map(|s| match s {
            AiSegment::Artifact(a) => Some((**a).clone()),
            _ => None,
        })
        .collect()
}

/// The checked artifact of reply `text` (its first one).
fn checked(text: &str) -> AiArtifact {
    let mut a = artifacts(&output::parse(text))
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no artifact in {text}"));
    output::check(&mut a);
    a
}

fn invalid(a: &AiArtifact, kind: &str, reason: &str) {
    assert!(
        has(
            &a.problems,
            "ai.invalid_output",
            &[("kind", kind), ("reason", reason)]
        ),
        "{:?}",
        a.problems
    );
}

/// W with Anthropic on against a P answering `text`; the artifacts of the `Done` of a
/// question about `Post JSON` (sent first) or about nothing.
async fn answered(w: &W, text: &str, about_response: bool) -> Vec<AiArtifact> {
    let p = FakeProvider::start(reply(AiProvider::Anthropic, text)).await;
    w.ready(AiProvider::Anthropic, &p.base_url()).await;
    let q = if about_response {
        let v = w.send(w.post_json).await;
        ask(
            Some(w.post_json),
            Some(v.snapshot_id),
            "Write assertions for this response",
        )
    } else {
        ask(None, None, "Write assertions")
    };
    let preview = must(w.prepare(q).await);
    let (r, events) = send_preview(w.engine(), &preview.preview_id).await;
    must(r);
    artifacts(&super::support::done(&events).segments)
}

// ---------------------------------------------------------------- AC-15

#[test]
fn ac15_a_text_and_code_segments() {
    assert_eq!(
        output::parse("hi"),
        vec![AiSegment::Text { text: "hi".into() }]
    );
    let segs = output::parse("before\n```json\n{}\n```\nafter");
    assert_eq!(segs.len(), 3, "{segs:?}");
    assert!(matches!(&segs[0], AiSegment::Text { text } if text.contains("before")));
    assert_eq!(
        segs[1],
        AiSegment::Code {
            lang: "json".into(),
            text: "{}".into()
        }
    );
    assert!(matches!(&segs[2], AiSegment::Text { text } if text.contains("after")));
}

#[test]
fn ac15_b_artifact_fences() {
    let text = [
        "a",
        &fence("sendrook-request", "curl http://127.0.0.1:9/uuid"),
        "b",
        &fence("sendrook-assertions", "[]"),
        &fence("sendrook-test", "pm.test('ok', () => {});"),
    ]
    .join("\n");
    let found = artifacts(&output::parse(&text));
    let kinds: Vec<AiArtifactKind> = found.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds,
        [
            AiArtifactKind::Request,
            AiArtifactKind::Assertions,
            AiArtifactKind::Test
        ]
    );
    let raws: Vec<&str> = found.iter().map(|a| a.raw.trim()).collect();
    assert_eq!(
        raws,
        [
            "curl http://127.0.0.1:9/uuid",
            "[]",
            "pm.test('ok', () => {});"
        ]
    );
}

#[test]
fn ac15_c_at_most_five_artifacts() {
    let text: Vec<String> = (0..6)
        .map(|i| fence("sendrook-test", &format!("pm.test('t{i}', () => {{}});")))
        .collect();
    let segs = output::parse(&text.join("\n"));
    assert_eq!(artifacts(&segs).len(), sendrook_engine::AI_ARTIFACTS_MAX);
    let codes: Vec<&AiSegment> = (segs.iter())
        .filter(|s| matches!(s, AiSegment::Code { lang, .. } if lang == "sendrook-test"))
        .collect();
    assert_eq!(codes.len(), 1, "{segs:?}");
    assert!(matches!(codes[0], AiSegment::Code { text, .. } if text.contains("t5")));
}

#[test]
fn ac15_d_unclosed_fence_and_empty_text() {
    let segs = output::parse("intro\n```sendrook-test\npm.test(");
    assert!(artifacts(&segs).is_empty(), "{segs:?}");
    let last = segs.last().unwrap();
    assert!(
        matches!(last, AiSegment::Text { text } if text.contains("```sendrook-test") && text.contains("pm.test(")),
        "{segs:?}"
    );
    assert_eq!(output::parse(""), vec![]);
}

// ---------------------------------------------------------------- AC-16

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_curl_fence_is_a_request() {
    let w = workspace_w().await;
    let curl = format!("curl -H 'Accept: application/json' {}/uuid", w.s.url());
    let a = checked(&fence("sendrook-request", &curl));
    assert_eq!(a.kind, AiArtifactKind::Request);
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    let r = a.request.as_ref().expect("no request");
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, format!("{}/uuid", w.s.url()));
    assert!(
        (r.headers.iter()).any(|h| h.key == "Accept" && h.value == "application/json"),
        "{:?}",
        r.headers
    );
    assert_eq!(a.copy_text.trim(), curl);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_c_open_unsaved_is_a_draft_that_sends_only_when_asked() {
    let w = workspace_w().await;
    let curl = format!("curl -H 'Accept: application/json' {}/uuid", w.s.url());
    let request = checked(&fence("sendrook-request", &curl))
        .request
        .expect("no request");
    let before = w.files();
    let draft = must(w.engine().open_unsaved(request.clone(), Some(w.shop)).await);
    assert!(!draft.dirty);
    assert_ne!(draft.request.id, request.id);
    assert_eq!(draft.request.url, request.url);
    assert_eq!(
        w.files().keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>(),
        "open_unsaved wrote a file"
    );
    must(w.engine().request(draft.request.id).await);
    super::support::quiet().await;
    assert_eq!(w.s.hits(), 0, "the draft was sent by itself");
    let view = must(w.try_send("t2", draft.request.id).await).expect("no response");
    assert_eq!(view.status, 200);
    assert_eq!(w.s.hits(), 1);
}

#[test]
fn ac16_d_not_curl_is_a_problem() {
    let a = checked(&fence("sendrook-request", "echo hi"));
    invalid(&a, "request", "curl");
    assert_eq!(a.request, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_open_unsaved_refuses_other_kinds() {
    let w = workspace_w().await;
    let graphql = sendrook_model::Request::new_of_kind("g", RequestKind::Graphql);
    let (code, a) = fail(w.engine().open_unsaved(graphql, Some(w.shop)).await);
    assert_eq!(code, "ai.invalid_output");
    assert_eq!(
        a,
        super::support::args(&[("kind", "request"), ("reason", "not_http")])
    );
}

// ---------------------------------------------------------------- AC-17

fn mockup_rows() -> Vec<Assertion> {
    serde_json::from_str(MOCKUP_ROWS).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_b_rows_are_dry_run_on_the_response() {
    let w = workspace_w().await;
    let found = answered(&w, &fence("sendrook-assertions", MOCKUP_ROWS), true).await;
    assert_eq!(found.len(), 1);
    let a = &found[0];
    assert_eq!(a.kind, AiArtifactKind::Assertions);
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    assert_eq!(a.assertions, mockup_rows());
    assert_eq!(a.assertions[0].target, AssertTarget::Status);
    assert_eq!(a.assertions[1].op, AssertOp::Matches);
    assert_eq!(a.assertions[2].expected, "admin");
    assert_eq!(a.results.len(), 3, "{:?}", a.results);
    assert!(
        a.results
            .iter()
            .all(|r| r.as_ref().is_some_and(|r| r.passed)),
        "{:?}",
        a.results
    );

    let w = workspace_w().await;
    let row = r#"[{"target":{"kind":"status"},"op":"eq","expected":"201"}]"#;
    let found = answered(&w, &fence("sendrook-assertions", row), true).await;
    let results = &found[0].results;
    assert_eq!(results.len(), 1);
    let result = results[0].as_ref().expect("the status row is evaluated");
    assert!(!result.passed);
    assert!(result.reason.is_some(), "{results:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_added_rows_run_on_the_next_send() {
    let w = workspace_w().await;
    let engine = w.engine();
    let old = must(engine.request(w.post_json).await).request.assertions;
    let before = w.files();
    let mut rows = old.clone();
    rows.extend(mockup_rows());
    let draft = must(
        engine
            .edit_request(w.post_json, RequestEdit::Assertions(rows))
            .await,
    );
    assert!(draft.dirty);
    assert_eq!(w.files(), before, "the edit wrote a file");
    let view = w.send(w.post_json).await;
    let asserted: Vec<_> = (view.tests.iter())
        .filter(|t| t.source == TestSource::Assertion)
        .collect();
    assert_eq!(asserted.len(), 3 + old.len(), "{:?}", view.tests);
    assert!(asserted.iter().all(|t| t.passed), "{:?}", view.tests);
}

#[test]
fn ac17_d_bad_rows_are_problems() {
    let status = r#"{"target":{"kind":"status"},"op":"eq","expected":"200"}"#;
    let long = format!(
        r#"{{"target":{{"kind":"json_path","path":"$.a"}},"op":"matches","expected":"{}"}}"#,
        "a".repeat((1 << 20) + 1)
    );
    let schema = r#"{"target":{"kind":"schema","path":"s.json"},"op":"eq","expected":"x"}"#;
    let many = format!("[{}]", vec![status; 51].join(","));
    let cases = [
        ("[{".to_owned(), "json"),
        (many, "too_many"),
        (
            r#"[{"target":{"kind":"json_path","path":"$..["},"op":"eq","expected":"1"}]"#
                .to_owned(),
            "row[0]",
        ),
        (format!("[{status},{status},{long}]"), "row[2]"),
        (format!("[{status},{schema}]"), "row[1]"),
    ];
    for (rows, reason) in cases {
        let a = checked(&fence("sendrook-assertions", &rows));
        invalid(&a, "assertions", reason);
        assert!(a.assertions.is_empty(), "{reason}: {:?}", a.assertions);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_without_response_no_results() {
    let w = workspace_w().await;
    let found = answered(&w, &fence("sendrook-assertions", MOCKUP_ROWS), false).await;
    assert_eq!(found[0].assertions.len(), 3);
    assert!(found[0].results.is_empty(), "{:?}", found[0].results);
    assert!(found[0].problems.is_empty(), "{:?}", found[0].problems);
}

// ---------------------------------------------------------------- AC-18

#[test]
fn ac18_a_b_c_script_check() {
    assert!(check("pm.test('ok', () => pm.expect(1).to.eql(1));").is_ok());
    let e = check("pm.test(").unwrap_err();
    assert_eq!(e.code, "script.error");
    assert_eq!(e.line, Some(1));
    assert!(check("throw new Error('x')").is_ok());
    let start = std::time::Instant::now();
    assert!(check("while(true){}").is_ok());
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(CHECK_LIMIT, 65_536);
    let big = format!("//{}", "x".repeat(CHECK_LIMIT - 1));
    assert_eq!(big.len(), CHECK_LIMIT + 1);
    assert!(check(&big).is_err());
}

#[test]
fn ac18_c_d_test_fence_is_checked() {
    let broken = checked(&fence("sendrook-test", "pm.test("));
    invalid(&broken, "test", "syntax");
    let big = format!("//{}", "x".repeat(CHECK_LIMIT));
    invalid(&checked(&fence("sendrook-test", &big)), "test", "too_large");

    let code = "pm.test('ok', () => pm.expect(pm.response.code).to.eql(200));";
    let ok = checked(&fence("sendrook-test", code));
    assert_eq!(ok.kind, AiArtifactKind::Test);
    assert!(ok.problems.is_empty(), "{:?}", ok.problems);
    assert_eq!(ok.script.as_deref().map(str::trim), Some(code));
    assert_eq!(ok.copy_text.trim(), code);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_added_test_is_skipped_when_untrusted() {
    let w = workspace_w().await;
    let engine = w.engine();
    // A workspace made on this machine is trusted; take that back.
    must(engine.set_workspace_trust(TrustDecision::Revoke).await);
    must(engine.set_workspace_trust(TrustDecision::Deny).await);
    let old = must(engine.request(w.post_json).await).request.scripts;
    let code = "pm.test('ok', () => pm.expect(pm.response.code).to.eql(200));";
    let scripts = Scripts {
        post_response: format!("{}\n{code}", old.post_response),
        ..old
    };
    must(
        engine
            .edit_request(w.post_json, RequestEdit::Scripts(scripts))
            .await,
    );
    let view = w.send(w.post_json).await;
    assert!(
        codes(&view.warnings).contains(&"script.skipped_untrusted".to_owned()),
        "{:?}",
        view.warnings
    );
}
