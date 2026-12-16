//! Scripts of a send: the blocks of a request's collection → folders → request, their
//! jobs on the shared script pool, and what they change and report.

use std::collections::BTreeSet;
use std::num::NonZero;
use std::sync::mpsc;

use sendrook_model::{
    Body, Diagnostic, ErrorInfo, Extra, Id, RawLang, Request, RequestEdit, Response, Scripts,
    SecretScope, SendContext, Variable, Variables, url,
};
use sendrook_script::{
    Host, Limits, Phase, Pool, ScriptError, ScriptJob, ScriptOutcome, ScriptRequest,
    ScriptResponse, ScriptSource, SendRequestSpec, VarScope, VarWrite,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::console::scrub_warnings;
use crate::console_redact::Secrets;
use crate::vars::{Ancestry, SendFiles, ancestry_of, effective_env};
use crate::{CancellationToken, Engine, EngineError};
use sendrook_storage::secret_key;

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

/// Applies the `pm.variables` writes of a job to `local`; the other layers are applied
/// by [`Engine::apply_writes`].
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

type Reply = mpsc::Sender<Result<ScriptResponse, ErrorInfo>>;

/// `pm.sendRequest` from a script thread: the request goes to the async side of the
/// send ([`Engine::run_job`]), which sends it and answers while the script waits.
struct ChannelHost(UnboundedSender<(SendRequestSpec, Reply)>);

impl Host for ChannelHost {
    fn send_request(&mut self, spec: SendRequestSpec) -> Result<ScriptResponse, ErrorInfo> {
        let gone = || ErrorInfo {
            code: "script.error".into(),
            message: "the send of this script has ended".into(),
            detail: Default::default(),
        };
        let (reply, answer) = mpsc::channel();
        if self.0.send((spec, reply)).is_err() {
            return Err(gone());
        }
        answer.recv().unwrap_or_else(|_| Err(gone()))
    }
}

impl Engine {
    /// Runs `job` of a send of request `id` on the script pool (started on first use)
    /// under the configured limits, sending its `pm.sendRequest` requests meanwhile.
    pub(crate) async fn run_job(
        &self,
        job: ScriptJob,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
    ) -> ScriptOutcome {
        let limits = self.shared.options.script_limits;
        let pool = self.shared.script_pool.get_or_init(|| {
            Pool::new(std::thread::available_parallelism().map_or(1, NonZero::get))
        });
        let owner = job.scripts.first().map(|s| s.owner.clone());
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        let (sends, mut requests) = unbounded_channel();
        let stop = cancel.clone();
        pool.execute(Box::new(move || {
            let mut host = ChannelHost(sends);
            let out = sendrook_script::run(&job, &mut host, &limits, &|| stop.is_cancelled());
            let _ = tx.send(out);
        }));
        let out = loop {
            tokio::select! {
                out = &mut rx => break out,
                Some((spec, reply)) = requests.recv() => {
                    let _ = reply.send(self.script_send(id, ctx, spec, cancel).await);
                }
            }
        };
        out.unwrap_or_else(|_| ScriptOutcome {
            error: Some(ScriptError {
                code: "script.error",
                owner: owner.unwrap_or_default(),
                line: None,
                message: "the script stopped unexpectedly".into(),
            }),
            ..ScriptOutcome::default()
        })
    }

    /// The values `writes` of a script phase of a send of `id` give to secret rows: of
    /// the environment `ctx` sends under, of its collection or the globals. They must
    /// not show in what the send keeps, applied or not.
    pub(crate) async fn secret_writes(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        writes: &[VarWrite],
    ) -> Result<Vec<String>, EngineError> {
        let set = |w: &&VarWrite| w.scope != VarScope::Local && w.value.is_some();
        if !writes.iter().any(|w| set(&w)) {
            return Ok(Vec::new());
        }
        let s = self.session().await?;
        let ws = &s.workspace;
        let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
        let env = effective_env(ws, ctx, files)
            .and_then(|env| ws.environments.iter().find(|e| e.id == env));
        let secret = |rows: &[Variable], key: &str| rows.iter().any(|r| r.secret && r.key == key);
        Ok((writes.iter().filter(set))
            .filter(|w| match w.scope {
                VarScope::Environment => env.is_some_and(|e| secret(&e.variables, &w.key)),
                VarScope::Collection => secret(&anc.collection.variables, &w.key),
                VarScope::Global => secret(&ws.variables, &w.key),
                VarScope::Local => false,
            })
            .filter_map(|w| w.value.clone())
            .collect())
    }

    /// Applies the non-local `writes` of one script phase of a send of `id`, in memory
    /// or on this machine only, never in the workspace files:
    /// collection and global values to the session overlay; environment values of the
    /// environment `ctx` sends under to `local.yaml` `env_values` (unset = removed),
    /// those of its secret rows to the secret store, with one `vars_revision` bump and
    /// one vars event; with `script_writes_in_memory`, environment values go to the
    /// session overlay too (secret rows stay secret). Without an environment its writes
    /// are dropped and the returned warning `script.no_environment` names `location`.
    pub(crate) async fn apply_writes(
        &self,
        id: Id,
        ctx: &SendContext,
        writes: &[VarWrite],
        location: &str,
    ) -> Result<Option<Diagnostic>, EngineError> {
        if writes.iter().all(|w| w.scope == VarScope::Local) {
            return Ok(None);
        }
        let files = self.send_files().await?;
        let mut s = self.session().await?;
        let collection = (ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?)
            .collection
            .id;
        let mut env_writes = Vec::new();
        for w in writes {
            let (key, value) = (w.key.clone(), w.value.clone());
            match w.scope {
                VarScope::Collection => {
                    let values = s.script_vars.collections.entry(collection).or_default();
                    values.insert(key, value);
                }
                VarScope::Global => {
                    s.script_vars.globals.insert(key, value);
                }
                VarScope::Environment => env_writes.push((key, value)),
                VarScope::Local => {}
            }
        }
        if env_writes.is_empty() {
            return Ok(None);
        }
        let Some(env) = effective_env(&s.workspace, ctx, &files) else {
            let message = format!(
                "the script in {location} set environment variables, but no environment is selected"
            );
            let warning = Diagnostic::new("script.no_environment", message);
            return Ok(Some(warning.arg("location", location)));
        };
        if self.shared.options.script_writes_in_memory {
            let values = s.script_vars.environments.entry(env).or_default();
            values.extend(env_writes);
            s.vars_revision += 1;
            self.publish_vars(&s);
            return Ok(None);
        }
        let secret_rows: BTreeSet<&str> = (s.workspace.environments.iter())
            .filter(|e| e.id == env)
            .flat_map(|e| e.variables.iter().filter(|v| v.secret))
            .map(|v| v.key.as_str())
            .collect();
        let scope = SecretScope::Environment { id: env };
        let (secrets, values): (Vec<_>, Vec<_>) =
            (env_writes.into_iter()).partition(|(key, _)| secret_rows.contains(key.as_str()));
        let secrets: Vec<(String, Option<String>)> = (secrets.into_iter())
            .map(|(key, value)| (secret_key(&s.workspace.id, &scope, &key), value))
            .collect();
        let (store, root) = (self.secret_store(&s.root), s.root.clone());
        let (secrets, env_values) = self
            .blocking(move || {
                for (key, value) in &secrets {
                    match value {
                        Some(v) => store.set(key, v)?,
                        None => store.delete(key)?,
                    }
                }
                if values.is_empty() {
                    return Ok::<_, EngineError>((secrets, None));
                }
                let mut local = sendrook_workspace::read_local(&root)?;
                let current = local.env_values.entry(env).or_default();
                for (key, value) in values {
                    match value {
                        Some(v) => current.insert(key, v),
                        None => current.remove(&key),
                    };
                }
                if current.is_empty() {
                    local.env_values.remove(&env);
                }
                sendrook_workspace::write_local(&root, &local)?;
                Ok((secrets, Some(local.env_values)))
            })
            .await??;
        if let Some(env_values) = env_values {
            s.env_values = env_values;
        }
        s.vars_revision += 1;
        let revision = s.vars_revision;
        for (key, value) in secrets {
            s.secrets.put(revision, key, value);
        }
        self.publish_vars(&s);
        Ok(None)
    }
}
