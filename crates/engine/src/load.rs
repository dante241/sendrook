//! Load test: many virtual users send a run target's requests for a while, and the
//! latencies, statuses and errors are summed per second.

mod metrics;
mod parse;
mod spec;

use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use sendrook_model::{
    Diagnostic, Id, LoadConfig, LoadEvent, LoadOptions, LoadPlan, LoadReport, LoadTargetRequest,
    RunOptions, RunTarget, SendContext,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::time::{Duration, Instant};
use url::{Host, Url};

use crate::chain;
use crate::console_redact::{self, Secrets};
use crate::drafts::current;
use crate::run::{Node, diagnostic, environment, prompts, select, sendable, stops_run, unix_ms};
use crate::scripts::Blocks;
use crate::send::{ExecutionResult, Ran, ScopeScripts, SendScope};
use crate::vars::{SendFiles, ancestry_of};
use crate::{CancellationToken, Engine, EngineError, Session, chart, cookies};

pub use metrics::{LoadSummary, Metrics, Sample, evaluate_thresholds, nearest_rank};
pub use parse::{parse_duration, parse_error_rate};
pub use spec::spec_config;

/// Most virtual users without `--no-limits`.
pub const MAX_VUS: u32 = 100;
/// Highest target requests per second without `--no-limits`.
pub const MAX_RPS: u32 = 500;
/// Longest duration without `--no-limits` (10 minutes).
pub const MAX_DURATION_MS: u64 = 600_000;
/// Virtual users when none are given.
pub const DEFAULT_VUS: u32 = 10;
/// Duration when none is given (30 seconds).
pub const DEFAULT_DURATION_MS: u64 = 30_000;
/// Most points of a chart series.
pub const MAX_POINTS: usize = 300;

/// Checks `config` for usable values, then against the caps (unless `no_limits`), each
/// in the order vus, rps, duration, ramp-up.
pub fn validate(config: &LoadConfig) -> Result<(), EngineError> {
    let invalid = |field: &str| {
        Err(EngineError::LoadInvalid {
            field: field.into(),
        })
    };
    if config.vus == 0 {
        return invalid("vus");
    }
    if config.rps == Some(0) {
        return invalid("rps");
    }
    if config.duration_ms == 0 {
        return invalid("duration");
    }
    if config.ramp_up_ms > config.duration_ms {
        return invalid("ramp_up");
    }
    if config.no_limits {
        return Ok(());
    }
    let capped = |field: &str, max: &str| {
        Err(EngineError::LoadCapExceeded {
            field: field.into(),
            max: max.into(),
        })
    };
    if config.vus > MAX_VUS {
        return capped("vus", &MAX_VUS.to_string());
    }
    if config.rps.is_some_and(|r| r > MAX_RPS) {
        return capped("rps", &MAX_RPS.to_string());
    }
    if config.duration_ms > MAX_DURATION_MS {
        return capped("duration", "10m");
    }
    Ok(())
}

/// The host of `url` when it is not a loopback host (`localhost`, `*.localhost`,
/// `127.0.0.0/8`, `::1`); `None` for a loopback host or a URL without a host.
fn remote_host(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    match url.host()? {
        Host::Domain(d) => {
            let d = d.to_ascii_lowercase();
            (d != "localhost" && !d.ends_with(".localhost")).then_some(d)
        }
        Host::Ipv4(ip) => (!ip.is_loopback()).then(|| ip.to_string()),
        Host::Ipv6(ip) => (!ip.is_loopback()).then(|| ip.to_string()),
    }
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

/// Progress is best effort: a receiver that went away does not stop the load.
async fn emit(progress: &mpsc::Sender<LoadEvent>, event: LoadEvent) {
    let _ = progress.send(event).await;
}

fn micros(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// One finished send of virtual user `vu`.
struct Done {
    vu: usize,
    result: Result<ExecutionResult, EngineError>,
    secrets: Vec<String>,
}

type Send1<'a> = Pin<Box<dyn Future<Output = Done> + Send + 'a>>;
type InFlight<'a> = Vec<Send1<'a>>;

/// The next send of `inflight` to finish, removed from it; pending while it is empty.
fn next_done<'a, 'b>(inflight: &'b mut InFlight<'a>) -> impl Future<Output = Done> + 'b {
    poll_fn(move |cx| {
        for i in 0..inflight.len() {
            if let Poll::Ready(done) = inflight[i].as_mut().poll(cx) {
                drop(inflight.swap_remove(i));
                return Poll::Ready(done);
            }
        }
        Poll::Pending
    })
}

/// What driving the virtual users measured.
struct Driven {
    metrics: Metrics,
    checks_passed: u32,
    checks_failed: u32,
    error: Option<Diagnostic>,
    cancelled: bool,
    elapsed_ms: u64,
}

/// The virtual users of one load test and their schedule.
struct Driver<'a> {
    engine: &'a Engine,
    ids: Vec<Id>,
    ctx: &'a SendContext,
    duration_ms: u64,
    /// Requests per second the pacer grants; `None` = each VU sends back to back.
    rate: Option<u64>,
    /// When VU `i` starts, in ms from the start (ascending).
    starts: Vec<u64>,
    /// One scope per VU: no console, its own jar, no scripts.
    scopes: Vec<SendScope>,
}

impl<'a> Driver<'a> {
    fn new(engine: &'a Engine, config: &LoadConfig, ids: Vec<Id>, ctx: &'a SendContext) -> Self {
        let vus = u64::from(config.vus);
        let rate = config.rps.or((!config.no_limits).then_some(MAX_RPS));
        Driver {
            engine,
            ids,
            ctx,
            duration_ms: config.duration_ms,
            rate: rate.map(u64::from),
            starts: (0..vus)
                .map(|i| config.ramp_up_ms * i / vus)
                .filter(|&t| t < config.duration_ms)
                .collect(),
            scopes: (0..vus)
                .map(|_| SendScope {
                    console: false,
                    jar: Some(cookies::fresh_jar()),
                    scripts: ScopeScripts::Skip,
                    body: None,
                })
                .collect(),
        }
    }

    /// VUs started before `ms`.
    fn active_at(&self, ms: u64) -> u32 {
        u32::try_from(self.starts.iter().filter(|&&t| t < ms).count()).unwrap_or(u32::MAX)
    }

    /// Whether the pacer grants permit `k` (at `k / rate` s): only before the end.
    fn permit_due(&self, k: u64, rate: u64, now_us: u64) -> bool {
        k * 1000 < self.duration_ms * rate && k * 1_000_000 / rate <= now_us
    }

    /// The send of `id` by VU `vu`, on its scope, cancelled with `cancel`.
    fn launch(&self, vu: usize, id: Id, cancel: &CancellationToken) -> Send1<'_> {
        let (ctx, token, scope) = (self.ctx.clone(), cancel.child_token(), &self.scopes[vu]);
        let engine = self.engine;
        Box::pin(async move {
            let mut ran = Ran::default();
            let result = engine
                .run_scoped(id, ctx, token, None, scope, &mut ran)
                .await;
            Done {
                vu,
                result,
                secrets: ran.secrets,
            }
        })
    }

    fn tick(&self, metrics: &mut Metrics, second: u64, end_ms: u64) -> LoadEvent {
        let close = ((second + 1) * 1000).min(end_ms);
        metrics.active(second * 1000, self.active_at(close));
        LoadEvent::Tick(metrics.bucket(u32::try_from(second).unwrap_or(u32::MAX)))
    }

    async fn run(&self, progress: &mpsc::Sender<LoadEvent>, cancel: &CancellationToken) -> Driven {
        let mut out = Driven {
            metrics: Metrics::new(),
            checks_passed: 0,
            checks_failed: 0,
            error: None,
            cancelled: false,
            elapsed_ms: 0,
        };
        let mut next_request = vec![0usize; self.scopes.len()];
        let mut idle: VecDeque<usize> = VecDeque::new();
        let (mut joined, mut permit, mut ticked) = (0usize, 0u64, 0u64);
        let (mut stopping, mut stopped_by_error) = (false, false);
        let mut last_event_ms: Option<u64> = None;
        let mut last_done_ms = 0u64;
        let mut inflight: InFlight<'_> = Vec::new();
        let start = Instant::now();
        if self.ids.is_empty() {
            out.elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            return out;
        }
        let base_ms = loop {
            let now_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
            let now_ms = now_us / 1000;
            while joined < self.starts.len() && self.starts[joined] <= now_ms {
                idle.push_back(joined);
                joined += 1;
            }
            stopping |= now_ms >= self.duration_ms;
            if stopping && inflight.is_empty() {
                break match stopped_by_error {
                    true => now_ms,
                    false => self.duration_ms.max(last_done_ms),
                };
            }
            while (ticked + 1) * 1000 <= now_ms {
                emit(progress, self.tick(&mut out.metrics, ticked, u64::MAX)).await;
                ticked += 1;
            }
            // Each VU sends the plan's requests in order, round after round.
            let mut send = |vu: usize| {
                let id = self.ids[next_request[vu]];
                next_request[vu] = (next_request[vu] + 1) % self.ids.len();
                self.launch(vu, id, cancel)
            };
            if !stopping {
                match self.rate {
                    Some(rate) => {
                        while self.permit_due(permit, rate, now_us) {
                            match idle.pop_front() {
                                Some(vu) => inflight.push(send(vu)),
                                None => {
                                    out.metrics.dropped(now_ms);
                                    last_event_ms = Some(now_ms);
                                }
                            }
                            permit += 1;
                        }
                    }
                    None => inflight.extend(idle.drain(..).map(send)),
                }
            }
            let mut wake_ms = (ticked + 1) * 1000;
            if !stopping {
                wake_ms = wake_ms.min(self.duration_ms);
                if let Some(&t) = self.starts.get(joined) {
                    wake_ms = wake_ms.min(t);
                }
            }
            let mut wake = start + Duration::from_millis(wake_ms);
            if let Some(rate) = self.rate.filter(|_| !stopping) {
                let at = start + Duration::from_micros(permit * 1_000_000 / rate);
                wake = wake.min(at);
            }
            tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    out.cancelled = true;
                    break u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                }
                done = next_done(&mut inflight), if !inflight.is_empty() => {
                    let at = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                    if self.finished(done.result, &done.secrets, at, &mut out).await {
                        last_event_ms = Some(at);
                        last_done_ms = at;
                    } else if out.error.is_some() {
                        stopping = true;
                        stopped_by_error = true;
                    }
                    idle.push_back(done.vu);
                }
                () = tokio::time::sleep_until(wake) => {}
            }
        };
        // Hard stop: the sends in flight are dropped, their child tokens cancelled.
        drop(inflight);
        out.elapsed_ms = last_event_ms.map_or(base_ms, |t| base_ms.max(t + 1));
        let last_second = out.elapsed_ms.saturating_sub(1) / 1000;
        while ticked <= last_second {
            let tick = self.tick(&mut out.metrics, ticked, out.elapsed_ms);
            emit(progress, tick).await;
            ticked += 1;
        }
        out
    }

    /// Records one finished send; `false` when it does not count (cancelled, or an
    /// error that stops the load, kept in `out.error`).
    async fn finished(
        &self,
        result: Result<ExecutionResult, EngineError>,
        secrets: &[String],
        at: u64,
        out: &mut Driven,
    ) -> bool {
        let sample = match result {
            Ok(ExecutionResult::Cancelled) => return false,
            Ok(ExecutionResult::Completed {
                response, tests, ..
            }) => {
                let failed = tests.iter().filter(|t| !t.passed).count() as u32;
                out.checks_failed += failed;
                out.checks_passed += tests.len() as u32 - failed;
                let error = (tests.iter().find(|t| !t.passed)).map(|t| {
                    (t.reason.as_ref()).map_or_else(|| "assert.mismatch".into(), |r| r.code.clone())
                });
                let sample = Sample {
                    latency_us: Some(micros(response.timing.total)),
                    connect_us: micros(response.timing.connect),
                    tls_us: micros(response.timing.tls),
                    status: Some(response.status),
                    error,
                };
                self.engine.discard(response).await;
                sample
            }
            Err(e) if stops_run(&e) => {
                if out.error.is_none() {
                    out.error = Some(diagnostic(&e, &Secrets::of(secrets)));
                }
                return false;
            }
            Err(e) => Sample {
                latency_us: None,
                connect_us: 0,
                tls_us: 0,
                status: None,
                error: Some(e.code().to_owned()),
            },
        };
        out.metrics.record(at, sample);
        true
    }
}

