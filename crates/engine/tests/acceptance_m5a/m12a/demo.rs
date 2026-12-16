//! The ROADMAP demo on E + W + S + P: a described request opened as a draft and sent
//! only by the user, then assertions written for the `Post JSON` response, added to the
//! request and passing on the next send.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-31.a | `ac31_a_describe_open_send_assert` |

use sendrook_engine::fixture::ai::FakeProvider;
use sendrook_model::{AiArtifactKind, AiProvider, AiSegment, Assertion, RequestEdit, TestSource};

use super::support::{MOCKUP_ROWS, ask, done, must, reply, send_preview, workspace_w};

fn artifact(segments: &[AiSegment], kind: AiArtifactKind) -> sendrook_model::AiArtifact {
    (segments.iter())
        .find_map(|s| match s {
            AiSegment::Artifact(a) if a.kind == kind => Some((**a).clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {kind:?} artifact in {segments:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac31_a_describe_open_send_assert() {
    let w = workspace_w().await;
    let engine = w.engine();
    let curl = format!("curl -H 'Accept: application/json' {}/uuid", w.s.url());
    let p = FakeProvider::start(reply(
        AiProvider::Anthropic,
        &format!("Here it is:\n```sendrook-request\n{curl}\n```\n"),
    ))
    .await;
    w.ready(AiProvider::Anthropic, &p.base_url()).await;
    let preview = must(
        w.prepare(ask(None, None, "GET uuid with Accept json"))
            .await,
    );
    let (r, events) = send_preview(engine, &preview.preview_id).await;
    must(r);
    let request = artifact(&done(&events).segments, AiArtifactKind::Request)
        .request
        .expect("no request in the artifact");
    let draft = must(engine.open_unsaved(request, Some(w.shop)).await);
    super::support::quiet().await;
    assert_eq!(w.s.hits(), 0, "S was called before the draft was sent");
    let view = must(w.try_send("t2", draft.request.id).await).expect("no response");
    assert_eq!(view.status, 200);
    assert_eq!(w.s.hits(), 1);

    let rows = format!("Here are three checks:\n```sendrook-assertions\n{MOCKUP_ROWS}\n```\n");
    let p2 = FakeProvider::start(reply(AiProvider::Anthropic, &rows)).await;
    w.e.enable(AiProvider::Anthropic, &p2.base_url());
    let v = w.send(w.post_json).await;
    let preview = must(
        w.prepare(ask(
            Some(w.post_json),
            Some(v.snapshot_id),
            "Write assertions for this response",
        ))
        .await,
    );
    let (r, events) = send_preview(engine, &preview.preview_id).await;
    must(r);
    let suggested = artifact(&done(&events).segments, AiArtifactKind::Assertions);
    assert_eq!(suggested.results.len(), 3);
    let mut all: Vec<Assertion> = must(engine.request(w.post_json).await).request.assertions;
    all.extend(suggested.assertions);
    must(
        engine
            .edit_request(w.post_json, RequestEdit::Assertions(all))
            .await,
    );
    let last = w.send(w.post_json).await;
    let asserted: Vec<_> = (last.tests.iter())
        .filter(|t| t.source == TestSource::Assertion)
        .collect();
    assert_eq!(asserted.len(), 3, "{:?}", last.tests);
    assert!(asserted.iter().all(|t| t.passed), "{:?}", last.tests);
}
