//! Job builders over the public `sendrook_script` API, a recording [`Host`], and the
//! scripts of the fixture's `team-api` collection used at runtime level.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::time::Duration;

use sendrook_model::{ConsoleScriptLog, Diagnostic, ErrorInfo, KeyValue, TestResult};
use sendrook_script::{
    Host, Limits, Phase, ScriptInfo, ScriptJob, ScriptOutcome, ScriptRequest, ScriptResponse,
    ScriptSource, ScriptVars, SendRequestSpec,
};

pub const LOCATION: &str = "Team API / Users / Echo user";
pub const REQUEST_ID: &str = "01HXM5AR0000000000000000R1";

pub const COLLECTION_POST: &str =
    r#"pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));"#;
pub const MISSING_POST: &str = r#"pm.test("found", () => pm.response.to.have.status(200));"#;
pub const LOOP_PRE: &str = "while (true) {}";
pub const HOG_PRE: &str = r#"const a = []; while (true) a.push("x".repeat(1e6));"#;

pub fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub fn empty_vars() -> ScriptVars {
    ScriptVars {
        global: BTreeMap::new(),
        collection: BTreeMap::new(),
        environment: BTreeMap::new(),
        resolved: BTreeMap::new(),
        local: BTreeMap::new(),
        environment_active: true,
        data: BTreeMap::new(),
    }
}

pub fn script_request() -> ScriptRequest {
    ScriptRequest {
        url: "http://127.0.0.1:9/echo?page=2".into(),
        method: "POST".into(),
        headers: vec![KeyValue::new("Content-Type", "application/json")],
        body_raw: Some(r#"{"name":"Sendrook"}"#.into()),
    }
}

pub fn response(code: u16, status: &str, headers: &[(&str, &str)], body: &[u8]) -> ScriptResponse {
    ScriptResponse {
        code,
        status: status.into(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        body: body.to_vec(),
        truncated: false,
        response_time_ms: 12,
    }
}

pub fn ok_json(body: &str) -> ScriptResponse {
    response(
        200,
        "OK",
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
}

pub fn source(code: &str) -> ScriptSource {
    ScriptSource {
        owner: LOCATION.into(),
        code: code.into(),
    }
}

/// A pre-request job of `Echo user` running `codes` in order.
pub fn pre_job(codes: &[&str]) -> ScriptJob {
    ScriptJob {
        phase: Phase::PreRequest,
        scripts: codes.iter().map(|c| source(c)).collect(),
        request: script_request(),
        response: None,
        vars: empty_vars(),
        info: ScriptInfo {
            request_name: "Echo user".into(),
            request_id: REQUEST_ID.into(),
            iteration: 0,
            iteration_count: 1,
        },
    }
}

/// A post-response job of `Echo user` over `response`.
pub fn post_job(codes: &[&str], response: ScriptResponse) -> ScriptJob {
    ScriptJob {
        phase: Phase::Test,
        response: Some(response),
        ..pre_job(codes)
    }
}

/// A host answering every `pm.sendRequest` with `reply` after `delay`, recording specs.
pub struct Recorder {
    pub specs: Vec<SendRequestSpec>,
    pub delay: Duration,
    pub reply: fn() -> Result<ScriptResponse, ErrorInfo>,
}

fn token_reply() -> Result<ScriptResponse, ErrorInfo> {
    Ok(ok_json(r#"{"token":"tk-1"}"#))
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder {
            specs: vec![],
            delay: Duration::ZERO,
            reply: token_reply,
        }
    }
}

impl Host for Recorder {
    fn send_request(&mut self, req: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo> {
        self.specs.push(req);
        std::thread::sleep(self.delay);
        (self.reply)()
    }
}

pub fn never() -> bool {
    false
}

pub fn run_with(job: &ScriptJob, limits: &Limits) -> ScriptOutcome {
    sendrook_script::run(job, &mut Recorder::new(), limits, &never)
}

pub fn run(job: &ScriptJob) -> ScriptOutcome {
    run_with(job, &Limits::default())
}

pub fn logs(o: &ScriptOutcome) -> Vec<String> {
    log_texts(&o.logs)
}

pub fn log_texts(logs: &[ConsoleScriptLog]) -> Vec<String> {
    logs.iter().map(|l| l.text.clone()).collect()
}

pub fn verdicts(tests: &[TestResult]) -> Vec<(String, bool)> {
    tests.iter().map(|t| (t.name.clone(), t.passed)).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|w| w.code == code).collect()
}

/// Asserts the job ran without a script error.
pub fn clean(o: &ScriptOutcome) {
    assert!(o.error.is_none(), "{:?}", o.error);
}
