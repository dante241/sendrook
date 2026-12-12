//! Shared helpers for `pm.*` tests: a recording host, jobs and responses.
#![allow(dead_code)]

use std::time::Duration;

use sendrook_model::{ErrorInfo, TestResult};
use sendrook_script::{
    Host, Limits, Phase, ScriptInfo, ScriptJob, ScriptOutcome, ScriptRequest, ScriptResponse,
    ScriptSource, ScriptVars, SendRequestSpec,
};

pub const COLLECTION: &str = "Team API";
pub const REQUEST: &str = "Team API / Users / Echo user";

/// Records every `send_request`, waits `delay`, then answers `reply`.
pub struct FakeHost {
    pub sent: Vec<SendRequestSpec>,
    pub reply: Result<ScriptResponse, ErrorInfo>,
    pub delay: Duration,
}

impl FakeHost {
    pub fn ok(response: ScriptResponse) -> Self {
        Self {
            sent: Vec::new(),
            reply: Ok(response),
            delay: Duration::ZERO,
        }
    }

    pub fn failing(code: &str, message: &str) -> Self {
        Self {
            sent: Vec::new(),
            reply: Err(ErrorInfo {
                code: code.to_owned(),
                message: message.to_owned(),
                detail: Default::default(),
            }),
            delay: Duration::ZERO,
        }
    }
}

impl Host for FakeHost {
    fn send_request(&mut self, req: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo> {
        self.sent.push(req);
        std::thread::sleep(self.delay);
        self.reply.clone()
    }
}

/// A response with a body.
pub fn response(code: u16, status: &str, headers: &[(&str, &str)], body: &[u8]) -> ScriptResponse {
    ScriptResponse {
        code,
        status: status.to_owned(),
        headers: headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        body: body.to_vec(),
        truncated: false,
        response_time_ms: 42,
    }
}

/// A job of `phase` running `scripts` (owner, code) in order.
pub fn job(phase: Phase, scripts: &[(&str, &str)]) -> ScriptJob {
    ScriptJob {
        phase,
        scripts: scripts
            .iter()
            .map(|(owner, code)| ScriptSource {
                owner: (*owner).to_owned(),
                code: (*code).to_owned(),
            })
            .collect(),
        request: ScriptRequest {
            url: "http://localhost/users".to_owned(),
            method: "GET".to_owned(),
            headers: Vec::new(),
            body_raw: None,
        },
        response: None,
        vars: ScriptVars::default(),
        info: ScriptInfo {
            request_name: "Echo user".to_owned(),
            request_id: "req-1".to_owned(),
            iteration: 0,
            iteration_count: 1,
        },
    }
}

/// A pre-request job with one script owned by `REQUEST`.
pub fn pre(code: &str) -> ScriptJob {
    job(Phase::PreRequest, &[(REQUEST, code)])
}

/// A post-response job with one script owned by `REQUEST`, seeing `response`.
pub fn post(code: &str, response: ScriptResponse) -> ScriptJob {
    let mut job = job(Phase::Test, &[(REQUEST, code)]);
    job.response = Some(response);
    job
}

/// Runs `job` with `host` and default limits, never cancelled.
pub fn run_on(job: &ScriptJob, host: &mut FakeHost) -> ScriptOutcome {
    sendrook_script::run(job, host, &Limits::default(), &|| false)
}

/// Runs `job` with a host that refuses every request.
pub fn run(job: &ScriptJob) -> ScriptOutcome {
    run_on(job, &mut FakeHost::failing("test.no_network", "no network"))
}

/// The text of every log line, in order.
pub fn texts(outcome: &ScriptOutcome) -> Vec<String> {
    outcome.logs.iter().map(|l| l.text.clone()).collect()
}

/// The test named `name`.
pub fn test<'a>(outcome: &'a ScriptOutcome, name: &str) -> &'a TestResult {
    outcome
        .tests
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no test {name:?} in {:?}", outcome.tests))
}
