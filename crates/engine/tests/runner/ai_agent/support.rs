//! Fixtures of the agent runner tests: machine E with service A (fake tools T),
//! workspace W, fake provider F and the "send S" helper.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{AiAsk, AiEvent, AiProvider};
use sendrook_test_support::ai::{EchoServer, FakeFormat, FakeProvider, FakeReply, FakeScript};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::ai_support::{ANT_KEY, Machine, Shop, machine};

/// The question of "ask Q".
pub const QUESTION: &str = "find the login request and try it";

/// The 4 tools, in `list()` order.
pub const TOOL_NAMES: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

/// Fake tools T: 4 definitions; every call is recorded and answers the default
/// result of its tool.
#[derive(Default)]
pub struct FakeTools {
    pub calls: Mutex<Vec<(String, Value)>>,
}

fn input_schema(name: &str) -> Value {
    let mut properties = json!({"workspace": {"type": "string"}});
    if name == "get_request" || name == "send_request" {
        properties["request_id"] = json!({"type": "string"});
    }
    json!({"type": "object", "properties": properties, "additionalProperties": false})
}

fn default_result(name: &str) -> Value {
    match name {
        "list_workspaces" => json!({"workspaces": [{"workspace": "/w", "name": "Shop"}]}),
        "list_collections" => json!({"nodes": [{"id": "r1", "kind": "request", "name": "Login",
            "request_kind": "http", "method": "POST", "url": "{{base}}/login"}]}),
        "get_request" => json!({"name": "Login", "method": "POST", "url": "{{base}}/login"}),
        _ => json!({"status": 200, "body": "{}"}),
    }
}

impl Tools for FakeTools {
    fn list(&self) -> Vec<ToolDef> {
        (TOOL_NAMES.iter())
            .map(|name| ToolDef {
                name: (*name).to_owned(),
                title: format!("T {name}"),
                description: format!("D {name}"),
                input_schema: input_schema(name),
                output_schema: json!({"type": "object"}),
                annotations: json!({"readOnlyHint": true}),
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        _cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        self.calls.lock().unwrap().push((name.to_owned(), args));
        let structured = default_result(name);
        Box::pin(async move {
            Ok(ToolResult {
                structured,
                is_error: false,
            })
        })
    }
}

/// Machine E (workspace W open, `Post JSON` aimed at server S) whose service is A,
/// with kind `provider` aimed at fake provider F.
pub struct Fx {
    pub m: Machine,
    pub shop: Shop,
    /// Absolute root of W.
    pub root: PathBuf,
    pub f: FakeProvider,
    pub s: EchoServer,
}

fn format_of(provider: AiProvider) -> FakeFormat {
    match provider {
        AiProvider::Gateway | AiProvider::Anthropic => FakeFormat::Anthropic,
        AiProvider::OpenAi => FakeFormat::OpenAi,
        AiProvider::Ollama => FakeFormat::Ollama,
    }
}

/// Service A: default limits and tools T.
pub fn service_a() -> AiService {
    AiService::new(AiLimits::default()).with_tools(Arc::new(FakeTools::default()))
}

/// E with A, kind `provider` and F answering `replies` in order.
pub async fn fx(provider: AiProvider, replies: Vec<FakeReply>) -> Fx {
    let f = FakeProvider::start(FakeScript {
        format: format_of(provider),
        replies: replies.into(),
        ..FakeScript::default()
    })
    .await;
    let s = EchoServer::start().await;
    let mut m = machine().await;
    m.ai = service_a();
    let shop = m.workspace(&s.url()).await;
    m.enable(provider, &f.base_url());
    m.set_key(provider, ANT_KEY).await;
    let root = m.engine.session_workspace().await.unwrap().1;
    Fx {
        m,
        shop,
        root,
        f,
        s,
    }
}

/// E2: a second engine with another workspace and the same AI settings, aimed at `fx`'s F.
pub async fn second_engine(fx: &Fx, provider: AiProvider) -> Machine {
    let e2 = machine().await;
    e2.workspace(&fx.s.url()).await;
    e2.enable(provider, &fx.f.base_url());
    e2.set_key(provider, ANT_KEY).await;
    e2
}

/// "Ask Q" in agent mode with `question`.
pub fn q(question: &str) -> AiAsk {
    AiAsk {
        request_id: None,
        snapshot_id: None,
        include_body: false,
        include_error: false,
        question: question.into(),
        locale: "en".into(),
        conversation_id: None,
        agent: true,
    }
}

/// `ai_prepare(&E, ask)` from window `"main"`.
pub async fn prepare(
    ai: &AiService,
    engine: &Engine,
    ask: AiAsk,
) -> Result<sendrook_model::AiPreview, EngineError> {
    ai.ai_prepare_from(engine, ask, Some("main".into())).await
}

/// "Send S(p, origin)": the result of `ai_send_from` and every event it sent.
pub async fn send(
    ai: &AiService,
    engine: &Engine,
    preview_id: &str,
    origin: Option<&str>,
) -> (Result<(), EngineError>, Vec<AiEvent>) {
    let (tx, mut rx) = mpsc::channel(256);
    let sent = ai.ai_send_from(
        engine,
        preview_id,
        origin.map(str::to_owned),
        tx,
        CancellationToken::new(),
    );
    let drain = async {
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            events.push(event);
        }
        events
    };
    tokio::join!(sent, drain)
}

/// The code of `result`'s error.
pub fn code<T: std::fmt::Debug>(result: Result<T, EngineError>) -> &'static str {
    result.expect_err("an error").code()
}
