//! Artifacts of a reply: each one checked, and the assertion rows dry-run on the
//! response the question was about, before the reply is reported done.

use std::sync::Arc;

use sendrook_model::{
    AiArtifactKind, AiResult, AiSegment, AssertTarget, Assertion, Id, Response, ResponseBody, Size,
    TestResult, Timing,
};

use sendrook_engine::assertions::{self, Files};
use sendrook_engine::chain::BODY_LIMIT;
use sendrook_engine::console_redact::Secrets;
use sendrook_engine::{Engine, EngineError, ResponseSnapshot};

use crate::output;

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

/// Results of `rows` on snapshot `id`, one per row, their values masked with the
/// snapshot's secrets. A disabled row and a `response_time` row (the snapshot keeps no
/// timing) are `None`: not evaluated. Expected values are taken as written: a dry run
/// resolves no variables. Rows are never Schema / OpenAPI here (the check refuses
/// them), so no file is read.
async fn dry_run(engine: &Engine, id: Id, rows: &[Assertion]) -> Vec<Option<TestResult>> {
    let Ok(snapshot) = engine.response_snapshot(id) else {
        return vec![];
    };
    let Ok(Ok(head)) = engine.blocking(head_of(Arc::clone(&snapshot))).await else {
        return vec![];
    };
    // The rows read the body from `head`; the response only lends status and headers.
    let response = Response {
        status: snapshot.status(),
        reason: snapshot.reason().to_owned(),
        version: snapshot.version(),
        url: String::new(),
        headers: snapshot.headers().to_vec(),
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
    let picked: Vec<usize> = (rows.iter().enumerate())
        .filter(|(_, row)| row.enabled && row.target != AssertTarget::ResponseTime)
        .map(|(i, _)| i)
        .collect();
    let chosen: Vec<Assertion> = picked.iter().map(|&i| rows[i].clone()).collect();
    let expected = |i: usize| chosen[i].expected.clone();
    let tests = assertions::evaluate(&chosen, expected, &response, head.as_deref(), "", files);
    let known = Secrets::of(snapshot.secrets());
    let mut results = vec![None; rows.len()];
    for (i, mut test) in picked.into_iter().zip(tests) {
        assertions::mask_test(&mut test, &known);
        results[i] = Some(test);
    }
    results
}

/// The body of `snapshot` for the rows; `None` past [`BODY_LIMIT`].
fn head_of(
    snapshot: Arc<ResponseSnapshot>,
) -> impl FnOnce() -> Result<Option<Vec<u8>>, EngineError> {
    move || {
        let len = snapshot.len();
        if len > BODY_LIMIT as u64 {
            return Ok(None);
        }
        snapshot.read(0, len).map(Some)
    }
}
