//! Artifacts of a reply through the engine: a cURL request opened as an unsaved draft
//! that is never sent by itself, assertion rows dry-run on the response the question was
//! about, rows and test code added to the request, and the ROADMAP demo, over machine E,
//! workspace W, server S and fake provider P.
//!
//! Clause map:
//! - AC-16.b: `open_unsaved(request, Some(Shop))` → `RequestDraft {dirty:false}`, new id ≠
//!   the artifact's; `send_for_tab("t2", draft.request.id, …)` reaches S
//! - AC-16.c: after `open_unsaved` no new `.req.yaml` under W; S got 0 requests before the
//!   test sends
//! - AC-16.e: `open_unsaved` of a GraphQL request → `ai.invalid_output {kind:"request",
//!   reason:"not_http"}`
//! - AC-17.a: the 3 mockup rows → `assertions` with their `AssertTarget`/`AssertOp`/
//!   `expected`; `results` 3 `passed true` on V
//! - AC-17.b: row `Status == 201` → `passed false` with a `reason`
//! - AC-17.a (rows 1:1): a disabled row and a `response_time` row → `None` (not
//!   evaluated) at their index, the other rows evaluated at theirs; a row failing on
//!   server L whose message holds the secret → masked
//! - AC-17.d (no dry run): rows with a problem → `results []`
//! - AC-17.c: `edit_request(id, Assertions(old ++ new))` → `dirty true`, request file bytes
//!   unchanged; the next send → `tests` with 3 `source: Assertion` passing
//! - AC-17.e: `snapshot_id None` → `results []`, `problems []`
//! - AC-18.e: `Scripts` with `post_response = old + "\n" + code` sent in an untrusted
//!   workspace → `warnings` hold `script.skipped_untrusted`
//! - AC-31.a: demo on P + S: S gets 0 requests before the draft is sent; at the end
//!   `tests` 3/3 `source: Assertion` pass
//! - AC-16.a, d, AC-17.d, AC-18.a–d: `ai::output` / `sendrook_script::check` (out of scope)

use std::path::{Path, PathBuf};
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    AiArtifact, AiArtifactKind, AiAsk, AiEvent, AiProvider, AiResult, AiSegment, AssertOp,
    AssertTarget, Assertion, Request, RequestEdit, RequestKind, Scripts, SendContext, TestSource,
    TrustDecision,
};
use sendrook_test_support::ai::{EchoServer, FakeProvider, FakeScript};
use tokio::sync::mpsc;

use crate::ai_support::{ANT_KEY, Machine, Shop, TOKEN, ask, leaky_server, machine};

/// The 3 mockup rows (contract "3 hàng mockup"); they match the body of S `POST /post`.
const MOCKUP_ROWS: &str = r#"[{"target":{"kind":"status"},"op":"eq","expected":"200"},{"target":{"kind":"json_path","path":"$.json.email"},"op":"matches","expected":".+@.+"},{"target":{"kind":"json_path","path":"$.json.roles"},"op":"contains","expected":"admin"}]"#;
/// Bound of reading one reply stream.
const RECV: Duration = Duration::from_secs(5);
/// "No event" window of the contract (1 s).
const QUIET: Duration = Duration::from_secs(1);

fn fence(lang: &str, body: &str) -> String {
    format!("```{lang}\n{body}\n```")
}

/// P on the Anthropic wire answering `text` in one delta.
fn reply(text: &str) -> FakeScript {
    FakeScript {
        deltas: vec![text.into()],
        ..FakeScript::default()
    }
}

/// Machine E with W (`Post JSON` → S `/post`) and Anthropic on against P, key saved.
struct Fx {
    m: Machine,
    s: EchoServer,
    shop: Shop,
    _p: FakeProvider,
}

impl Fx {
    fn engine(&self) -> &Engine {
        &self.m.engine
    }

    /// Points Anthropic at a new P answering `text` (the key stays saved).
    async fn answer(&mut self, text: &str) {
        let p = FakeProvider::start(reply(text)).await;
        self.m.enable(AiProvider::Anthropic, &p.base_url());
        self._p = p;
    }

    /// Prepares `q`, sends the preview and returns the `Done` result.
    async fn round(&self, q: AiAsk) -> AiResult {
        let preview = self.m.ai.ai_prepare(self.engine(), q).await.unwrap();
        done(&self.m, &preview.preview_id).await
    }

