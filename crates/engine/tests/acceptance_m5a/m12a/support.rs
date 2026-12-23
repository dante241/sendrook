//! Fixture chung of the assistant suite, over `sendrook_test_support::{ai, trace}`:
//! machine E (settings at `<tmp>/cfg/settings.json`, history in `<tmp>/data`, a memory
//! secret store whose values can be read back, assistant limits `{head 300 ms, total
//! 3 s, reply 1024 bytes, preview 60 s}`), "turn X on with base B" (idle timeout 1 s,
//! models `["m-1"]`, the gateway with Bearer and `X-Tenant: t1`), workspace W (`Shop`
//! with environment `Dev` selected holding secret `token = s3cret`, collection `Shop`,
//! request `Post JSON` to server S), and the standard steps: "ask Q" and "send the
//! preview" (events read until the channel closes, at most 5 s).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    AiAsk, AiAuthScheme, AiEndpoint, AiEvent, AiGateway, AiPreview, AiProvider, AiResult,
    AiSettings, Auth, BearerAuth, Body, ConsoleFilter, Diagnostic, HistoryQuery, Id, KeyValue,
    NewItem, ParentRef, RawLang, RequestEdit, ResponseView, SecretScope, SendContext,
    SettingsSnapshot, UserSettings, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::ai::{Captured, EchoServer, FakeFormat, FakeProvider, FakeScript};
use tempfile::TempDir;
use tokio::sync::mpsc;

/// Bound of reading one reply stream.
pub const RECV: Duration = Duration::from_secs(5);
/// "No event" window.
pub const QUIET: Duration = Duration::from_secs(1);

pub const GW_KEY: &str = "sk-gw-1";
pub const ANT_KEY: &str = "sk-ant-1";
pub const OA_KEY: &str = "sk-oa-1";
/// Secret `token` of environment `Dev`.
pub const SECRET: &str = "s3cret";
/// The JWT in the body of S `/post`.
pub const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
/// The three rows of the mockup.
pub const MOCKUP_ROWS: &str = r#"[{"target":{"kind":"status"},"op":"eq","expected":"200"},{"target":{"kind":"json_path","path":"$.json.email"},"op":"matches","expected":".+@.+"},{"target":{"kind":"json_path","path":"$.json.roles"},"op":"contains","expected":"admin"}]"#;

pub const ALL: [AiProvider; 4] = [
    AiProvider::Gateway,
    AiProvider::Anthropic,
    AiProvider::OpenAi,
    AiProvider::Ollama,
];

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

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// The codes of `diags`.
pub fn codes(diags: &[Diagnostic]) -> Vec<String> {
    diags.iter().map(|d| d.code.clone()).collect()
}

/// `diags` holds `code` with exactly the args `pairs`.
pub fn has(diags: &[Diagnostic], code: &str, pairs: &[(&str, &str)]) -> bool {
    let want = args(pairs);
    diags.iter().any(|d| d.code == code && d.args == want)
}

// ---------------------------------------------------------------- machine E

/// The assistant limits of machine E.
pub fn limits() -> AiLimits {
    AiLimits {
        head_ms: 300,
        total_ms: 3000,
        reply_bytes: 1024,
        preview_ttl_ms: 60_000,
    }
}

pub struct E {
    /// Removed with E.
    _tmp: TempDir,
    pub base: PathBuf,
    /// The store of E unless another one was given.
    pub store: Arc<MemoryStore>,
    pub engine: Engine,
    pub ai: AiService,
}

impl E {
    pub fn new() -> E {
        E::build(limits(), None)
    }

    pub fn with_limits(limits: AiLimits) -> E {
        E::build(limits, None)
    }

    /// Machine E with secret store `store` instead of the memory one.
    pub fn with_store(store: Arc<dyn SecretStore>) -> E {
        E::build(limits(), Some(store))
    }

    fn build(limits: AiLimits, store: Option<Arc<dyn SecretStore>>) -> E {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "data"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let mem = Arc::new(MemoryStore::default());
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                store.unwrap_or_else(|| Arc::clone(&mem) as Arc<dyn SecretStore>),
            )),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        let engine = Engine::with_shared(EngineShared::new(options).unwrap());
        E {
            _tmp: tmp,
            base,
            store: mem,
            engine,
            ai: AiService::new(limits),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.base.join("cfg/settings.json")
    }

    pub fn revision(&self) -> u64 {
        self.engine.user_settings_snapshot().revision
    }

    /// Applies `f` to the current settings and saves them.
    pub fn update(
        &self,
        f: impl FnOnce(&mut UserSettings),
    ) -> Result<SettingsSnapshot, EngineError> {
        let snap = self.engine.user_settings_snapshot();
        let mut settings = snap.settings;
        f(&mut settings);
        self.engine
            .set_user_settings_checked(settings, snap.revision)
    }

    /// "Turn X on with base B".
    pub fn enable(&self, provider: AiProvider, base: &str) {
        must(self.update(|s| enable_in(&mut s.ai, provider, base)));
    }

    /// Saves `value` as the API key of `provider`.
    pub async fn key(&self, provider: AiProvider, value: &str) {
        must(
            self.engine
                .secret_set(SecretScope::Ai { provider }, "api_key".into(), value.into())
                .await,
        );
    }
}

