//! The `dialects-api` workspace of the "Fixture chung" (env `Local` with `gqlUrl`,
//! `sioUrl` and the secret `apiKey` = `k-7d1e`; collection `Realtime` with `Prices`,
//! `Prices legacy`, `Prices once`, `SIO Notifications`, `SIO root`) open and trusted on an
//! engine over an in-memory secret store, against `sendrook_test_support`. The HTTP
//! server and the CONNECT proxy come from the binary's shared `crate::support`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, SessionHandle, SharedOptions,
};
use sendrook_model::{
    Auth, Body, CloseBy, Collection, ConsoleEntry, ConsoleFilter, Diagnostic, Environment, Extra,
    GraphqlWsProtocol, GraphqlWsSpec, HistoryQuery, HistorySummary, Id, Item, KeyValue, MessageDir,
    MessageFormat, MessageKind, NetworkSettings, OutgoingMessage, Request, RequestEdit,
    RequestKind, RequestSettings, SavedEmit, SecretScope, SendContext, SentRequest, SessionEvent,
    SessionHandshake, SessionMessage, SioEmit, SocketioSpec, TextMode, TrustDecision, Variable,
    Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_test_support::sio::{self, SioFixture, SioOptions};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Upper bound of a cancel or a close.
pub const CANCEL_MAX: Duration = Duration::from_secs(1);
/// Value of the secret `apiKey` of `Local`.
pub const API_KEY: &str = "k-7d1e";
/// Bounds of the 10 s GraphQL / Socket.IO ack wait.
pub const ACK_MIN: Duration = Duration::from_millis(9_900);
pub const ACK_MAX: Duration = Duration::from_millis(11_000);

pub const PRICES_FILE: &str = "collections/realtime/prices.req.yaml";
pub const PRICES_LEGACY_FILE: &str = "collections/realtime/prices-legacy.req.yaml";
pub const PRICES_ONCE_FILE: &str = "collections/realtime/prices-once.req.yaml";
pub const SIO_FILE: &str = "collections/realtime/sio-notifications.req.yaml";
pub const SIO_ROOT_FILE: &str = "collections/realtime/sio-root.req.yaml";

pub const ON_PRICE: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";
pub const ONCE: &str = "subscription Once { price { value } }";

// ---------------------------------------------------------------- model

pub fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

pub fn graphql_body(query: &str, operation_name: &str) -> Body {
    Body::Graphql {
        query: query.into(),
        variables: String::new(),
        operation_name: Some(operation_name.into()),
        extra: Extra::new(),
    }
}

/// A `kind: graphql` subscription request to `{{gqlUrl}}/graphql` with the Bearer header
/// and the init payload `{"token": "{{apiKey}}"}`.
pub fn subscription(name: &str, query: &str, operation_name: &str) -> Request {
    let mut r = request(name, RequestKind::Graphql, "POST", "{{gqlUrl}}/graphql");
    r.body = graphql_body(query, operation_name);
    r.headers = vec![kv("Authorization", "Bearer {{apiKey}}")];
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token": "{{apiKey}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

pub fn prices() -> Request {
    subscription("Prices", ON_PRICE, "OnPrice")
}

pub fn prices_legacy() -> Request {
    let mut r = subscription("Prices legacy", ON_PRICE, "OnPrice");
    r.graphql_ws.as_mut().unwrap().protocol = GraphqlWsProtocol::Legacy;
    r
}

pub fn prices_once() -> Request {
    subscription("Prices once", ONCE, "Once")
}

pub fn join_ops() -> SavedEmit {
    SavedEmit {
        name: "Join ops".into(),
        event: "join".into(),
        args: r#"["ops"]"#.into(),
        ack: true,
    }
}

pub fn sio_notifications() -> Request {
    let mut r = request(
        "SIO Notifications",
        RequestKind::Socketio,
        "GET",
        "{{sioUrl}}/admin",
    );
    r.params = vec![kv("token", "1")];
    r.socketio = Some(SocketioSpec {
        auth: r#"{"token": "{{apiKey}}"}"#.into(),
        listeners: vec!["notify".into()],
        messages: vec![join_ops()],
        ..SocketioSpec::default()
    });
    r
}

pub fn sio_root() -> Request {
    let mut r = request("SIO root", RequestKind::Socketio, "GET", "{{sioUrl}}");
    r.socketio = Some(SocketioSpec::default());
    r
}

#[derive(Clone, Copy, Debug)]
pub struct DialectIds {
    pub local: Id,
    pub realtime: Id,
    pub prices: Id,
    pub prices_legacy: Id,
    pub prices_once: Id,
    pub sio: Id,
    pub sio_root: Id,
}

/// The `dialects-api` model for `gqlUrl` = `gql_url`, `sioUrl` = `sio_url`.
pub fn dialects_model(gql_url: &str, sio_url: &str) -> (Workspace, DialectIds) {
    let mut api_key = var("apiKey", "");
    api_key.secret = true;
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![var("gqlUrl", gql_url), var("sioUrl", sio_url), api_key],
        extra: Extra::new(),
    };
    let all = [
        prices(),
        prices_legacy(),
        prices_once(),
        sio_notifications(),
        sio_root(),
    ];
    let ids = DialectIds {
        local: local.id,
        realtime: Id::new(),
        prices: all[0].id,
        prices_legacy: all[1].id,
        prices_once: all[2].id,
        sio: all[3].id,
        sio_root: all[4].id,
    };
    let realtime = Collection {
        id: ids.realtime,
        name: "Realtime".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: all.into_iter().map(Item::Request).collect(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let ws = Workspace {
        default_env: None,
        id: Id::new(),
        name: "dialects-api".into(),
        format_version: 9,
        settings: RequestSettings::default(),
        collections: vec![realtime],
        examples: Default::default(),
        variables: vec![],
        environments: vec![local],
        extra: Extra::new(),
    };
    (ws, ids)
}

/// Request `id` of `ws`, mutably.
pub fn req_mut(ws: &mut Workspace, id: Id) -> &mut Request {
    fn find(items: &mut [Item], id: Id) -> Option<&mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&mut f.items, id),
        })
    }
    ws.collections
        .iter_mut()
        .find_map(|c| find(&mut c.items, id))
        .expect("no such request")
}

