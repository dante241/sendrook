//! Collection runner: sends every request of a target in order, per iteration.

use std::collections::HashSet;
use std::path::Path;
use std::sync::PoisonError;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sendrook_model::{
    Diagnostic, EnvironmentSelection, Id, Item, IterationInfo, LoadTargetRequest, PromptField,
    RunEvent, RunHeader, RunItem, RunIteration, RunOptions, RunOutcome, RunPlan, RunPlanItem,
    RunReport, RunTarget, RunTargetInfo, RunTargetKind, RunTotals, SendContext, UntrustedScripts,
    Variables, Workspace,
};
use sendrook_workspace::MANIFEST;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::chain;
use crate::config::active_env;
use crate::console_redact::{Secrets, redact_exchange, url};
use crate::drafts::current;
use crate::scripts::Blocks;
use crate::send::{ExecutionResult, Ran, skipped_kind};
use crate::vars::{SendFiles, ancestry_of};
use crate::{CancellationToken, Engine, EngineError, Session, root_of};
use sendrook_storage::SecretError;

/// Separator of the names in a target label.
const LABEL_SEPARATOR: &str = " › ";

/// A node of the workspace tree, in tree order.
#[derive(Clone)]
pub(crate) struct Node {
    pub(crate) id: Id,
    kind: RunTargetKind,
    pub(crate) name: String,
    /// Collection and folders above the node, outermost first.
    ancestors: Vec<Id>,
    /// `"<collection> / <folder…> / <name>"`.
    path: String,
    /// Method and URL as stored (requests only).
    pub(crate) method: String,
    pub(crate) url: String,
    /// The `kind` arg of a request runs, load tests and monitors skip (see
    /// [`skipped_kind`]); `None` for collections, folders and sent requests.
    skip: Option<&'static str>,
}

impl Node {
    /// A request that is neither HTTP nor a GraphQL query or mutation (WebSocket, SSE,
    /// gRPC, MCP, Socket.IO, GraphQL subscription): runs, load tests and monitors skip it.
    pub(crate) fn is_skipped(&self) -> bool {
        self.skip.is_some()
    }

    /// The `run.kind_skipped` warning of a skipped request.
    pub(crate) fn kind_skipped(&self) -> Option<Diagnostic> {
        let kind = self.skip?;
        let message = format!("{} is a {kind} request and is skipped", self.name);
        Some(Diagnostic::new("run.kind_skipped", message).arg("kind", kind))
    }
}

/// The requests of `nodes` a run, load test or monitor sends.
pub(crate) fn sendable(nodes: &[Node]) -> Vec<Node> {
    (nodes.iter())
        .filter(|n| !n.is_skipped())
        .cloned()
        .collect()
}

fn tree(ws: &Workspace) -> Vec<Node> {
    fn walk(items: &[Item], ancestors: &mut Vec<Id>, path: &str, out: &mut Vec<Node>) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    let path = format!("{path} / {}", f.name);
                    out.push(Node {
                        id: f.id,
                        kind: RunTargetKind::Folder,
                        name: f.name.clone(),
                        ancestors: ancestors.clone(),
                        path: path.clone(),
                        method: String::new(),
                        url: String::new(),
                        skip: None,
                    });
                    ancestors.push(f.id);
                    walk(&f.items, ancestors, &path, out);
                    ancestors.pop();
                }
                Item::Request(r) => out.push(Node {
                    id: r.id,
                    kind: RunTargetKind::Request,
                    name: r.name.clone(),
                    ancestors: ancestors.clone(),
                    path: format!("{path} / {}", r.name),
                    method: r.method.clone(),
                    url: r.url.clone(),
                    skip: skipped_kind(r),
                }),
            }
        }
    }
    let mut out = Vec::new();
    for c in &ws.collections {
        out.push(Node {
            id: c.id,
            kind: RunTargetKind::Collection,
            name: c.name.clone(),
            ancestors: vec![],
            path: c.name.clone(),
            method: String::new(),
            url: String::new(),
            skip: None,
        });
        walk(&c.items, &mut vec![c.id], &c.name, &mut out);
    }
    out
}

