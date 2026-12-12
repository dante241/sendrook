//! Scripts of a send: the blocks of a request's collection → folders → request, their
//! jobs on the shared script pool, and what they change and report.

use std::num::NonZero;

use sendrook_model::{
    Body, Diagnostic, ErrorInfo, Extra, RawLang, Request, RequestEdit, Response, Scripts,
    Variables, url,
};
use sendrook_script::{
    Host, Limits, Phase, Pool, ScriptError, ScriptJob, ScriptOutcome, ScriptRequest,
    ScriptResponse, ScriptSource, SendRequestSpec, VarScope, VarWrite,
};

use crate::console::scrub_warnings;
use crate::console_redact::Secrets;
use crate::vars::Ancestry;
use crate::{CancellationToken, Engine};

/// The non-empty blocks of a request and of the collection and folders above it, in
/// run order (collection first), each with its location as owner.
#[derive(Default)]
pub(crate) struct Blocks {
    pub(crate) pre: Vec<ScriptSource>,
    pub(crate) post: Vec<ScriptSource>,
}

impl Blocks {
    pub(crate) fn of(anc: &Ancestry, request: &Request) -> Blocks {
        let mut blocks = Blocks::default();
        let mut owner = anc.collection.name.clone();
        blocks.push(&owner, &anc.collection.scripts);
        for folder in &anc.folders {
            owner = location(&owner, &folder.name);
            blocks.push(&owner, &folder.scripts);
        }
        blocks.push(&location(&owner, &request.name), &request.scripts);
        blocks
    }

    fn push(&mut self, owner: &str, scripts: &Scripts) {
        for (code, list) in [
            (&scripts.pre_request, &mut self.pre),
            (&scripts.post_response, &mut self.post),
        ] {
            if !code.is_empty() {
                list.push(ScriptSource {
                    owner: owner.to_owned(),
                    code: code.clone(),
                });
            }
        }
    }

    pub(crate) fn count(&self) -> u32 {
        (self.pre.len() + self.post.len()) as u32
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pre.is_empty() && self.post.is_empty()
    }
}

/// `"<collection> / <folder> / <request>"`; a request attached to no collection is
/// named alone.
fn location(above: &str, name: &str) -> String {
    match above.is_empty() {
        true => name.to_owned(),
        false => format!("{above} / {name}"),
    }
}

/// The request as `pm.request` sees it: URL with its enabled query, raw body if any.
pub(crate) fn script_request(request: &Request) -> ScriptRequest {
    ScriptRequest {
        url: url::compose_url(&request.url, &request.params),
        method: request.method.clone(),
        headers: request.headers.clone(),
        body_raw: match &request.body {
            Body::Raw { text, .. } => Some(text.clone()),
            _ => None,
        },
    }
}

/// Applies what the pre-request scripts changed (`after` against `before`) to the
/// working copy `request`.
pub(crate) fn apply_request(request: &mut Request, before: &ScriptRequest, after: ScriptRequest) {
    if after.url != before.url {
        request.apply(RequestEdit::Url(after.url));
    }
    request.method = after.method;
    request.headers = after.headers;
    if after.body_raw != before.body_raw {
        match (&mut request.body, after.body_raw) {
            (Body::Raw { text, .. }, Some(raw)) => *text = raw,
            (_, Some(raw)) => {
                request.body = Body::Raw {
                    lang: RawLang::Text,
                    text: raw,
                    extra: Extra::new(),
                }
            }
            (_, None) => request.body = Body::None,
        }
    }
}

/// Applies the `pm.variables` writes of a job to `local`; writes to other layers are
/// not kept yet.
pub(crate) fn apply_locals(local: &mut Variables, writes: &[VarWrite]) {
    for w in writes.iter().filter(|w| w.scope == VarScope::Local) {
        match &w.value {
            Some(v) => local.insert(w.key.clone(), v.clone()),
            None => local.remove(&w.key),
        };
    }
}