/// The contract's key of `provider` (`None` for Ollama).
pub fn key_of(provider: AiProvider) -> Option<&'static str> {
    match provider {
        AiProvider::Gateway => Some(GW_KEY),
        AiProvider::Anthropic => Some(ANT_KEY),
        AiProvider::OpenAi => Some(OA_KEY),
        AiProvider::Ollama => None,
    }
}

/// The endpoint settings of a kind other than the gateway.
pub fn endpoint_mut(ai: &mut AiSettings, provider: AiProvider) -> &mut AiEndpoint {
    match provider {
        AiProvider::Anthropic => &mut ai.anthropic,
        AiProvider::OpenAi => &mut ai.openai,
        AiProvider::Ollama => &mut ai.ollama,
        AiProvider::Gateway => panic!("the gateway has no AiEndpoint"),
    }
}

/// Turns `provider` on in `ai` with base `base`, models `["m-1"]`, idle timeout 1 s.
pub fn enable_in(ai: &mut AiSettings, provider: AiProvider, base: &str) {
    ai.provider = Some(provider);
    ai.stream_idle_timeout_sec = 1;
    if provider == AiProvider::Gateway {
        ai.gateway = AiGateway {
            base_url: base.into(),
            auth_scheme: AiAuthScheme::Bearer,
            custom_headers: BTreeMap::from([("X-Tenant".to_owned(), "t1".to_owned())]),
            models: vec!["m-1".into()],
            extra: Default::default(),
        };
    } else {
        *endpoint_mut(ai, provider) = AiEndpoint {
            base_url: Some(base.into()),
            models: vec!["m-1".into()],
            extra: Default::default(),
        };
    }
}

// ---------------------------------------------------------------- provider P

/// The fake wire that serves kind `provider`.
pub fn format_of(provider: AiProvider) -> FakeFormat {
    match provider {
        AiProvider::Gateway | AiProvider::Anthropic => FakeFormat::Anthropic,
        AiProvider::OpenAi => FakeFormat::OpenAi,
        AiProvider::Ollama => FakeFormat::Ollama,
    }
}

/// The default script on the wire of `provider`.
pub fn script(provider: AiProvider) -> FakeScript {
    FakeScript {
        format: format_of(provider),
        ..FakeScript::default()
    }
}

/// A script answering `text` as one delta on the wire of `provider`.
pub fn reply(provider: AiProvider, text: &str) -> FakeScript {
    FakeScript {
        deltas: vec![text.to_owned()],
        ..script(provider)
    }
}

/// The value of header `name` (lower case) of a captured request.
pub fn header<'a>(c: &'a Captured, name: &str) -> Option<&'a str> {
    (c.headers.iter())
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

pub fn body_text(c: &Captured) -> String {
    String::from_utf8_lossy(&c.body).into_owned()
}

/// The only request P received.
pub fn only(p: &FakeProvider) -> Captured {
    let got = p.requests();
    assert_eq!(got.len(), 1, "requests: {got:?}");
    got.into_iter().next().unwrap()
}

// ---------------------------------------------------------------- workspace W

/// Workspace W at `<tmp>/w` on machine E, environment `Dev` selected; server S running.
pub struct W {
    pub e: E,
    pub s: EchoServer,
    pub root: PathBuf,
    pub shop: Id,
    pub post_json: Id,
}

pub async fn workspace_w() -> W {
    workspace_on(E::new()).await
}

pub async fn workspace_on(e: E) -> W {
    let s = EchoServer::start().await;
    let root = e.base.join("w");
    let engine = &e.engine;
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
    let mut w = W {
        e,
        s,
        root,
        shop,
        post_json: shop,
    };
    let post = format!("{}/post?api_key=k-query-1", w.s.url());
    w.post_json = w
        .add_request(
            "Post JSON",
            vec![
                RequestEdit::Method("POST".into()),
                RequestEdit::Url(post),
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
            ],
        )
        .await;
    w
}

impl W {
    pub fn engine(&self) -> &Engine {
        &self.e.engine
    }

    /// A new saved request `name` in `Shop` with `edits`.
    pub async fn add_request(&self, name: &str, edits: Vec<RequestEdit>) -> Id {
        let engine = self.engine();
        let (id, _) = must(
            engine
                .create_item(
                    ParentRef::Collection(self.shop),
                    NewItem::Request,
                    name,
                    None,
                )
                .await,
        );
        for e in edits {
            must(engine.edit_request(id, e).await);
        }
        must(engine.save_request(id).await);
        id
    }

    /// A saved `GET <S><path>` without auth.
    pub async fn get(&self, name: &str, path: &str) -> Id {
        self.add_request(
            name,
            vec![
                RequestEdit::Method("GET".into()),
                RequestEdit::Url(format!("{}{path}", self.s.url())),
                RequestEdit::Auth(Auth::None),
            ],
        )
        .await
    }

    /// "Send R" from tab `tab`.
    pub async fn try_send(&self, tab: &str, id: Id) -> Result<Option<ResponseView>, EngineError> {
        self.engine()
            .send_for_tab(tab, id, SendContext::default(), CancellationToken::new())
            .await
    }