    /// Sends `Post JSON` and asks for assertions about that response (snapshot V).
    async fn ask_about_response(&self) -> AiResult {
        let v = self.m.send(self.shop.post_json).await;
        self.round(ask(
            Some(self.shop.post_json),
            Some(v.snapshot_id),
            "Write assertions for this response",
        ))
        .await
    }

    /// Root of W.
    async fn root(&self) -> PathBuf {
        PathBuf::from(self.engine().tree().await.unwrap().root)
    }
}

/// [`Fx`] where P answers `text`.
async fn setup(text: &str) -> Fx {
    let s = EchoServer::start().await;
    let p = FakeProvider::start(reply(text)).await;
    let m = machine().await;
    let shop = m.workspace(&s.url()).await;
    m.enable(AiProvider::Anthropic, &p.base_url());
    m.set_key(AiProvider::Anthropic, ANT_KEY).await;
    Fx { m, s, shop, _p: p }
}

/// `ai_send` of `preview_id`; its events until the channel closes; the `Done` result.
async fn done(m: &Machine, preview_id: &str) -> AiResult {
    let (tx, mut rx) = mpsc::channel(64);
    let drain = async {
        let mut events = vec![];
        let until = tokio::time::Instant::now() + RECV;
        while let Ok(Some(e)) = tokio::time::timeout_at(until, rx.recv()).await {
            events.push(e);
        }
        events
    };
    let (result, events) = tokio::join!(
        m.ai.ai_send(&m.engine, preview_id, tx, CancellationToken::new()),
        drain
    );
    result.unwrap();
    match events.last() {
        Some(AiEvent::Done { result }) => result.clone(),
        _ => panic!("expected Done, got {events:?}"),
    }
}

