//! Pre-request and post-response scripts (Postman `pm.*` subset) on QuickJS, run on a pool of
//! plain threads since a QuickJS runtime is not `Send`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod pool;

use sendrook_model::{ConsoleScriptLog, Diagnostic, ErrorInfo, KeyValue, TestResult, Variables};

pub use pool::Pool;

/// Per-run limits: wall time and heap of one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub timeout_ms: u64,
    pub memory_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout_ms: 5000,
            memory_bytes: 64 * 1024 * 1024,
        }
    }
}

/// When a script runs: before the request is sent or after its response arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    PreRequest,
    Test,
}

impl Phase {
    /// The Postman event name (`pm.info.eventName`).
    pub fn event_name(self) -> &'static str {
        match self {
            Self::PreRequest => "prerequest",
            Self::Test => "test",
        }
    }
}

/// One script block and where it lives (`"<collection> / <folder> / <request>"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptSource {
    pub owner: String,
    pub code: String,
}

/// Every script of one phase of one send, run in order in a single context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptJob {
    pub phase: Phase,
    pub scripts: Vec<ScriptSource>,
    pub request: ScriptRequest,
    pub response: Option<ScriptResponse>,
    pub vars: ScriptVars,
    pub info: ScriptInfo,
}

/// The request as `pm.request` sees and edits it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptRequest {
    pub url: String,
    pub method: String,
    pub headers: Vec<KeyValue>,
    pub body_raw: Option<String>,
}

/// The response as `pm.response` sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptResponse {
    pub code: u16,
    pub status: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// `body` was cut to the script limit.
    pub truncated: bool,
    pub response_time_ms: u64,
}

/// Variables by scope; `resolved` holds the winning value of each name for `pm.variables`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptVars {
    pub global: Variables,
    pub collection: Variables,
    pub environment: Variables,
    pub resolved: Variables,
    pub local: Variables,
    pub environment_active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptInfo {
    pub request_name: String,
    pub request_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarScope {
    Environment,
    Collection,
    Global,
    Local,
}

/// A variable a script set (`Some`) or unset (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarWrite {
    pub scope: VarScope,
    pub key: String,
    pub value: Option<String>,
}

/// A script that stopped: `code` is `script.error`, `script.timeout`, `script.memory` or
/// `script.cancelled`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub code: &'static str,
    pub owner: String,
    pub line: Option<u32>,
    pub message: String,
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(
                f,
                "{} in {} line {line}: {}",
                self.code, self.owner, self.message
            ),
            None => write!(f, "{} in {}: {}", self.code, self.owner, self.message),
        }
    }
}

impl std::error::Error for ScriptError {}

/// What a job produced; `request` is set by the pre-request phase only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptOutcome {
    pub request: Option<ScriptRequest>,
    pub writes: Vec<VarWrite>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<ConsoleScriptLog>,
    pub error: Option<ScriptError>,
    pub warnings: Vec<Diagnostic>,
}

/// A request a script sends with `pm.sendRequest`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendRequestSpec {
    pub url: String,
    pub method: String,
    pub headers: Vec<KeyValue>,
    pub body_raw: Option<String>,
}

/// What a script reaches outside its context.
pub trait Host {
    fn send_request(&mut self, req: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo>;
}

/// Runs every script of `job` in a fresh runtime and context.
pub fn run(
    job: &ScriptJob,
    _host: &mut dyn Host,
    limits: &Limits,
    _cancelled: &dyn Fn() -> bool,
) -> ScriptOutcome {
    let owner = job
        .scripts
        .first()
        .map(|s| s.owner.clone())
        .unwrap_or_default();
    let message = match rquickjs::Runtime::new() {
        Ok(runtime) => {
            runtime.set_memory_limit(limits.memory_bytes);
            "not implemented".to_owned()
        }
        Err(e) => e.to_string(),
    };
    ScriptOutcome {
        error: Some(ScriptError {
            code: "script.error",
            owner,
            line: None,
            message,
        }),
        ..ScriptOutcome::default()
    }
}
