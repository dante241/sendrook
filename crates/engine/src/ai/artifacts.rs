//! Artifacts of a reply: each one checked, and the assertion rows dry-run on the
//! response the question was about, before the reply is reported done.

use std::sync::Arc;

use sendrook_model::{
    AiArtifactKind, AiResult, AiSegment, Assertion, Id, Response, ResponseBody, Size, TestResult,
    Timing,
};

use super::output;
use crate::Engine;
use crate::assertions::{self, Files};
use crate::chain::BODY_LIMIT;
use crate::console_redact::Secrets;
use crate::response::ResponseSnapshot;

/// Checks every artifact of `result`; valid assertion rows get their results on the
/// response `snapshot_id` (none without it or once it is gone).
pub(crate) async fn finish(engine: &Engine, result: &mut AiResult, snapshot_id: Option<Id>) {
    for segment in &mut result.segments {
        let AiSegment::Artifact(artifact) = segment else {
            continue;
        };
        output::check(artifact);
        if artifact.kind == AiArtifactKind::Assertions
            && artifact.problems.is_empty()
            && let Some(id) = snapshot_id
        {
            artifact.results = dry_run(engine, id, &artifact.assertions).await;
        }
    }
}

/// Results of `rows` on snapshot `id`, their values masked with the snapshot's secrets.
/// Expected values are taken as written: a dry run resolves no variables. Rows are
/// never Schema / OpenAPI here (the check refuses them), so no file is read.
async fn dry_run(engine: &Engine, id: Id, rows: &[Assertion]) -> Vec<TestResult> {
    let Ok(snapshot) = engine.responses.snapshot(id) else {
        return vec![];
    };
    let Ok(Ok(head)) = engine.blocking(head_of(Arc::clone(&snapshot))).await else {
        return vec![];
    };
    // The rows read the body from `head`; the response only lends status and headers.
    let response = Response {
        status: snapshot.status,
        reason: snapshot.reason.clone(),
        version: snapshot.version,
        url: String::new(),
        headers: snapshot.headers.clone(),
        body: ResponseBody::Memory(Vec::new()),
        encoding: None,
        size: Size::default(),
        timing: Timing::default(),
        redirects: vec![],
        tls: None,
        wire_body: None,
    };
    let files = Files {
        outcomes: vec![],
        body: None,
    };
    let expected = |i: usize| rows[i].expected.clone();
    let mut tests = assertions::evaluate(rows, expected, &response, head.as_deref(), "", files);
    let known = Secrets::of(&snapshot.secrets);
    for test in &mut tests {
        assertions::mask_test(test, &known);
    }
    tests
}

/// The body of `snapshot` for the rows; `None` past [`BODY_LIMIT`].
fn head_of(
    snapshot: Arc<ResponseSnapshot>,
) -> impl FnOnce() -> Result<Option<Vec<u8>>, crate::EngineError> {
    move || {
        let len = snapshot.len();
        if len > BODY_LIMIT as u64 {
            return Ok(None);
        }
        snapshot.read(0, len).map(Some)
    }
}