/// The first artifact of kind `kind` in `result`.
fn artifact(result: &AiResult, kind: AiArtifactKind) -> AiArtifact {
    (result.segments.iter())
        .find_map(|s| match s {
            AiSegment::Artifact(a) if a.kind == kind => Some((**a).clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {kind:?} artifact in {:?}", result.segments))
}

fn mockup_rows() -> Vec<Assertion> {
    serde_json::from_str(MOCKUP_ROWS).unwrap()
}

/// Every file under `dir` (recursive).
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// The `.req.yaml` files under `dir`.
fn request_files(dir: &Path) -> Vec<PathBuf> {
    (files(dir).into_iter())
        .filter(|p| p.to_string_lossy().ends_with(".req.yaml"))
        .collect()
}

/// Assertion-sourced tests of `tests`.
fn asserted(tests: &[sendrook_model::TestResult]) -> Vec<&sendrook_model::TestResult> {
    (tests.iter())
        .filter(|t| t.source == TestSource::Assertion)
        .collect()
}

fn uuid_reply(s: &EchoServer) -> String {
    let curl = format!("curl -H 'Accept: application/json' {}/uuid", s.url());
    format!("Here it is:\n{}\n", fence("sendrook-request", &curl))
}

// ---- AC-16 ----

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_c_open_unsaved_is_a_draft_sent_only_by_the_test() {
    let mut fx = setup("").await;
    let text = uuid_reply(&fx.s);
    fx.answer(&text).await;
    let result = fx.round(ask(None, None, "GET uuid with Accept json")).await;
    let request = artifact(&result, AiArtifactKind::Request)
        .request
        .expect("no request in the artifact");
    let root = fx.root().await;
    let before = request_files(&root);

    let draft = fx
        .engine()
        .open_unsaved(request.clone(), Some(fx.shop.collection))
        .await
        .unwrap();
    assert!(!draft.dirty);
    assert_ne!(draft.request.id, request.id);
    assert_eq!(draft.request.url, request.url);
    assert_eq!(
        request_files(&root),
        before,
        "open_unsaved wrote a request file"
    );

    tokio::time::sleep(QUIET).await;
    assert_eq!(
        fx.s.hits(),
        0,
        "S was called before the test sent the draft"
    );
    let view = fx
        .engine()
        .send_for_tab(
            "t2",
            draft.request.id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("no response");
    // S answers `GET /uuid` with 200 (`fixture::ai::EchoServer`).
    assert_eq!(view.status, 200);
    assert_eq!(fx.s.hits(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_open_unsaved_refuses_a_graphql_request() {
    let fx = setup("").await;
    let graphql = Request::new_of_kind("g", RequestKind::Graphql);
    let e = fx
        .engine()
        .open_unsaved(graphql, Some(fx.shop.collection))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "ai.invalid_output");
    let args = e.args();
    assert_eq!(args.get("kind").map(String::as_str), Some("request"));
    assert_eq!(args.get("reason").map(String::as_str), Some("not_http"));
}

// ---- AC-17 ----

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_mockup_rows_are_dry_run_on_the_response() {
    let fx = setup(&fence("sendrook-assertions", MOCKUP_ROWS)).await;
    let a = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    assert_eq!(a.assertions, mockup_rows());
    let rows: Vec<(&AssertTarget, &AssertOp, &str)> = (a.assertions.iter())
        .map(|r| (&r.target, &r.op, r.expected.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (&AssertTarget::Status, &AssertOp::Eq, "200"),
            (
                &AssertTarget::JsonPath {
                    path: "$.json.email".into()
                },
                &AssertOp::Matches,
                ".+@.+"
            ),
            (
                &AssertTarget::JsonPath {
                    path: "$.json.roles".into()
                },
                &AssertOp::Contains,
                "admin"
            ),
        ]
    );
    assert_eq!(a.results.len(), 3, "{:?}", a.results);
    assert!(
        a.results
            .iter()
            .all(|r| r.as_ref().is_some_and(|r| r.passed)),
        "{:?}",
        a.results
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_status_201_fails_with_a_reason() {
    let row = r#"[{"target":{"kind":"status"},"op":"eq","expected":"201"}]"#;
    let fx = setup(&fence("sendrook-assertions", row)).await;
    let a = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    assert_eq!(a.results.len(), 1, "{:?}", a.results);
    let result = a.results[0].as_ref().expect("the status row is evaluated");
    assert!(!result.passed);
    assert!(result.reason.is_some(), "{:?}", a.results);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_added_rows_keep_the_file_and_pass_on_the_next_send() {
    let fx = setup(&fence("sendrook-assertions", MOCKUP_ROWS)).await;
    let suggested = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    let id = fx.shop.post_json;
    let root = fx.root().await;
    // The request file of `Post JSON` is the one holding its URL (`ai_support::workspace`).
    let url = format!("{}/post", fx.s.url());
    let file: Vec<PathBuf> = (request_files(&root).into_iter())
        .filter(|p| String::from_utf8_lossy(&std::fs::read(p).unwrap()).contains(&url))
        .collect();
    assert_eq!(file.len(), 1, "{file:?}");
    let bytes = std::fs::read(&file[0]).unwrap();

    let mut rows = fx.engine().request(id).await.unwrap().request.assertions;
    rows.extend(suggested.assertions);
    let draft = fx
        .engine()
        .edit_request(id, RequestEdit::Assertions(rows))
        .await
        .unwrap();
    assert!(draft.dirty);
    assert_eq!(
        std::fs::read(&file[0]).unwrap(),
        bytes,
        "the edit wrote the file"
    );

    // `Post JSON` has no assertions of its own (`ai_support::workspace`).
    let view = fx.m.send(id).await;
    let tests = asserted(&view.tests);
    assert_eq!(tests.len(), 3, "{:?}", view.tests);
    assert!(tests.iter().all(|t| t.passed), "{:?}", view.tests);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_without_snapshot_no_results() {
    let fx = setup(&fence("sendrook-assertions", MOCKUP_ROWS)).await;
    let result = fx
        .round(ask(
            Some(fx.shop.post_json),
            None,
            "Write assertions for this response",
        ))
        .await;
    let a = artifact(&result, AiArtifactKind::Assertions);
    assert!(a.results.is_empty(), "{:?}", a.results);
    assert!(a.problems.is_empty(), "{:?}", a.problems);
}

// ---- AC-18 ----

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_added_test_is_skipped_when_untrusted() {
    let fx = setup("").await;
    let e = fx.engine();
    // A workspace created on this machine is trusted; take that back.
    e.set_workspace_trust(TrustDecision::Revoke).await.unwrap();
    e.set_workspace_trust(TrustDecision::Deny).await.unwrap();
    let id = fx.shop.post_json;
    let old = e.request(id).await.unwrap().request.scripts;
    let code = "pm.test('ok', () => pm.expect(pm.response.code).to.eql(200));";
    let scripts = Scripts {
        post_response: format!("{}\n{code}", old.post_response),
        ..old
    };
    e.edit_request(id, RequestEdit::Scripts(scripts))
        .await
        .unwrap();
    let view = fx.m.send(id).await;
    assert!(
        (view.warnings.iter()).any(|w| w.code == "script.skipped_untrusted"),
        "{:?}",
        view.warnings
    );
}

// ---- AC-31 ----

#[tokio::test(flavor = "multi_thread")]
async fn ac31_a_demo_describe_open_send_assert() {
    let mut fx = setup("").await;
    let text = uuid_reply(&fx.s);
    fx.answer(&text).await;
    let result = fx.round(ask(None, None, "GET uuid with Accept json")).await;
    let request = artifact(&result, AiArtifactKind::Request)
        .request
        .expect("no request in the artifact");
    let draft = fx
        .engine()
        .open_unsaved(request, Some(fx.shop.collection))
        .await
        .unwrap();
    tokio::time::sleep(QUIET).await;
    assert_eq!(fx.s.hits(), 0, "S was called before the draft was sent");
    fx.engine()
        .send_for_tab(
            "t2",
            draft.request.id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("no response");

    let rows = format!(
        "Here are three checks:\n{}\n",
        fence("sendrook-assertions", MOCKUP_ROWS)
    );
    fx.answer(&rows).await;
    let suggested = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    let id = fx.shop.post_json;
    let mut all = fx.engine().request(id).await.unwrap().request.assertions;
    all.extend(suggested.assertions);
    fx.engine()
        .edit_request(id, RequestEdit::Assertions(all))
        .await
        .unwrap();
    // `Post JSON` has no assertions of its own (`ai_support::workspace`).
    let last = fx.m.send(id).await;
    let tests = asserted(&last.tests);
    assert_eq!(tests.len(), 3, "{:?}", last.tests);
    assert!(tests.iter().all(|t| t.passed), "{:?}", last.tests);
}

// ---- AC-17.a: one result per row, masked ----

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_disabled_and_response_time_rows_are_not_evaluated_in_place() {
    let rows = r#"[{"target":{"kind":"status"},"op":"eq","expected":"500","enabled":false},{"target":{"kind":"response_time"},"op":"lt","expected":"1"},{"target":{"kind":"status"},"op":"eq","expected":"200"}]"#;
    let fx = setup(&fence("sendrook-assertions", rows)).await;
    let a = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    assert_eq!(a.results.len(), 3, "{:?}", a.results);
    assert!(a.results[0].is_none(), "{:?}", a.results);
    assert!(a.results[1].is_none(), "{:?}", a.results);
    let last = a.results[2].as_ref().expect("the enabled status row");
    assert!(last.passed, "{last:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_a_dry_run_result_holding_a_secret_is_masked() {
    let row = r#"[{"target":{"kind":"header","name":"X-Echo"},"op":"eq","expected":"nope"}]"#;
    let fx = setup(&fence("sendrook-assertions", row)).await;
    let leak = fx.m.leaky_request(&fx.shop, &leaky_server()).await;
    let v = fx.m.send(leak).await;
    let result = fx
        .round(ask(Some(leak), Some(v.snapshot_id), "Write assertions"))
        .await;
    let a = artifact(&result, AiArtifactKind::Assertions);
    let failed = a.results[0].as_ref().expect("the header row is evaluated");
    assert!(!failed.passed, "{failed:?}");
    let json = serde_json::to_string(&a.results).unwrap();
    assert!(!json.contains(TOKEN), "{json}");
    assert!(json.contains("***"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_rows_with_a_problem_are_not_dry_run() {
    let row = r#"[{"target":{"kind":"schema","path":"s.json"},"op":"eq","expected":"x"}]"#;
    let fx = setup(&fence("sendrook-assertions", row)).await;
    let a = artifact(&fx.ask_about_response().await, AiArtifactKind::Assertions);
    assert!(!a.problems.is_empty(), "{:?}", a);
    assert!(a.results.is_empty(), "{:?}", a.results);
}
