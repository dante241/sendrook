//! Shared fixture of the agent suite, over `sendrook_test_support::{ai, trace}`.
//! Machine E has workspace W (`Shop`, environment `Dev` selected with secret
//! `token = s3cret`, request `Post JSON` to server S) and settings for provider P
//! (base `F.base_url()`, models `["m1"]`, key `sk-live-123`). The tool fake T returns
//! scripted results and records every call. Service A has the tools; A0 has none.
//! Question Q, demo script D, and "send S": events read until the channel closes,
//! origin `"main"` unless stated.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{
    AiAsk, AiAuthScheme, AiEndpoint, AiEvent, AiGateway, AiPreview, AiProvider, AiResult,
    AiToolOutcome, Auth, BearerAuth, Body, ConsoleFilter, HistoryQuery, Id, KeyValue, NewItem,
    ParentRef, RawLang, RequestEdit, SecretScope, SendContext, UserSettings, Variable,
    WorkspaceTemplate,
};
use sendrook_storage::MemoryStore;
use sendrook_test_support::ai::{
    Captured, EchoServer, FakeFormat, FakeProvider, FakeReply, FakeScript,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};

/// Bound of reading one reply stream.
pub const RECV: Duration = Duration::from_secs(10);
pub const KEY: &str = "sk-live-123";
pub const MODEL: &str = "m1";
/// Secret `token` of environment `Dev`.
pub const SECRET: &str = "s3cret";
/// The unmasked JWT the tool fake returns.
pub const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
pub const QUESTION: &str = "find the login request and try it";
/// The window label of every call unless stated.
pub const MAIN: &str = "main";
pub const W2: &str = "w2";
/// The client every call of the assistant names.
pub const CLIENT: &str = "Sendrook Assistant";
/// Tool names in the order of `list()`.
pub const NAMES: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];
/// A well-formed conversation id nobody made.
pub const NO_ID: &str = "ffffffffffffffffffffffffffffffff";

// ---------------------------------------------------------------- results

pub fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{}: {e} {:?}", e.code(), e.args()))
}