/// The plan of a load test and the name of its environment.
struct Prepared {
    plan: LoadPlan,
    environment: Option<String>,
}

impl Engine {
    /// What a load test of `target` would send, without sending anything.
    pub async fn load_plan(
        &self,
        target: RunTarget,
        options: &LoadOptions,
    ) -> Result<LoadPlan, EngineError> {
        Ok(self.prepare_load(target, options).await?.plan)
    }

    /// Every check of a load test before its first send, and its warnings: options,
    /// target and environment, prompts, then the URL of each request and of each
    /// dependency it sends, interpolated (secrets read, nothing sent), for the hosts
    /// that are not loopback (secrets masked).
    async fn prepare_load(
        &self,
        target: RunTarget,
        options: &LoadOptions,
    ) -> Result<Prepared, EngineError> {
        validate(&options.config)?;
        let run_options = RunOptions {
            context: options.context.clone(),
            folders: options.folders.clone(),
            ..RunOptions::default()
        };
        let files = self.send_files().await?;
        let mut skipped = Vec::new();
        let (info, nodes, sent, environment, scripted) = {
            let s = self.session().await?;
            let (info, all) = select(&s, target, &run_options)?;
            skipped.extend(
                all.iter()
                    .filter(|n| n.is_realtime())
                    .map(Node::kind_skipped),
            );
            let nodes = sendable(&all);
            let environment = environment(&s, &run_options)?;
            let missing = prompts(&s, &nodes, &options.context, &files);
            if !missing.is_empty() {
                return Err(EngineError::PromptRequired(missing));
            }
            let sent = sent_ids(&s, &nodes, &options.context, &files);
            let scripted = has_scripts(&s, &sent)?;
            (info, nodes, sent, environment, scripted)
        };
        let (mut hosts, mut filled): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for id in sent {
            // Errors other than those stopping the load show at the send.
            let (url, values) = match self.preview_url(id, &options.context, &files).await {
                Ok(previewed) => previewed,
                Err(e) if stops_run(&e) => return Err(e),
                Err(_) => continue,
            };
            // The host comes out lowercased.
            filled.extend(values.iter().map(|v| v.to_ascii_lowercase()));
            filled.extend(values);
            if let Some(host) = remote_host(&url).filter(|h| !hosts.contains(h)) {
                hosts.push(host);
            }
        }
        let mask = Secrets::of(&filled);
        let mut shown: Vec<String> = Vec::new();
        for host in hosts {
            // A secret holding the whole URL (`https://host:port`) reveals the host too.
            let host = if (filled.iter()).any(|v| v.to_ascii_lowercase().contains(&host)) {
                "***".to_owned()
            } else {
                mask.scrub(&host).unwrap_or(host)
            };
            if !shown.contains(&host) {
                shown.push(host);
            }
        }
        let mut warnings: Vec<Diagnostic> = (shown.into_iter())
            .map(|host| {
                let message = format!("{host} is not a loopback host");
                Diagnostic::new("load.remote_target", message).arg("host", host)
            })
            .collect();
        if scripted {
            let message = "scripts do not run during a load test";
            warnings.push(Diagnostic::new("load.scripts_skipped", message));
        }
        warnings.extend(skipped);
        let requests = (nodes.into_iter())
            .map(|n| LoadTargetRequest {
                id: n.id,
                name: n.name,
                method: n.method,
                url: console_redact::url(&n.url, &mut Secrets::default()).0,
            })
            .collect();
        let plan = LoadPlan {
            target: info,
            requests,
            warnings,
        };
        Ok(Prepared { plan, environment })
    }