/// What a run sends, decided before the first send.
struct Plan {
    target: RunTargetInfo,
    environment: Option<String>,
    /// Requests to send, in run order.
    requests: Vec<Node>,
}

/// What a load test of a target sends, decided before the first send.
pub struct LoadPrepared {
    pub info: RunTargetInfo,
    /// The sendable requests of the target, in run order, URLs redacted.
    pub requests: Vec<LoadTargetRequest>,
    pub environment: Option<String>,
    /// The requests a send of each request goes out with: its `response(…)`
    /// dependencies, then itself, each once.
    pub sent: Vec<Id>,
    /// Whether any of `sent` (or its collection and folders) holds a script.
    pub scripted: bool,
    /// The requests of the target whose kind a run skips.
    pub skipped: Vec<Diagnostic>,
}

/// The requests a send of each of `nodes` goes out with: its `response(…)`
/// dependencies that would be sent, then itself, each once.
fn sent_ids(s: &Session, nodes: &[Node], ctx: &SendContext, files: &SendFiles) -> Vec<Id> {
    let mut ids = Vec::new();
    for n in nodes {
        // A chain that cannot be planned fails at its send.
        let deps = chain::plan(s, n.id, ctx, files)
            .map(|p| p.sends)
            .unwrap_or_default();
        for id in deps.into_iter().map(|(d, _)| d).chain([n.id]) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Whether requests `ids` (or their collection and folders) hold any script.
fn has_scripts(s: &Session, ids: &[Id]) -> Result<bool, EngineError> {
    for &id in ids {
        let anc = ancestry_of(s, id).ok_or(EngineError::NotFound(id))?;
        if Blocks::of(&anc, &current(s, id)?.request).count() > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `error` as a diagnostic, its message and args with `secrets` masked.
pub fn diagnostic(error: &EngineError, secrets: &Secrets) -> Diagnostic {
    let mut d = Diagnostic {
        code: error.code().into(),
        args: error.args(),
        message: error.to_string(),
    };
    scrub_diagnostic(&mut d, secrets);
    d
}

fn scrub_diagnostic(d: &mut Diagnostic, secrets: &Secrets) {
    secrets.scrub_in_place(&mut d.message);
    for v in d.args.values_mut() {
        secrets.scrub_in_place(v);
    }
}

/// A post-response script failure: the item's error, though the response came back.
fn is_test_script_error(d: &Diagnostic) -> bool {
    matches!(
        d.code.as_str(),
        "script.error" | "script.timeout" | "script.memory"
    ) && d.args.get("phase").map(String::as_str) == Some("test")
}

/// Errors after which no later send of the run can succeed either.
pub fn stops_run(e: &EngineError) -> bool {
    matches!(
        e,
        EngineError::Strict { .. }
            | EngineError::PromptRequired(_)
            | EngineError::Secret(SecretError::Locked)
    )
}

fn outcome(item: &RunItem) -> RunOutcome {
    if item.error.is_some() {
        RunOutcome::Error
    } else if item.tests.iter().any(|t| !t.passed) {
        RunOutcome::Failed
    } else {
        RunOutcome::Passed
    }
}

fn add(totals: &mut RunTotals, item: &RunItem) {
    totals.requests += 1;
    match item.outcome {
        RunOutcome::Passed => totals.passed += 1,
        RunOutcome::Failed => totals.failed += 1,
        RunOutcome::Error => totals.errors += 1,
    }
    for t in &item.tests {
        totals.tests += 1;
        if t.passed {
            totals.tests_passed += 1;
        } else {
            totals.tests_failed += 1;
        }
    }
}

/// Milliseconds since the Unix epoch; 0 before it.
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn micros(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_micros()).unwrap_or(u64::MAX)
}

/// Progress is best effort: a receiver that went away does not stop the run.
async fn emit(progress: &mpsc::Sender<RunEvent>, event: RunEvent) {
    let _ = progress.send(event).await;
}

impl Engine {
    /// Runs `target` with `options`, reporting progress on `progress`.
    pub async fn run_collection(
        &self,
        target: RunTarget,
        options: RunOptions,
        progress: mpsc::Sender<RunEvent>,
        cancel: CancellationToken,
    ) -> Result<RunReport, EngineError> {
        if options.iterations == Some(0) {
            return Err(EngineError::RunIterationsInvalid { value: 0 });
        }
        let plan = self.plan(target, &options).await?;
        let rows = options.data.as_ref().map_or(&[][..], |d| &d.rows[..]);
        let count = options
            .iterations
            .unwrap_or_else(|| u32::try_from(rows.len()).unwrap_or(u32::MAX).max(1));
        let per_iteration = u32::try_from(plan.requests.len()).unwrap_or(u32::MAX);
        let planned = count.saturating_mul(per_iteration);

        let started_unix_ms = unix_ms();
        let started = Instant::now();
        let mut report = RunReport {
            target: plan.target,
            environment: plan.environment,
            iteration_count: count,
            data_file: options.data.as_ref().map(|d| d.name.clone()),
            data_rows: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            delay_ms: options.delay_ms,
            stop_on_failure: options.stop_on_failure,
            request_ids: plan.requests.iter().map(|n| n.id).collect(),
            started_unix_ms,
            finished_unix_ms: started_unix_ms,
            duration_us: 0,
            iterations: Vec::new(),
            totals: RunTotals::default(),
            cancelled: false,
            stopped: false,
            error: None,
        };
        emit(&progress, RunEvent::Started { total: planned }).await;

        let delay = Duration::from_millis(options.delay_ms);
        let mut first = true;
        for index in 0..count {
            let data: Variables = match rows.len() {
                0 => Variables::default(),
                n => rows[(index as usize).min(n - 1)].clone(),
            };
            let iteration_started = Instant::now();
            let mut iteration = RunIteration {
                index,
                data,
                duration_us: 0,
                items: Vec::new(),
            };
            let mut halt = false;
            for (position, node) in plan.requests.iter().enumerate() {
                // Not sent and not counted in `requests`: it shows as `skipped`.
                if node.is_skipped() {
                    iteration.items.push(skipped_item(node));
                    continue;
                }
                if !first && !delay.is_zero() {
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        () = cancel.cancelled() => {}
                    }
                }
                first = false;
                if cancel.is_cancelled() {
                    report.cancelled = true;
                    halt = true;
                    break;
                }
                let position = u32::try_from(position).unwrap_or(u32::MAX);
                emit(
                    &progress,
                    RunEvent::RequestStarted {
                        iteration: index,
                        index: position,
                        request_id: node.id,
                        name: node.name.clone(),
                    },
                )
                .await;
                let ctx = SendContext {
                    data: iteration.data.clone(),
                    iteration: Some(IterationInfo { index, count }),
                    ..options.context.clone()
                };
                let Some((item, stop)) = self.send_item(node, ctx, &cancel).await else {
                    report.cancelled = true;
                    halt = true;
                    break;
                };
                add(&mut report.totals, &item);
                let failed = item.outcome != RunOutcome::Passed;
                iteration.items.push(item.clone());
                emit(
                    &progress,
                    RunEvent::RequestDone {
                        iteration: index,
                        index: position,
                        item,
                    },
                )
                .await;
                if let Some(error) = stop {
                    report.error = Some(error);
                    halt = true;
                    break;
                }
                if options.stop_on_failure && failed {
                    report.stopped = true;
                    halt = true;
                    break;
                }
            }
            // An iteration stopped before its first send is left out; every iteration in
            // the report is closed by its `IterationDone`.
            if halt && iteration.items.is_empty() {
                break;
            }
            iteration.duration_us = micros(iteration_started);
            report.iterations.push(iteration);
            emit(&progress, RunEvent::IterationDone { iteration: index }).await;
            if halt {
                break;
            }
        }

        // A cancel during the last send's post-response phase still cancels the run.
        report.cancelled |= cancel.is_cancelled();
        report.totals.skipped = planned.saturating_sub(report.totals.requests);
        report.finished_unix_ms = unix_ms();
        report.duration_us = micros(started);
        emit(
            &progress,
            RunEvent::Finished {
                totals: report.totals,
                cancelled: report.cancelled,
            },
        )
        .await;
        Ok(report)
    }

    /// One send of a run as its report item, with the error that stops the run, if any;
    /// `None` when cancelled. The item shows no response body and no secret.
    async fn send_item(
        &self,
        node: &Node,
        ctx: SendContext,
        cancel: &CancellationToken,
    ) -> Option<(RunItem, Option<Diagnostic>)> {
        let mut ran = Ran::default();
        let result = self
            .run(node.id, ctx, cancel.child_token(), None, &mut ran)
            .await;
        let mut secrets = Secrets::of(&ran.secrets);
        let url = url(&node.url, &mut secrets).0;
        let mut item = RunItem {
            request_id: node.id,
            name: node.name.clone(),
            path: node.path.clone(),
            method: node.method.clone(),
            url,
            status: None,
            reason: None,
            elapsed_us: 0,
            outcome: RunOutcome::Passed,
            response_headers: Vec::new(),
            timing: None,
            tests: Vec::new(),
            warnings: Vec::new(),
            script_logs: Vec::new(),
            sent: None,
            error: None,
        };
        let mut stop = None;
        match result {
            Ok(ExecutionResult::Cancelled) => return None,
            Ok(ExecutionResult::Completed {
                response,
                sent,
                warnings,
                tests,
                script_logs,
            }) => {
                let exchange = redact_exchange(&mut secrets, &sent, &response.headers);
                item.method = exchange.sent.method.clone();
                item.url = exchange.sent.url.clone();
                item.status = Some(response.status);
                item.reason = Some(response.reason.clone());
                item.elapsed_us = response.timing.total;
                item.response_headers = (exchange.response_headers.into_iter())
                    .map(|(name, value)| RunHeader { name, value })
                    .collect();
                item.timing = Some(response.timing.clone());
                item.sent = Some(exchange.sent);
                self.discard(response).await;
                item.tests = tests;
                item.warnings = warnings;
                item.script_logs = script_logs;
                for d in &mut item.warnings {
                    scrub_diagnostic(d, &secrets);
                }
                for log in &mut item.script_logs {
                    secrets.scrub_in_place(&mut log.text);
                }
                for t in &mut item.tests {
                    crate::assertions::mask_test(t, &secrets);
                }
                item.error = (item.warnings.iter())
                    .find(|d| is_test_script_error(d))
                    .cloned();
            }
            Err(e) => {
                let error = diagnostic(&e, &secrets);
                if stops_run(&e) {
                    stop = Some(error.clone());
                }
                item.error = Some(error);
            }
        }
        item.outcome = outcome(&item);
        Some((item, stop))
    }

    /// What a run of `target` would send, in run order, and the target's path.
    pub async fn run_plan(&self, target: RunTarget) -> Result<RunPlan, EngineError> {
        let s = self.session().await?;
        let (info, requests) = select(&s, target, &RunOptions::default())?;
        let target_path = match info.kind {
            RunTargetKind::Workspace => ".".to_owned(),
            kind => self.target_path(info.id, kind)?,
        };
        let items = (requests.into_iter())
            .map(|n| {
                Ok(RunPlanItem {
                    id: n.id,
                    method: current(&s, n.id)?.request.method,
                    name: n.name,
                    path: n.path,
                })
            })
            .collect::<Result<_, EngineError>>()?;
        Ok(RunPlan { target_path, items })
    }

    /// The checks of a load test of `target` that read the workspace, nothing sent:
    /// target and environment, prompts; then what it sends.
    pub async fn load_prepare(
        &self,
        target: RunTarget,
        opts: &RunOptions,
        ctx: &SendContext,
    ) -> Result<LoadPrepared, EngineError> {
        let files = self.send_files().await?;
        let s = self.session().await?;
        let (info, all) = select(&s, target, opts)?;
        let skipped = all.iter().filter_map(Node::kind_skipped).collect();
        let nodes = sendable(&all);
        let environment = environment(&s, opts)?;
        let missing = prompts(&s, &nodes, ctx, &files);
        if !missing.is_empty() {
            return Err(EngineError::PromptRequired(missing));
        }
        let sent = sent_ids(&s, &nodes, ctx, &files);
        let scripted = has_scripts(&s, &sent)?;
        drop(s);
        let requests = (nodes.into_iter())
            .map(|n| LoadTargetRequest {
                id: n.id,
                name: n.name,
                method: n.method,
                url: url(&n.url, &mut Secrets::default()).0,
            })
            .collect();
        Ok(LoadPrepared {
            info,
            requests,
            environment,
            sent,
            scripted,
            skipped,
        })
    }

    /// The file of request `id`, or the folder holding the meta file of collection or
    /// folder `id`: relative to the workspace root, `/`-separated.
    fn target_path(&self, id: Id, kind: RunTargetKind) -> Result<String, EngineError> {
        let paths = self.paths.read().unwrap_or_else(PoisonError::into_inner);
        let (_, index) = paths.as_ref().ok_or(EngineError::NoWorkspace)?;
        let file = index.path(id).ok_or(EngineError::NotFound(id))?;
        let path = match kind {
            RunTargetKind::Request => file,
            _ => file.parent().unwrap_or(file),
        };
        let parts: Vec<_> = path
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect();
        Ok(parts.join("/"))
    }

    /// The checks of a run that need the user before anything is sent: target and
    /// environment, unanswered prompt variables, untrusted scripts.
    pub async fn run_preflight(
        &self,
        target: &RunTarget,
        options: &RunOptions,
    ) -> Result<(), EngineError> {
        let files = self.send_files().await?;
        let s = self.session().await?;
        let (_, requests) = select(&s, *target, options)?;
        environment(&s, options)?;
        // The first iteration's data row covers prompt variables of the same name.
        let ctx = SendContext {
            data: (options.data.as_ref())
                .and_then(|d| d.rows.first().cloned())
                .unwrap_or_default(),
            ..options.context.clone()
        };
        let requests = sendable(&requests);
        let missing = prompts(&s, &requests, &ctx, &files);
        if !missing.is_empty() {
            return Err(EngineError::PromptRequired(missing));
        }
        if options.context.untrusted_scripts == UntrustedScripts::Ask {
            self.gate_scripts(&s, &requests, &options.context, &files)?;
        }
        Ok(())
    }

    /// The target, environment and requests of a run; every check that must fail before
    /// the first send.
    async fn plan(&self, target: RunTarget, options: &RunOptions) -> Result<Plan, EngineError> {
        let files = if options.context.untrusted_scripts == UntrustedScripts::Ask {
            Some(self.send_files().await?)
        } else {
            None
        };
        let s = self.session().await?;
        let (target, requests) = select(&s, target, options)?;
        let environment = environment(&s, options)?;
        if let Some(files) = &files {
            self.gate_scripts(&s, &sendable(&requests), &options.context, files)?;
        }
        Ok(Plan {
            target,
            environment,
            requests,
        })
    }

    /// Fails with the trust gate of `Ask` when the scripts of `requests` would run,
    /// dependencies included, as `Engine::run` counts them.
    fn gate_scripts(
        &self,
        s: &Session,
        requests: &[Node],
        ctx: &SendContext,
        files: &SendFiles,
    ) -> Result<(), EngineError> {
        // A chain that cannot be planned fails at its send.
        let mut blocks = 0;
        for n in requests {
            let deps = chain::plan(s, n.id, ctx, files)
                .map(|p| p.sends)
                .unwrap_or_default();
            for id in deps.iter().map(|(d, _)| *d).chain([n.id]) {
                let anc = ancestry_of(s, id).ok_or(EngineError::NotFound(id))?;
                blocks += Blocks::of(&anc, &current(s, id)?.request).count();
            }
        }
        self.gate(s, blocks, UntrustedScripts::Ask)?;
        Ok(())
    }

    /// Sync wrapper over [`Engine::run_collection`]; refuses to run inside an async runtime.
    pub fn run_collection_blocking(
        &self,
        target: RunTarget,
        options: RunOptions,
        progress: mpsc::Sender<RunEvent>,
        cancel: CancellationToken,
    ) -> Result<RunReport, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle
            .block_on(self.run_collection(target, options, progress, cancel))
    }

    /// The run target `path` holds: a workspace folder (opened), or a collection, folder
    /// or request (as [`Engine::open_item_path`]).
    pub fn open_run_path(&self, path: &Path) -> Result<RunTarget, EngineError> {
        if path.is_dir() && path.join(MANIFEST).is_file() {
            let root = root_of(path);
            let opened = sendrook_workspace::open(&root)?;
            self.set_session(
                &mut *self.session_slot_sync()?,
                Session::new(root, opened, None),
            );
            return Ok(RunTarget::Workspace);
        }
        match self.open_item_path(path) {
            Ok(id) => Ok(RunTarget::Item(id)),
            Err(EngineError::ExportNotAnItem { .. }) => Err(EngineError::RunNotATarget {
                path: path.display().to_string(),
            }),
            Err(e) => Err(e),
        }
    }
}

/// The report item of a realtime request a run skips: nothing sent, one warning.
fn skipped_item(node: &Node) -> RunItem {
    RunItem {
        request_id: node.id,
        name: node.name.clone(),
        path: node.path.clone(),
        method: node.method.clone(),
        url: url(&node.url, &mut Secrets::default()).0,
        status: None,
        reason: None,
        elapsed_us: 0,
        outcome: RunOutcome::Passed,
        response_headers: Vec::new(),
        timing: None,
        tests: Vec::new(),
        warnings: node.kind_skipped().into_iter().collect(),
        script_logs: Vec::new(),
        sent: None,
        error: None,
    }
}

/// The unanswered prompt variables of `requests` and their dependencies, each once.
pub(crate) fn prompts(
    s: &Session,
    requests: &[Node],
    ctx: &SendContext,
    files: &SendFiles,
) -> Vec<PromptField> {
    let mut prompts: Vec<PromptField> = Vec::new();
    for n in requests {
        // A chain that cannot be planned fails at its send, as in the run.
        let Ok(plan) = chain::plan(s, n.id, ctx, files) else {
            continue;
        };
        for field in plan.prompts {
            if !prompts.iter().any(|p| p.key == field.key) {
                prompts.push(field);
            }
        }
    }
    prompts
}

/// The target and its requests in run order, filtered by `options.folders` and
/// `options.requests`.
pub(crate) fn select(
    s: &Session,
    target: RunTarget,
    options: &RunOptions,
) -> Result<(RunTargetInfo, Vec<Node>), EngineError> {
    let nodes = tree(&s.workspace);
    let (info, scope) = match target {
        RunTarget::Workspace => {
            let info = RunTargetInfo {
                kind: RunTargetKind::Workspace,
                id: s.workspace.id,
                name: s.workspace.name.clone(),
            };
            (info, None)
        }
        RunTarget::Item(id) => {
            let node = (nodes.iter())
                .find(|n| n.id == id)
                .ok_or(EngineError::NotFound(id))?;
            let info = RunTargetInfo {
                kind: node.kind,
                id,
                name: node.name.clone(),
            };
            (info, Some(id))
        }
    };
    let in_target = |n: &Node| scope.is_none_or(|id| n.id == id || n.ancestors.contains(&id));
    let mut requests: Vec<&Node> = (nodes.iter())
        .filter(|n| n.kind == RunTargetKind::Request && in_target(n))
        .collect();

    if !options.folders.is_empty() {
        let mut chosen = HashSet::new();
        for wanted in &options.folders {
            let name = wanted.trim();
            let found: Vec<Id> = (nodes.iter())
                .filter(|n| n.kind == RunTargetKind::Folder && in_target(n))
                .filter(|n| n.name.trim().to_lowercase() == name.to_lowercase())
                .map(|n| n.id)
                .collect();
            if found.is_empty() {
                return Err(EngineError::RunFolderNotFound { name: name.into() });
            }
            chosen.extend(found);
        }
        requests.retain(|n| n.ancestors.iter().any(|a| chosen.contains(a)));
    }

    if let Some(ids) = &options.requests {
        let mut seen = HashSet::new();
        let mut picked = Vec::new();
        for id in ids {
            if !seen.insert(*id) {
                continue;
            }
            let node = (requests.iter())
                .find(|n| n.id == *id)
                .ok_or(EngineError::RunRequestNotInTarget { id: *id })?;
            picked.push(*node);
        }
        requests = picked;
    }
    Ok((info, requests.into_iter().cloned().collect()))
}

/// Name of the environment a run with `options` uses, if any.
pub(crate) fn environment(
    s: &Session,
    options: &RunOptions,
) -> Result<Option<String>, EngineError> {
    let env = match &options.context.environment {
        EnvironmentSelection::None => None,
        EnvironmentSelection::Active => active_env(s),
        EnvironmentSelection::Id(id) => Some(*id),
    };
    env.map(|id| {
        (s.workspace.environments.iter())
            .find(|e| e.id == id)
            .map(|e| e.name.clone())
            .ok_or_else(|| EngineError::EnvNotFound(id.to_string()))
    })
    .transpose()
}

impl Engine {
    /// Names from the collection down to the target, joined with ` › `.
    pub fn target_label(&self, target: &RunTarget) -> Result<String, EngineError> {
        let slot = self.session_slot_sync()?;
        let session = slot.as_ref().ok_or(EngineError::NoWorkspace)?;
        label_in(&session.workspace, target)
    }

    /// [`Engine::target_label`] once the open session is free.
    pub async fn session_target_label(&self, target: &RunTarget) -> Result<String, EngineError> {
        let session = self.session().await?;
        label_in(&session.workspace, target)
    }
}

/// Label of `target` in `ws`: the workspace name, or the names from the collection down.
pub(crate) fn label_in(ws: &Workspace, target: &RunTarget) -> Result<String, EngineError> {
    fn walk<'a>(items: &'a [Item], id: Id, names: &mut Vec<&'a str>) -> bool {
        items.iter().any(|item| {
            let (item_id, name) = match item {
                Item::Folder(f) => (f.id, f.name.as_str()),
                Item::Request(r) => (r.id, r.name.as_str()),
            };
            names.push(name);
            let found =
                item_id == id || matches!(item, Item::Folder(f) if walk(&f.items, id, names));
            if !found {
                names.pop();
            }
            found
        })
    }
    let id = match target {
        RunTarget::Workspace => return Ok(ws.name.clone()),
        RunTarget::Item(id) => *id,
    };
    (ws.collections.iter())
        .find_map(|c| {
            let mut names = vec![c.name.as_str()];
            (c.id == id || walk(&c.items, id, &mut names)).then(|| names.join(LABEL_SEPARATOR))
        })
        .ok_or_else(|| EngineError::RunNotATarget {
            path: id.to_string(),
        })
}