/// Adds `r` to `Realtime` and returns its id.
pub fn add(ws: &mut Workspace, r: Request) -> Id {
    let id = r.id;
    ws.collections[0].items.push(Item::Request(r));
    id
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut sendrook_workspace::FileIndex::default()).unwrap();
}

/// `dialects-api` written to a fresh temp folder (no engine).
pub fn written(edit: impl FnOnce(&mut Workspace, &DialectIds)) -> (TempDir, PathBuf, DialectIds) {
    let (mut ws, ids) = dialects_model("http://127.0.0.1:1", "http://127.0.0.1:2");
    edit(&mut ws, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("dialects-api");
    fs::create_dir_all(&root).unwrap();
    save_workspace(&root, &ws);
    (tmp, root, ids)
}

// ---------------------------------------------------------------- engine fixture

pub fn options(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// `dialects-api` open on an engine: trusted, `Local` selected, `apiKey` = `k-7d1e`;
/// the CA of a TLS fixture is an extra root of the machine settings.
pub struct Dialects {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub shared: Arc<EngineShared>,
    pub engine: Engine,
    pub gql: GqlFixture,
    pub sio: SioFixture,
    pub ids: DialectIds,
    pub model: Workspace,
}

pub async fn dialects() -> Dialects {
    dialects_full(GqlOptions::default(), SioOptions::default(), |_, _| {}).await
}

/// `dialects-api` with `edit` applied to the model before it is written.
pub async fn dialects_with(edit: impl FnOnce(&mut Workspace, &DialectIds)) -> Dialects {
    dialects_full(GqlOptions::default(), SioOptions::default(), edit).await
}

pub async fn with_gql(gql: GqlOptions) -> Dialects {
    dialects_full(gql, SioOptions::default(), |_, _| {}).await
}

pub async fn with_sio(sio: SioOptions) -> Dialects {
    dialects_full(GqlOptions::default(), sio, |_, _| {}).await
}

pub async fn dialects_full(
    gql: GqlOptions,
    sio: SioOptions,
    edit: impl FnOnce(&mut Workspace, &DialectIds),
) -> Dialects {
    let gql = graphql_ws::spawn(gql);
    let sio = sio::spawn(sio);
    let (mut model, ids) = dialects_model(
        &format!("http://127.0.0.1:{}", gql.addr.port()),
        &format!("http://127.0.0.1:{}", sio.addr.port()),
    );
    edit(&mut model, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("dialects-api");
    fs::create_dir_all(&root).unwrap();
    let root = dunce::canonicalize(root).unwrap();
    save_workspace(&root, &model);
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let mut shared_options = options(&store, data.path());
    let mut roots = vec![];
    for (name, pem) in [("gql-ca.pem", &gql.ca_pem), ("sio-ca.pem", &sio.ca_pem)] {
        if let Some(pem) = pem {
            let file = data.path().join(name);
            fs::write(&file, pem).unwrap();
            roots.push(file.to_string_lossy().into_owned());
        }
    }
    if !roots.is_empty() {
        shared_options.network = Some(NetworkSettings {
            ca_cert_paths: roots,
            ..NetworkSettings::default()
        });
    }
    let shared = EngineShared::new(shared_options).unwrap();
    let engine = Engine::with_shared(shared.clone());
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.local)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.local },
            "apiKey".into(),
            API_KEY.into(),
        )
        .await
        .unwrap();
    Dialects {
        tmp,
        root,
        data,
        store,
        shared,
        engine,
        gql,
        sio,
        ids,
        model,
    }
}