    /// "Send R": the response view (snapshot `V`).
    pub async fn send(&self, id: Id) -> ResponseView {
        must(self.try_send("t1", id).await).expect("no response view")
    }

    /// "Ask Q".
    pub async fn prepare(&self, ask: AiAsk) -> Result<AiPreview, EngineError> {
        self.e.ai.ai_prepare(self.engine(), ask).await
    }

    /// "Ask Q" without request or response.
    pub async fn ask_q(&self, question: &str) -> AiPreview {
        must(self.prepare(ask(None, None, question)).await)
    }

    /// "Send the preview".
    pub async fn send_preview(&self, preview_id: &str) -> (Result<(), EngineError>, Vec<AiEvent>) {
        send_preview(&self.e, preview_id).await
    }

    /// Turns `provider` on with base `base` and saves its key.
    pub async fn ready(&self, provider: AiProvider, base: &str) {
        self.e.enable(provider, base);
        if let Some(key) = key_of(provider) {
            self.e.key(provider, key).await;
        }
    }

    /// Asks `question`, sends the preview and expects `Done`.
    pub async fn round(&self, question: &str) -> (AiPreview, AiResult) {
        let preview = self.ask_q(question).await;
        let (r, events) = self.send_preview(&preview.preview_id).await;
        must(r);
        (preview, done(&events))
    }

    /// Every file under W with its bytes.
    pub fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        tree(&self.root)
    }

    /// History entry count, console revision and entry count, cookie jar.
    pub async fn traces(&self) -> (usize, u64, usize, Vec<String>) {
        let engine = self.engine();
        engine.history_idle().await;
        let history = must(
            engine
                .history_list(HistoryQuery {
                    text: None,
                    request_id: None,
                    before: None,
                    limit: 500,
                })
                .await,
        );
        let console = engine.console_list(ConsoleFilter::default());
        let jar = must(engine.cookies_list().await);
        let cookies = (jar.cookies.iter())
            .map(|c| format!("{}={}@{}", c.name, c.value, c.domain))
            .collect();
        (
            history.entries.len(),
            console.revision,
            console.entries.len(),
            cookies,
        )
    }
}

/// W with `provider` on, its key saved and a provider P on its wire running `script`.
pub async fn ready_with(provider: AiProvider, script: FakeScript) -> (W, FakeProvider) {
    let w = workspace_w().await;
    let p = FakeProvider::start(script).await;
    w.ready(provider, &p.base_url()).await;
    (w, p)
}

/// W with `provider` on and P answering `Hel`, `lo`.
pub async fn ready(provider: AiProvider) -> (W, FakeProvider) {
    ready_with(provider, script(provider)).await
}

/// The question about request `request` and response `snapshot`.
pub fn ask(request: Option<Id>, snapshot: Option<Id>, question: &str) -> AiAsk {
    AiAsk {
        request_id: request,
        snapshot_id: snapshot,
        include_body: false,
        include_error: false,
        question: question.into(),
        locale: "en".into(),
        conversation_id: None,
        agent: false,
    }
}

/// Every file under `dir` (recursively) with its bytes.
pub fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.insert(path, bytes);
            }
        }
    }
    out
}

/// Files of `files` whose bytes contain `needle`.
pub fn holding(files: &BTreeMap<PathBuf, Vec<u8>>, needle: &str) -> Vec<PathBuf> {
    (files.iter())
        .filter(|(_, b)| b.windows(needle.len()).any(|w| w == needle.as_bytes()))
        .map(|(p, _)| p.clone())
        .collect()
}

// ---------------------------------------------------------------- reply stream

pub fn is_end(e: &AiEvent) -> bool {
    !matches!(e, AiEvent::Delta { .. })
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

/// `ai_send` of `preview_id` with the events it streamed.
pub async fn send_preview(e: &E, preview_id: &str) -> (Result<(), EngineError>, Vec<AiEvent>) {
    send_with(e, preview_id, CancellationToken::new()).await
}

/// `ai_send` of `preview_id` under `cancel`.
pub async fn send_with(
    e: &E,
    preview_id: &str,
    cancel: CancellationToken,
) -> (Result<(), EngineError>, Vec<AiEvent>) {
    let (tx, mut rx) = mpsc::channel(64);
    tokio::join!(
        e.ai.ai_send(&e.engine, preview_id, tx, cancel),
        drain(&mut rx)
    )
}

/// The one ending event of `events`, which is the last one.
pub fn ending(events: &[AiEvent]) -> &AiEvent {
    let ends = events.iter().filter(|e| is_end(e)).count();
    assert_eq!(ends, 1, "ending events: {events:?}");
    let last = events.last().unwrap();
    assert!(is_end(last), "the ending event is not last: {events:?}");
    last
}

/// The result of the `Done` ending `events`.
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

/// Texts of the deltas of `events`.
pub fn deltas(events: &[AiEvent]) -> Vec<String> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::Delta { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Waits the "no event" window.
pub async fn quiet() {
    tokio::time::sleep(QUIET).await;
}