/// The code and args of an error result.
pub fn fail<T: std::fmt::Debug>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("expected an error, got {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

/// The code of an error result.
pub fn code<T: std::fmt::Debug>(r: Result<T, EngineError>) -> String {
    fail(r).0
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

// ---------------------------------------------------------------- tool fake T

/// One scripted answer of T for a tool name.
#[derive(Debug, Clone)]
pub enum Step {
    Ok(Value),
    IsError(Value),
    Fail(CallError),
    /// Waits for `cx.cancel`, then fails with `InvalidParams("cancelled")`.
    WaitCancel,
    /// Sleeps `ms`, then answers `Ok`.
    Sleep(u64, Value),
}

/// One call T received.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub name: String,
    pub args: Value,
    pub client: String,
    pub origin: Option<String>,
}

pub struct T {
    w: String,
    steps: Mutex<HashMap<String, VecDeque<Step>>>,
    seen: Mutex<Vec<Seen>>,
    order: Mutex<Vec<String>>,
    cancels: AtomicUsize,
    /// Notified when a call starts waiting for its cancel.
    waiting: Notify,
}

impl T {
    pub fn new(w: &str) -> T {
        T {
            w: w.to_owned(),
            steps: Mutex::default(),
            seen: Mutex::default(),
            order: Mutex::default(),
            cancels: AtomicUsize::new(0),
            waiting: Notify::new(),
        }
    }

    /// Queues `step` as the next answer of tool `name`.
    pub fn script(&self, name: &str, step: Step) {
        let mut steps = self.steps.lock().unwrap();
        steps.entry(name.to_owned()).or_default().push_back(step);
    }

    /// Number of calls.
    pub fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// Names of the calls, in order.
    pub fn names(&self) -> Vec<String> {
        self.seen().into_iter().map(|s| s.name).collect()
    }

    /// `start <name>` / `end <name>` of every call, in order.
    pub fn order(&self) -> Vec<String> {
        self.order.lock().unwrap().clone()
    }

    /// Calls whose cancel fired while waiting.
    pub fn cancels(&self) -> usize {
        self.cancels.load(Ordering::SeqCst)
    }

    /// The answer of `name` once its script is empty.
    fn default_of(&self, name: &str) -> Step {
        match name {
            "list_workspaces" => {
                Step::Ok(json!({"workspaces": [{"workspace": self.w, "name": "Shop"}]}))
            }
            "list_collections" => Step::Ok(json!({"nodes": [{
                "id": "r1", "kind": "request", "name": "Login", "request_kind": "http",
                "method": "POST", "url": "{{base}}/login"
            }]})),
            "get_request" => Step::Ok(json!({
                "name": "Login", "method": "POST", "url": "{{base}}/login",
                "body": format!(r#"{{"jwt":"{JWT}"}}"#)
            })),
            "send_request" => Step::Ok(json!({
                "status": 200, "body": format!(r#"{{"token":"{JWT}"}}"#), "truncated": false
            })),
            other => Step::Fail(CallError::UnknownTool(other.to_owned())),
        }
    }
}

impl Tools for T {
    fn list(&self) -> Vec<ToolDef> {
        NAMES
            .iter()
            .map(|name| {
                let mut props = json!({"workspace": {"type": "string"}});
                if matches!(*name, "get_request" | "send_request") {
                    props["request_id"] = json!({"type": "string"});
                }
                ToolDef {
                    name: (*name).to_owned(),
                    title: format!("T {name}"),
                    description: format!("D {name}"),
                    input_schema: json!({
                        "type": "object", "properties": props, "additionalProperties": false
                    }),
                    output_schema: json!({"type": "object"}),
                    annotations: json!({"readOnlyHint": true}),
                }
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        let name = name.to_owned();
        Box::pin(async move {
            self.order.lock().unwrap().push(format!("start {name}"));
            self.seen.lock().unwrap().push(Seen {
                name: name.clone(),
                args,
                client: cx.client.clone(),
                origin: cx.origin.clone(),
            });
            let queued = (self.steps.lock().unwrap().get_mut(&name)).and_then(VecDeque::pop_front);
            let step = queued.unwrap_or_else(|| self.default_of(&name));
            let out = match step {
                Step::Ok(structured) => Ok(ToolResult {
                    structured,
                    is_error: false,
                }),
                Step::IsError(structured) => Ok(ToolResult {
                    structured,
                    is_error: true,
                }),
                Step::Fail(e) => Err(e),
                Step::WaitCancel => {
                    self.waiting.notify_one();
                    cx.cancel.cancelled().await;
                    self.cancels.fetch_add(1, Ordering::SeqCst);
                    Err(CallError::InvalidParams("cancelled".into()))
                }
                Step::Sleep(ms, structured) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    Ok(ToolResult {
                        structured,
                        is_error: false,
                    })
                }
            };
            self.order.lock().unwrap().push(format!("end {name}"));
            out
        })
    }
}

// ---------------------------------------------------------------- machine E

/// A machine with workspace W open and server S running.
pub struct E {
    /// Removed with E.
    _tmp: TempDir,
    pub engine: Engine,
    pub root: PathBuf,
    /// Server S, stopped with E.
    _s: EchoServer,
    pub post_json: Id,
}

impl E {
    pub async fn new() -> E {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "data"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: Arc::new(sendrook_storage::OneStore(Arc::new(MemoryStore::default()))),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        let engine = Engine::with_shared(EngineShared::new(options).unwrap());
        let root = base.join("w");
        must(
            engine
                .create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
                .await,
        );
        let revision = must(engine.environments().await).revision;
        let snap = must(engine.create_environment("Dev".into(), revision).await);
        let mut dev = (snap.environments.into_iter())
            .find(|e| e.name == "Dev")
            .unwrap();
        let dev_id = dev.id;
        dev.variables = vec![Variable {
            key: "token".into(),
            value: String::new(),
            enabled: true,
            prompt: false,
            secret: true,
            description: None,
            extra: Default::default(),
        }];
        must(engine.save_environment(dev, snap.revision).await);
        must(
            engine
                .secret_set(
                    SecretScope::Environment { id: dev_id },
                    "token".into(),
                    SECRET.into(),
                )
                .await,
        );
        must(engine.select_environment(Some(dev_id)).await);
        let (shop, _) = must(
            engine
                .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
                .await,
        );
        let s = EchoServer::start().await;
        let (post_json, _) = must(
            engine
                .create_item(
                    ParentRef::Collection(shop),
                    NewItem::Request,
                    "Post JSON",
                    None,
                )
                .await,
        );
        let edits = vec![
            RequestEdit::Method("POST".into()),
            RequestEdit::Url(format!("{}/post?api_key=k-query-1", s.url())),
            RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", "k-header-1")]),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Default::default(),
            })),
            RequestEdit::Body(Body::Raw {
                lang: RawLang::Json,
                text: r#"{"name":"Sendrook","password":"pw-1"}"#.into(),
                extra: Default::default(),
            }),
        ];
        for edit in edits {
            must(engine.edit_request(post_json, edit).await);
        }
        must(engine.save_request(post_json).await);
        E {
            _tmp: tmp,
            engine,
            root,
            _s: s,
            post_json,
        }
    }

    /// `<W>`: the absolute root of W.
    pub fn w(&self) -> String {
        self.root.display().to_string()
    }

    /// Applies `f` to the current settings and saves them.
    pub fn update(&self, f: impl FnOnce(&mut UserSettings)) {
        let snap = self.engine.user_settings_snapshot();
        let mut settings = snap.settings;
        f(&mut settings);
        must(
            self.engine
                .set_user_settings_checked(settings, snap.revision),
        );
    }

    /// Selects `provider` with base `base`, models `["m1"]`, and saves its key.
    pub async fn ready(&self, provider: AiProvider, base: &str) {
        self.update(|s| {
            let ai = &mut s.ai;
            ai.provider = Some(provider);
            let endpoint = AiEndpoint {
                base_url: Some(base.into()),
                models: vec![MODEL.into()],
                extra: Default::default(),
            };
            match provider {
                AiProvider::Gateway => {
                    ai.gateway = AiGateway {
                        base_url: base.into(),
                        auth_scheme: AiAuthScheme::Bearer,
                        custom_headers: BTreeMap::new(),
                        models: vec![MODEL.into()],
                        extra: Default::default(),
                    }
                }
                AiProvider::Anthropic => ai.anthropic = endpoint,
                AiProvider::OpenAi => ai.openai = endpoint,
                AiProvider::Ollama => ai.ollama = endpoint,
            }
        });
        if provider != AiProvider::Ollama {
            must(
                self.engine
                    .secret_set(SecretScope::Ai { provider }, "api_key".into(), KEY.into())
                    .await,
            );
        }
    }

    /// Sends `Post JSON` to S once; the snapshot id of the response.
    pub async fn send_post_json(&self) -> Id {
        let view = must(
            self.engine
                .send_for_tab(
                    "t1",
                    self.post_json,
                    SendContext::default(),
                    CancellationToken::new(),
                )
                .await,
        );
        view.expect("no response view").snapshot_id
    }

    /// History entry count, console revision and console entry count.
    pub async fn traces(&self) -> (usize, u64, usize) {
        self.engine.history_idle().await;
        let history = must(
            self.engine
                .history_list(HistoryQuery {
                    text: None,
                    request_id: None,
                    before: None,
                    limit: 500,
                })
                .await,
        );
        let console = self.engine.console_list(ConsoleFilter::default());
        (
            history.entries.len(),
            console.revision,
            console.entries.len(),
        )
    }
}

// ---------------------------------------------------------------- provider F

/// The fake wire of kind `provider`.
pub fn format_of(provider: AiProvider) -> FakeFormat {
    match provider {
        AiProvider::Gateway | AiProvider::Anthropic => FakeFormat::Anthropic,
        AiProvider::OpenAi => FakeFormat::OpenAi,
        AiProvider::Ollama => FakeFormat::Ollama,
    }
}

/// A script of `replies` on the wire of `provider`.
pub fn scripted(provider: AiProvider, replies: Vec<FakeReply>) -> FakeScript {
    FakeScript {
        format: format_of(provider),
        replies: replies.into(),
        ..FakeScript::default()
    }
}

/// A reply with `text` and tool calls `(id, name, args)`.
pub fn tools(text: &str, calls: &[(&str, &str, &str)]) -> FakeReply {
    FakeReply::Tools {
        text: text.to_owned(),
        calls: (calls.iter())
            .map(|(id, name, args)| ((*id).to_owned(), (*name).to_owned(), (*args).to_owned()))
            .collect(),
    }
}

pub fn text(parts: &[&str]) -> FakeReply {
    FakeReply::Text(parts.iter().map(|p| (*p).to_owned()).collect())
}

/// `{"workspace":"<w>"}`.
pub fn ws_args(w: &str) -> String {
    json!({"workspace": w}).to_string()
}

/// `{"workspace":"<w>","request_id":"<id>"}`.
pub fn req_args(w: &str, id: &str) -> String {
    format!(r#"{{"workspace":{},"request_id":{}}}"#, json!(w), json!(id))
}

/// Demo D.
pub fn demo(w: &str) -> Vec<FakeReply> {
    vec![
        tools("Looking.", &[("c1", "list_collections", &ws_args(w))]),
        tools("", &[("c2", "get_request", &req_args(w, "r1"))]),
        tools("", &[("c3", "send_request", &req_args(w, "r1"))]),
        text(&["Login returned ", "200."]),
    ]
}

pub fn body_text(c: &Captured) -> String {
    String::from_utf8_lossy(&c.body).into_owned()
}

// ---------------------------------------------------------------- service A

/// Machine E with T, service A over T, and provider F.
pub struct Fx {
    pub e: E,
    pub t: Arc<T>,
    pub a: AiService,
    pub f: FakeProvider,
    pub provider: AiProvider,
}

/// A fixture on `provider` whose F answers `replies(<W>)`.
pub async fn fx(provider: AiProvider, replies: impl FnOnce(&str) -> Vec<FakeReply>) -> Fx {
    fx_with(provider, AiLimits::default(), |w| {
        scripted(provider, replies(w))
    })
    .await
}

/// A fixture on `provider` with limits `limits` whose F runs `script(<W>)`.
pub async fn fx_with(
    provider: AiProvider,
    limits: AiLimits,
    script: impl FnOnce(&str) -> FakeScript,
) -> Fx {
    let e = E::new().await;
    let t = Arc::new(T::new(&e.w()));
    let f = FakeProvider::start(script(&e.w())).await;
    e.ready(provider, &f.base_url()).await;
    let a = AiService::new(limits).with_tools(Arc::clone(&t) as Arc<dyn Tools>);
    Fx {
        e,
        t,
        a,
        f,
        provider,
    }
}

/// Q.
pub fn q() -> AiAsk {
    AiAsk {
        request_id: None,
        snapshot_id: None,
        include_body: false,
        include_error: false,
        question: QUESTION.into(),
        locale: "en".into(),
        conversation_id: None,
        agent: true,
    }
}

/// Q asking `question` in conversation `id`.
pub fn q_in(id: &str, question: &str) -> AiAsk {
    AiAsk {
        question: question.into(),
        conversation_id: Some(id.to_owned()),
        ..q()
    }
}

/// The conversation id of an agent preview.
pub fn conv(p: &AiPreview) -> String {
    p.conversation_id.clone().expect("no conversation id")
}

/// One send and what it streamed, with the request count of F right after.
#[derive(Debug, Clone)]
pub struct Round {
    pub preview: AiPreview,
    pub events: Vec<AiEvent>,
    pub requests: usize,
}

impl Fx {
    pub fn engine(&self) -> &Engine {
        &self.e.engine
    }

    pub fn w(&self) -> String {
        self.e.w()
    }

    /// `ai_prepare(&E, ask)` from origin `"main"`.
    pub async fn prepare(&self, ask: AiAsk) -> Result<AiPreview, EngineError> {
        self.prepare_from(ask, Some(MAIN)).await
    }

    pub async fn prepare_from(
        &self,
        ask: AiAsk,
        origin: Option<&str>,
    ) -> Result<AiPreview, EngineError> {
        (self.a)
            .ai_prepare_from(self.engine(), ask, origin.map(str::to_owned))
            .await
    }

    /// P1: Q prepared from `"main"`.
    pub async fn ask(&self) -> AiPreview {
        must(self.prepare(q()).await)
    }

    /// `ai_continue(&E, id)` from `"main"`.
    pub async fn cont(&self, id: &str) -> Result<AiPreview, EngineError> {
        self.a.ai_continue(self.engine(), Some(MAIN), id).await
    }

    /// `conversation_end(&E, id)` from `"main"`.
    pub fn end(&self, id: &str) -> bool {
        self.a.conversation_end(self.engine(), Some(MAIN), id)
    }

    /// `ai_send_from` on `engine` from `origin` under `cancel`, with the events it streamed.
    pub async fn send_on(
        &self,
        engine: &Engine,
        preview_id: &str,
        origin: Option<&str>,
        cancel: CancellationToken,
    ) -> (Result<(), EngineError>, Vec<AiEvent>) {
        let (tx, mut rx) = mpsc::channel(256);
        let send = (self.a).ai_send_from(engine, preview_id, origin.map(str::to_owned), tx, cancel);
        tokio::join!(send, drain(&mut rx))
    }

    /// S(p, origin) on E.
    pub async fn try_send(
        &self,
        p: &AiPreview,
        origin: Option<&str>,
    ) -> (Result<(), EngineError>, Vec<AiEvent>) {
        self.send_on(
            self.engine(),
            &p.preview_id,
            origin,
            CancellationToken::new(),
        )
        .await
    }

    /// S(p): the events, the send itself must succeed.
    pub async fn send(&self, p: &AiPreview) -> Vec<AiEvent> {
        let (r, events) = self.try_send(p, Some(MAIN)).await;
        must(r);
        events
    }

    /// Sends `p`, then every `next` while a send ends `AwaitingContinue` (at most `max` sends).
    pub async fn drive_up_to(&self, p: AiPreview, max: usize) -> Vec<Round> {
        let mut out: Vec<Round> = vec![];
        let mut next = Some(p);
        while let Some(preview) = next.take() {
            if out.len() == max {
                break;
            }
            let events = self.send(&preview).await;
            next = match ending(&events) {
                AiEvent::AwaitingContinue { next } => Some(next.clone()),
                _ => None,
            };
            let requests = self.f.requests().len();
            out.push(Round {
                preview,
                events,
                requests,
            });
        }
        out
    }

    /// Sends `p` and continues until a send ends other than `AwaitingContinue`.
    pub async fn drive(&self, p: AiPreview) -> Vec<Round> {
        self.drive_up_to(p, 12).await
    }

    /// Q, then every round to the end.
    pub async fn demo(&self) -> Vec<Round> {
        let p = self.ask().await;
        self.drive(p).await
    }

    /// Bodies F received, in order.
    pub fn bodies(&self) -> Vec<String> {
        self.f.requests().iter().map(body_text).collect()
    }

    /// Sends `p` from `"main"` and cancels after its first `Delta`.
    pub async fn send_cancel_on_delta(
        &self,
        p: &AiPreview,
    ) -> (Result<(), EngineError>, Vec<AiEvent>) {
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::channel(256);
        let send = (self.a).ai_send_from(
            self.engine(),
            &p.preview_id,
            Some(MAIN.into()),
            tx,
            cancel.clone(),
        );
        let collect = async {
            let mut out = vec![];
            let until = tokio::time::Instant::now() + RECV;
            while let Ok(Some(e)) = tokio::time::timeout_at(until, rx.recv()).await {
                if matches!(e, AiEvent::Delta { .. }) {
                    cancel.cancel();
                }
                out.push(e);
            }
            out
        };
        tokio::join!(send, collect)
    }

    /// Sends `p` from `"main"` and cancels once T waits on a `WaitCancel` step.
    pub async fn send_cancel_on_wait(
        &self,
        p: &AiPreview,
    ) -> (Result<(), EngineError>, Vec<AiEvent>) {
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::channel(256);
        let send = (self.a).ai_send_from(
            self.engine(),
            &p.preview_id,
            Some(MAIN.into()),
            tx,
            cancel.clone(),
        );
        let trigger = async {
            let waited = tokio::time::timeout(RECV, self.t.waiting.notified()).await;
            cancel.cancel();
            waited.is_ok()
        };
        let (r, events, waited) = tokio::join!(send, drain(&mut rx), trigger);
        assert!(waited, "T never waited for a cancel: {events:?}");
        (r, events)
    }
}

/// Service A0: no tools.
pub fn a0() -> AiService {
    AiService::new(AiLimits::default())
}

// ---------------------------------------------------------------- reply stream

pub fn is_end(e: &AiEvent) -> bool {
    matches!(
        e,
        AiEvent::Done { .. }
            | AiEvent::Failed { .. }
            | AiEvent::Cancelled { .. }
            | AiEvent::AwaitingContinue { .. }
    )
}

/// Events of `rx` until the channel closes (at most [`RECV`]).
pub async fn drain(rx: &mut mpsc::Receiver<AiEvent>) -> Vec<AiEvent> {
    let mut out = vec![];
    let until = tokio::time::Instant::now() + RECV;
    while let Ok(Some(e)) = tokio::time::timeout_at(until, rx.recv()).await {
        out.push(e);
    }
    out
}

/// The one ending event of `events`, which is the last one.
pub fn ending(events: &[AiEvent]) -> &AiEvent {
    let ends = events.iter().filter(|e| is_end(e)).count();
    assert_eq!(ends, 1, "ending events: {events:?}");
    let last = events.last().unwrap();
    assert!(is_end(last), "the ending event is not last: {events:?}");
    last
}

pub fn done(events: &[AiEvent]) -> AiResult {
    match ending(events) {
        AiEvent::Done { result } => result.clone(),
        other => panic!("expected Done, got {other:?} in {events:?}"),
    }
}

/// The code and detail of the `Failed` ending `events`.
pub fn failed(events: &[AiEvent]) -> (String, BTreeMap<String, String>) {
    match ending(events) {
        AiEvent::Failed { error } => (error.code.clone(), error.detail.clone()),
        other => panic!("expected Failed, got {other:?} in {events:?}"),
    }
}

/// The text of the `Cancelled` ending `events`.
pub fn cancelled(events: &[AiEvent]) -> String {
    match ending(events) {
        AiEvent::Cancelled { text } => text.clone(),
        other => panic!("expected Cancelled, got {other:?} in {events:?}"),
    }
}

/// The `next` of the `AwaitingContinue` ending `events`.
pub fn awaiting(events: &[AiEvent]) -> AiPreview {
    match ending(events) {
        AiEvent::AwaitingContinue { next } => next.clone(),
        other => panic!("expected AwaitingContinue, got {other:?} in {events:?}"),
    }
}

pub fn deltas(events: &[AiEvent]) -> Vec<String> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::Delta { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// `(call_id, tool, args)` of every `ToolCall`.
pub fn calls(events: &[AiEvent]) -> Vec<(String, String, String)> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolCall {
                call_id,
                tool,
                args,
            } => Some((call_id.clone(), tool.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// One `ToolResult` event.
#[derive(Debug, Clone, PartialEq)]
pub struct Res {
    pub call_id: String,
    pub tool: String,
    pub outcome: AiToolOutcome,
    pub code: Option<String>,
    pub status: Option<u16>,
    pub detail: String,
}

pub fn results(events: &[AiEvent]) -> Vec<Res> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolResult {
                call_id,
                tool,
                outcome,
                code,
                status,
                detail,
            } => Some(Res {
                call_id: call_id.clone(),
                tool: tool.clone(),
                outcome: *outcome,
                code: code.clone(),
                status: *status,
                detail: detail.clone(),
            }),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------- bodies

pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// Tool names of the `tools` of a body, in order.
pub fn tool_names(body: &Value) -> Vec<String> {
    (body["tools"].as_array().expect("no tools array").iter())
        .map(|t| {
            (t["name"].as_str())
                .or(t["function"]["name"].as_str())
                .expect("a tool without name")
                .to_owned()
        })
        .collect()
}

/// The tool result contents of a body, in order: the `tool_result` blocks of the last
/// message (Anthropic) or the `role "tool"` messages (OpenAI, Ollama).
pub fn tool_contents(provider: AiProvider, body: &Value) -> Vec<String> {
    let messages = body["messages"].as_array().expect("no messages");
    match provider {
        AiProvider::Anthropic | AiProvider::Gateway => {
            let last = messages.last().expect("no message");
            (last["content"]
                .as_array()
                .expect("last content is not blocks")
                .iter())
            .filter(|b| b["type"] == "tool_result")
            .map(|b| b["content"].as_str().expect("content").to_owned())
            .collect()
        }
        AiProvider::OpenAi | AiProvider::Ollama => (messages.iter())
            .filter(|m| m["role"] == "tool")
            .map(|m| m["content"].as_str().expect("content").to_owned())
            .collect(),
    }
}

/// Every Anthropic `tool_result` block of a body whose `tool_use_id` is `id`.
pub fn tool_result_blocks(body: &Value, id: &str) -> Vec<Value> {
    (body["messages"].as_array().expect("no messages").iter())
        .filter_map(|m| m["content"].as_array())
        .flatten()
        .filter(|b| b["type"] == "tool_result" && b["tool_use_id"] == id)
        .cloned()
        .collect()
}

/// The raw top-level members of the JSON array or object `text`.
pub fn members(text: &str) -> Vec<&str> {
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    let (mut out, mut start) = (vec![], 0);
    for (i, c) in text.bytes().enumerate() {
        if in_str {
            match c {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'[' | b'{' => {
                depth += 1;
                if depth == 1 {
                    start = i + 1;
                }
            }
            b']' | b'}' => {
                if depth == 1 && !text[start..i].trim().is_empty() {
                    out.push(text[start..i].trim());
                }
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b',' if depth == 1 => {
                out.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out
}

/// The key and raw value of a raw object member.
pub fn split_member(member: &str) -> (String, &str) {
    let mut esc = false;
    let end = (member.bytes().enumerate().skip(1))
        .find(|&(_, c)| {
            let close = c == b'"' && !esc;
            esc = !esc && c == b'\\';
            close
        })
        .map(|(i, _)| i)
        .expect("no key");
    let key: String = json(&member[..=end]).as_str().unwrap().to_owned();
    let value = member[end + 1..]
        .trim_start()
        .strip_prefix(':')
        .expect("no colon");
    (key, value.trim())
}

/// The top-level keys of the JSON object `text`, in order.
pub fn top_keys(text: &str) -> Vec<String> {
    members(text)
        .into_iter()
        .map(|m| split_member(m).0)
        .collect()
}

/// The raw elements of `messages` of the body `text`.
pub fn raw_messages(text: &str) -> Vec<&str> {
    let (_, value) = (members(text).into_iter())
        .map(split_member)
        .find(|(k, _)| k == "messages")
        .expect("no messages");
    members(value)
}

/// Byte offset of each of `needles` in `hay`, which must be increasing.
pub fn in_order(hay: &str, needles: &[&str]) {
    let mut from = 0;
    for n in needles {
        let at = hay[from..]
            .find(n)
            .unwrap_or_else(|| panic!("{n:?} missing after byte {from} of {hay}"));
        from += at + n.len();
    }
}

// ---------------------------------------------------------------- raw NDJSON wire

/// A chat endpoint answering every request with the NDJSON `lines` as they are.
pub struct RawNdjson {
    pub url: String,
    task: tokio::task::JoinHandle<()>,
}

impl RawNdjson {
    pub async fn start(lines: Vec<String>) -> RawNdjson {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let body: String = lines.concat();
        let task = tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let body = body.clone();
                tokio::spawn(async move {
                    read_request(&mut s).await;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(body.as_bytes()).await;
                    let _ = s.shutdown().await;
                });
            }
        });
        RawNdjson { url, task }
    }
}

impl Drop for RawNdjson {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Reads one HTTP/1.1 request with a `content-length` body.
async fn read_request(s: &mut tokio::net::TcpStream) {
    let mut buf = vec![];
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = s.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_ascii_lowercase();
    let len: usize = (head.lines())
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    while buf.len() < head_end + len {
        let n = s.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}