impl Dialects {
    /// Applies `edit` to the draft of request `id` (not saved).
    pub async fn edit(&self, id: Id, edit: RequestEdit) {
        self.engine.edit_request(id, edit).await.unwrap();
    }

    pub async fn request(&self, id: Id) -> Request {
        self.engine.request(id).await.unwrap().request
    }

    /// Changes the `graphql_ws` block of request `id` (draft).
    pub async fn gql_spec(&self, id: Id, change: impl FnOnce(&mut GraphqlWsSpec)) {
        let mut spec = self.request(id).await.graphql_ws.unwrap_or_default();
        change(&mut spec);
        self.edit(id, RequestEdit::GraphqlWs(Some(spec))).await;
    }

    /// Changes the `socketio` block of request `id` (draft).
    pub async fn sio_spec(&self, id: Id, change: impl FnOnce(&mut SocketioSpec)) {
        let mut spec = self.request(id).await.socketio.unwrap_or_default();
        change(&mut spec);
        self.edit(id, RequestEdit::Socketio(Some(spec))).await;
    }

    /// Changes the GraphQL body of request `id` (draft).
    pub async fn set_query(&self, id: Id, query: &str, operation_name: Option<&str>, vars: &str) {
        self.edit(
            id,
            RequestEdit::Body(Body::Graphql {
                query: query.into(),
                variables: vars.into(),
                operation_name: operation_name.map(str::to_string),
                extra: Extra::new(),
            }),
        )
        .await;
    }

    /// Opens a session of `id` in tab `tab`, panicking on an error.
    pub async fn live(&self, tab: &str, id: Id) -> Live {
        match open_live(&self.engine, tab, id, SendContext::default()).await {
            Ok(live) => live,
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        }
    }

    /// Opens `id` and waits for `Open`.
    pub async fn open(&self, tab: &str, id: Id) -> (Live, SessionHandshake) {
        let mut live = self.live(tab, id).await;
        let hs = live.opened().await;
        (live, hs)
    }

    /// The error the session of `id` failed with.
    pub async fn failure(&self, tab: &str, id: Id) -> (String, BTreeMap<String, String>) {
        match open_live(&self.engine, tab, id, SendContext::default()).await {
            Err(e) => err_parts(&e),
            Ok(mut live) => live.closed_by_error().await,
        }
    }

    pub async fn history_count(&self) -> usize {
        self.engine.history_idle().await;
        self.engine
            .history_list(history_query())
            .await
            .unwrap()
            .entries
            .len()
    }

    /// History entries newer than the first `before`, waiting (≤ 5 s) for at least one.
    pub async fn new_entries(&self, before: usize) -> Vec<HistorySummary> {
        let until = Instant::now() + WAIT;
        loop {
            self.engine.history_idle().await;
            let page = self.engine.history_list(history_query()).await.unwrap();
            if page.entries.len() > before {
                let n = page.entries.len() - before;
                return page.entries.into_iter().take(n).collect();
            }
            assert!(Instant::now() < until, "no new history entry");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The stored body of history entry `id`, line by line.
    pub async fn body_lines(&self, id: Id) -> Vec<String> {
        self.engine.history_view("hist", id).await.unwrap();
        self.engine
            .response_text("hist", TextMode::Raw, 0, 10_000)
            .await
            .unwrap()
            .lines
    }

    pub fn console(&self) -> Vec<ConsoleEntry> {
        self.engine
            .console_list(ConsoleFilter::default())
            .entries
            .iter()
            .map(|s| self.engine.console_get(s.id).unwrap())
            .collect()
    }
}

pub fn history_query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    }
}

/// JSON rows of history body lines.
pub fn rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

// ---------------------------------------------------------------- errors

pub fn err_parts(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

pub fn err_of<T>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => err_parts(&e),
    }
}

pub fn arg<'a>(args: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    args.get(key).map(String::as_str)
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

pub fn sent_values(sent: &SentRequest, name: &str) -> Vec<String> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .collect()
}

/// Values of `name` (any case) in a header list.
pub fn values(headers: &[(String, String)], name: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .collect()
}

pub fn emit(event: &str, args: &str, ack: bool) -> SioEmit {
    SioEmit {
        event: event.into(),
        args: args.into(),
        ack,
    }
}

pub fn text_msg(text: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Text,
        text: text.into(),
    }
}