/// The response as `pm.response` sees it, with the first bytes of its body.
pub(crate) fn script_response(response: &Response, body: Vec<u8>) -> ScriptResponse {
    ScriptResponse {
        code: response.status,
        status: response.reason.clone(),
        headers: response.headers.clone(),
        truncated: response.size.body > body.len() as u64,
        body,
        response_time_ms: response.timing.total / 1000,
    }
}

/// Args of a script error: `phase`, `location`, `message`, `line`, and the limit it
/// hit (`limit_ms`, `limit_mb`).
pub(crate) fn error_args(
    e: &ScriptError,
    phase: Phase,
    limits: &Limits,
) -> Vec<(&'static str, String)> {
    let mut pairs = vec![
        ("phase", phase.event_name().to_owned()),
        ("location", e.owner.clone()),
        ("message", e.message.clone()),
    ];
    if let Some(line) = e.line {
        pairs.push(("line", line.to_string()));
    }
    match e.code {
        "script.timeout" => pairs.push(("limit_ms", limits.timeout_ms.to_string())),
        "script.memory" => pairs.push(("limit_mb", (limits.memory_bytes >> 20).to_string())),
        _ => {}
    }
    pairs
}

/// A post-response script error as a warning of the send.
pub(crate) fn warning(e: &ScriptError, limits: &Limits) -> Diagnostic {
    (error_args(e, Phase::Test, limits).into_iter())
        .fold(Diagnostic::new(e.code, e.to_string()), |d, (k, v)| {
            d.arg(k, v)
        })
}

/// The warning of a send whose `count` script blocks did not run.
pub(crate) fn skipped(count: u32) -> Diagnostic {
    Diagnostic::new(
        "script.skipped_untrusted",
        format!("{count} scripts did not run: the workspace is not trusted"),
    )
    .arg("count", count.to_string())
}

/// Masks `secrets` in the test names and errors, logs, error and warnings of `out`.
pub(crate) fn redact(out: &mut ScriptOutcome, secrets: &Secrets) {
    for t in &mut out.tests {
        secrets.scrub_in_place(&mut t.name);
        if let Some(e) = &mut t.error {
            secrets.scrub_in_place(e);
        }
    }
    for log in &mut out.logs {
        secrets.scrub_in_place(&mut log.text);
    }
    if let Some(e) = &mut out.error {
        secrets.scrub_in_place(&mut e.message);
    }
    scrub_warnings(&mut out.warnings, secrets);
}

/// `pm.sendRequest` is not available yet: every call fails.
struct NoHost;

impl Host for NoHost {
    fn send_request(&mut self, _: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo> {
        Err(ErrorInfo {
            code: "script.error".into(),
            message: "pm.sendRequest is not available".into(),
            detail: Default::default(),
        })
    }
}

impl Engine {
    /// Runs `job` on the script pool (started on first use) under the configured limits.
    pub(crate) async fn run_job(
        &self,
        job: ScriptJob,
        cancel: &CancellationToken,
    ) -> ScriptOutcome {
        let limits = self.shared.options.script_limits;
        let pool = self.shared.script_pool.get_or_init(|| {
            Pool::new(std::thread::available_parallelism().map_or(1, NonZero::get))
        });
        let owner = job.scripts.first().map(|s| s.owner.clone());
        let (tx, rx) = tokio::sync::oneshot::channel();
        let cancel = cancel.clone();
        pool.execute(Box::new(move || {
            let out = sendrook_script::run(&job, &mut NoHost, &limits, &|| cancel.is_cancelled());
            let _ = tx.send(out);
        }));
        rx.await.unwrap_or_else(|_| ScriptOutcome {
            error: Some(ScriptError {
                code: "script.error",
                owner: owner.unwrap_or_default(),
                line: None,
                message: "the script stopped unexpectedly".into(),
            }),
            ..ScriptOutcome::default()
        })
    }
}