    /// Drives `target` with `options.config`, reporting each second on `progress`.
    pub async fn load_test(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        let Prepared { plan, environment } = self.prepare_load(target, &options).await?;
        let count = u32::try_from(plan.requests.len()).unwrap_or(u32::MAX);
        let warnings = plan.warnings;
        let started = LoadEvent::Started {
            requests: count,
            warnings: warnings.clone(),
        };
        emit(&progress, started).await;
        let started_unix_ms = unix_ms();
        let ids = plan.requests.iter().map(|r| r.id).collect();
        let driver = Driver::new(self, &options.config, ids, &options.context);
        let driven = driver.run(&progress, &cancel).await;
        let summary = driven.metrics.finish(driven.elapsed_ms);
        let mut totals = summary.totals;
        totals.checks_passed = driven.checks_passed;
        totals.checks_failed = driven.checks_failed;
        let p99 = summary.buckets.iter().map(|b| b.p99_us).max().unwrap_or(0);
        let completed = LoadEvent::Completed {
            totals: totals.clone(),
            cancelled: driven.cancelled,
        };
        emit(&progress, completed).await;
        Ok(LoadReport {
            target: plan.target,
            environment,
            config: options.config,
            requests: plan.requests,
            started_unix_ms,
            finished_unix_ms: unix_ms(),
            elapsed_ms: driven.elapsed_ms,
            thresholds: evaluate_thresholds(&options.thresholds, &totals),
            totals,
            connect_p50_us: summary.connect_p50_us,
            tls_p50_us: summary.tls_p50_us,
            buckets: summary.buckets,
            errors_by_code: summary.errors_by_code,
            warnings,
            axis: chart::axis(f64::from(p99) / 1000.0, driven.elapsed_ms),
            cancelled: driven.cancelled,
            error: driven.error,
        })
    }

    /// Sync wrapper over [`Engine::load_test`]; refuses to run inside an async runtime.
    pub fn load_test_blocking(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle
            .block_on(self.load_test(target, options, progress, cancel))
    }
}