// ---------------------------------------------------------------- sessions

/// A live session: its handle and every event, forwarded from the bounded channel the
/// engine writes so that the engine never waits on the test. `seen` keeps every event
/// read so far.
pub struct Live {
    pub tab: String,
    pub handle: SessionHandle,
    pub cancel: CancellationToken,
    pub rx: mpsc::UnboundedReceiver<SessionEvent>,
    pub seen: Vec<SessionEvent>,
}

pub async fn open_live(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
) -> Result<Live, EngineError> {
    let (tx, mut bounded) = mpsc::channel(256);
    let (fwd, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(e) = bounded.recv().await {
            if fwd.send(e).is_err() {
                return;
            }
        }
    });
    let cancel = CancellationToken::new();
    engine
        .open_session(tab, id, ctx, tx, cancel.clone())
        .await
        .map(|handle| Live {
            tab: tab.to_string(),
            handle,
            cancel,
            rx,
            seen: Vec::new(),
        })
}

impl Live {
    /// The next event (≤ 5 s).
    pub async fn next(&mut self) -> SessionEvent {
        self.next_within(WAIT)
            .await
            .expect("no session event within 5 s")
    }

    /// The next event within `max`, `None` when none came.
    pub async fn next_within(&mut self, max: Duration) -> Option<SessionEvent> {
        match tokio::time::timeout(max, self.rx.recv()).await {
            Ok(Some(e)) => {
                self.seen.push(e.clone());
                Some(e)
            }
            _ => None,
        }
    }

    /// The `Open` handshake (panics when the session closes first).
    pub async fn opened(&mut self) -> SessionHandshake {
        loop {
            match self.next().await {
                SessionEvent::Open { handshake } => return handshake,
                SessionEvent::Closed { by, .. } => panic!("closed before open: {by:?}"),
                _ => {}
            }
        }
    }

    /// The first message matching `pred` (other events skipped).
    pub async fn message(&mut self, pred: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
        loop {
            if let SessionEvent::Message(m) = self.next().await
                && pred(&m)
            {
                return m;
            }
        }
    }

    /// The first `Reconnecting` event (other events skipped).
    pub async fn reconnecting(&mut self) -> (u32, u64) {
        loop {
            if let SessionEvent::Reconnecting { attempt, delay_ms } = self.next().await {
                return (attempt, delay_ms);
            }
        }
    }

    /// The `Closed` event (other events skipped).
    pub async fn closed(&mut self) -> (Option<u16>, Option<String>, CloseBy) {
        self.closed_within(WAIT).await
    }

    /// The `Closed` event, within `max` in all.
    pub async fn closed_within(&mut self, max: Duration) -> (Option<u16>, Option<String>, CloseBy) {
        let until = Instant::now() + max;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.next_within(left).await {
                Some(SessionEvent::Closed { code, reason, by }) => return (code, reason, by),
                Some(_) => {}
                None => panic!("no Closed within {max:?}"),
            }
        }
    }

    /// `(code, detail)` of a `Closed {by: error}` event.
    pub async fn closed_by_error(&mut self) -> (String, BTreeMap<String, String>) {
        by_error(self.closed().await.2)
    }

    /// Reads every event for `d`.
    pub async fn drain_for(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if self.next_within(left).await.is_none() {
                return;
            }
        }
    }

    /// Every message read so far.
    pub fn messages(&self) -> Vec<SessionMessage> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                SessionEvent::Message(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn open_count(&self) -> usize {
        self.seen
            .iter()
            .filter(|e| matches!(e, SessionEvent::Open { .. }))
            .count()
    }

    pub fn reconnects(&self) -> usize {
        self.seen
            .iter()
            .filter(|e| matches!(e, SessionEvent::Reconnecting { .. }))
            .count()
    }
}

/// The error of a `CloseBy::Error`.
pub fn by_error(by: CloseBy) -> (String, BTreeMap<String, String>) {
    match by {
        CloseBy::Error { error } => (error.code, error.detail),
        other => panic!("closed by {other:?}, not by an error"),
    }
}

pub fn is(dir: MessageDir, kind: MessageKind) -> impl Fn(&SessionMessage) -> bool {
    move |m| m.dir == dir && m.kind == kind
}

/// A message row of `dir` / `kind` with `event`.
pub fn row(dir: MessageDir, kind: MessageKind, event: &str) -> impl Fn(&SessionMessage) -> bool {
    let event = event.to_string();
    move |m| m.dir == dir && m.kind == kind && m.event.as_deref() == Some(event.as_str())
}

/// Waits (≤ 5 s) until `cond` holds.
pub async fn eventually(mut cond: impl FnMut() -> bool, what: &str) {
    let until = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
