//! Filter (JSONPath, jq) and diff of responses into paged result documents; jq runs in
//! a worker process (this executable with `--sendrook-transform-worker`).

use sendrook_model::{DiffPage, FilterSpec, Id, ResponseRef, TextPage, TransformView};

use crate::{Engine, EngineError};

/// Running jobs and the result documents they produced.
#[derive(Debug, Default)]
pub(crate) struct TransformState {}

/// When argv[1] is `--sendrook-transform-worker`, serves one job on stdin/stdout and
/// exits the process; otherwise returns. Call first thing in `main`.
pub fn run_worker_if_requested() {}

impl Engine {
    /// Filters `source` with `spec` as job `job`; `None` when cancelled.
    pub async fn response_filter(
        &self,
        job: Id,
        source: ResponseRef,
        spec: FilterSpec,
    ) -> Result<Option<TransformView>, EngineError> {
        let _ = (job, source, spec);
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn response_filter_text(
        &self,
        document: Id,
        start: u64,
        count: u32,
    ) -> Result<TextPage, EngineError> {
        let _ = (document, start, count);
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Compares `current` with `baseline` as job `job`; `None` when cancelled.
    pub async fn response_diff(
        &self,
        job: Id,
        current: ResponseRef,
        baseline: ResponseRef,
    ) -> Result<Option<TransformView>, EngineError> {
        let _ = (job, current, baseline);
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn response_diff_page(
        &self,
        document: Id,
        start: u64,
        count: u32,
    ) -> Result<DiffPage, EngineError> {
        let _ = (document, start, count);
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn response_document_close(&self, document: Id) -> Result<(), EngineError> {
        let _ = document;
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Cancels job `job`; false when no such job runs.
    pub fn cancel_transform(&self, job: Id) -> bool {
        let _ = (&self.transform, job);
        false
    }
}
