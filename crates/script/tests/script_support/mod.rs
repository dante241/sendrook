//! Shared helpers for script runtime tests: a host with no network, one-script jobs.
#![allow(dead_code)]

use sendrook_model::ErrorInfo;
use sendrook_script::{
    Host, Limits, Phase, ScriptInfo, ScriptJob, ScriptOutcome, ScriptRequest, ScriptResponse,
    ScriptSource, ScriptVars, SendRequestSpec,
};

pub const OWNER: &str = "Team API / Users / Echo user";

/// A host that refuses every `send_request`.
pub struct NoHost;

impl Host for NoHost {
    fn send_request(&mut self, _req: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo> {
        Err(ErrorInfo {
            code: "test.no_network".to_owned(),
            message: "no network in this test".to_owned(),
            detail: Default::default(),
        })
    }
}

/// A pre-request job with one script owned by `OWNER`.
pub fn job(code: &str) -> ScriptJob {
    ScriptJob {
        phase: Phase::PreRequest,
        scripts: vec![ScriptSource {
            owner: OWNER.to_owned(),
            code: code.to_owned(),
        }],
        request: ScriptRequest::default(),
        response: None,
        vars: ScriptVars::default(),
        info: ScriptInfo::default(),
    }
}

/// Runs `code` with `limits`, never cancelled.
pub fn run_with(code: &str, limits: &Limits) -> ScriptOutcome {
    sendrook_script::run(&job(code), &mut NoHost, limits, &|| false)
}

/// Runs `code` with default limits, never cancelled.
pub fn run_code(code: &str) -> ScriptOutcome {
    run_with(code, &Limits::default())
}

/// The text of every log line, in order.
pub fn texts(outcome: &ScriptOutcome) -> Vec<String> {
    outcome.logs.iter().map(|l| l.text.clone()).collect()
}

/// The error code, if the job stopped.
pub fn error_code(outcome: &ScriptOutcome) -> Option<&'static str> {
    outcome.error.as_ref().map(|e| e.code)
}
