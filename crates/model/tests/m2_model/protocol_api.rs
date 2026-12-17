//! Protocol contract in the model: capabilities per request kind, the protocol
//! traits, the registry, and the session log types moved out of the engine.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_model::protocol_api::{
    HandshakeAnswer, LiveProtocol, Protocol, ProtocolCapabilities, ProtocolError, ProtocolRegistry,
    Row, SetupCx, Step, Transport,
};
use sendrook_model::{Auth, Diagnostic, Request, RequestKind, ResolvedRequest, SessionCmd};

use super::{repo_root, request};

const ALL_KINDS: [RequestKind; 9] = [
    RequestKind::Http,
    RequestKind::Graphql,
    RequestKind::Websocket,
    RequestKind::Sse,
    RequestKind::Grpc,
    RequestKind::Mcp,
    RequestKind::Socketio,
    RequestKind::Mqtt,
    RequestKind::Soap,
];

fn caps(
    one_shot_send: bool,
    live_session: bool,
    receive_only: bool,
    server_retry: bool,
    ws_ping: bool,
    reconnect_default: bool,
) -> ProtocolCapabilities {
    ProtocolCapabilities {
        one_shot_send,
        live_session,
        receive_only,
        server_retry,
        ws_ping,
        reconnect_default,
    }
}

// `capabilities` is a `const fn`.
const SSE_CAPS: ProtocolCapabilities = RequestKind::Sse.capabilities();

#[test]
fn capabilities_match_today() {
    use RequestKind::*;
    let expected = |k: RequestKind| match k {
        Http | Graphql | Soap => caps(true, false, false, false, false, false),
        Websocket => caps(false, true, false, false, true, false),
        Sse => caps(false, true, true, true, false, true),
        Socketio | Mqtt => caps(false, true, false, false, false, true),
        Grpc | Mcp => caps(false, false, false, false, false, false),
    };
    for k in ALL_KINDS {
        let got = k.capabilities();
        let copy = got; // Copy
        assert_eq!(got, expected(k), "{k:?}");
        assert_eq!(copy, got);
    }
    assert_eq!(SSE_CAPS, expected(Sse));
}

#[test]
fn ac06_a_capability_clauses() {
    assert!(RequestKind::Sse.capabilities().receive_only);
    assert!(RequestKind::Http.capabilities().one_shot_send);
    assert!(!RequestKind::Mqtt.capabilities().one_shot_send);
    assert!(RequestKind::Mqtt.capabilities().live_session);
}

/// A live session that is never driven: it only proves the trait shape.
struct NoSession;

impl LiveProtocol for NoSession {
    fn setup(&mut self, cx: SetupCx<'_>) -> Result<Transport, ProtocolError> {
        let SetupCx {
            request,
            auth,
            secrets,
            warnings,
            spec,
        } = cx;
        let _: (
            &mut ResolvedRequest,
            &Auth,
            &mut Vec<String>,
            &mut Vec<Diagnostic>,
            &Request,
        ) = (request, auth, secrets, warnings, spec);
        Ok(Transport::Stream)
    }
    fn handshake(&mut self) -> Result<(Vec<u8>, Row), ProtocolError> {
        unreachable!()
    }
    fn on_handshake_bytes(&mut self, _buf: &mut Vec<u8>) -> Result<HandshakeAnswer, ProtocolError> {
        unreachable!()
    }
    fn handshake_wait(&self) -> Option<Duration> {
        None
    }
    fn handshake_timeout_error(&self, _waited: Duration) -> ProtocolError {
        unreachable!()
    }
    fn start(&mut self, _now: Instant) -> Step {
        unreachable!()
    }
    fn on_bytes(&mut self, _data: &[u8], _now: Instant) -> Step {
        unreachable!()
    }
    fn on_cmd(&mut self, _cmd: &SessionCmd, _now: Instant) -> Result<Step, ProtocolError> {
        unreachable!()
    }
    fn on_close(&mut self) -> Step {
        unreachable!()
    }
    fn on_tick(&mut self, _now: Instant) -> Step {
        unreachable!()
    }
    fn deadline(&self) -> Option<Instant> {
        None
    }
    fn on_lost(&mut self) -> Vec<Row> {
        Vec::new()
    }
    fn refused_while_reconnecting(&self) -> bool {
        false
    }
}

/// A protocol whose `reconnect` answer tells two registrations apart.
struct Fake {
    kind: RequestKind,
    reconnect: bool,
}

impl Protocol for Fake {
    fn kind(&self) -> RequestKind {
        self.kind
    }
    fn reconnect(&self, _request: &Request) -> bool {
        self.reconnect
    }
    fn validate(&self, _request: &Request) -> Result<(), ProtocolError> {
        Err(ProtocolError {
            code: "fake.invalid",
            args: vec![("k", "v".to_string())],
            message: "fake".to_string(),
            user_fixable: true,
        })
    }
    fn session(&self, _spec: &Request) -> Box<dyn LiveProtocol> {
        Box::new(NoSession)
    }
}

#[test]
fn registry_replaces_same_kind() {
    let mut reg = ProtocolRegistry::default();
    assert!(reg.get(RequestKind::Mqtt).is_none());

    let first: Arc<dyn Protocol> = Arc::new(Fake {
        kind: RequestKind::Mqtt,
        reconnect: false,
    });
    reg.register(first.clone());
    let got = reg.get(RequestKind::Mqtt).expect("registered");
    assert!(Arc::ptr_eq(got, &first));

    let second: Arc<dyn Protocol> = Arc::new(Fake {
        kind: RequestKind::Mqtt,
        reconnect: true,
    });
    let snapshot = reg.clone();
    reg.register(second.clone());
    let got = reg.get(RequestKind::Mqtt).expect("still registered");
    assert!(Arc::ptr_eq(got, &second), "the later registration wins");
    assert!(got.reconnect(&request("")));
    assert!(got.validate(&request("")).is_err());
    assert!(reg.get(RequestKind::Http).is_none());
    // Clone is an independent registry.
    assert!(Arc::ptr_eq(
        snapshot.get(RequestKind::Mqtt).expect("clone"),
        &first
    ));
}

#[test]
fn protocol_types_have_the_contract_shape() {
    let _ = [Transport::Stream, Transport::WebSocket];
    let err = ProtocolError {
        code: "x.y",
        args: Vec::new(),
        message: String::new(),
        user_fixable: false,
    };
    let answers = [
        HandshakeAnswer::Pending,
        HandshakeAnswer::Accepted {
            sent_body: None,
            reason: String::new(),
            headers: Vec::new(),
            subprotocol: None,
            row: None,
        },
        HandshakeAnswer::Refused {
            error: err,
            first_keeps_entry: true,
        },
    ];
    for a in answers {
        if let HandshakeAnswer::Retry(row) = a {
            let _: Row = row;
        }
    }
}

#[test]
#[allow(unused_imports)]
fn session_log_items_live_in_model() {
    use sendrook_model::protocol_api::{DialectEvent, PREVIEW_BYTES, WsOut, shown};
    let _ = PREVIEW_BYTES;
}

/// Prod sources of the engine's session module: `session.rs` and `session/**`.
fn engine_session_sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).expect("read source");
                out.push((p.display().to_string(), text));
            }
        }
    }
    let src = repo_root().join("crates/engine/src");
    let mut out = Vec::new();
    let file = src.join("session.rs");
    if let Ok(text) = std::fs::read_to_string(&file) {
        out.push((file.display().to_string(), text));
    }
    walk(&src.join("session"), &mut out);
    assert!(!out.is_empty(), "engine session sources not found");
    out
}

const MOVED: [&str; 6] = [
    "Row",
    "Step",
    "WsOut",
    "DialectEvent",
    "shown",
    "PREVIEW_BYTES",
];

/// Identifier / number tokens of `s` (any other character separates tokens).
fn tokens(s: &str) -> Vec<&str> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .collect()
}

/// A definition (`struct`/`enum`/`type`/`fn`/`const`) of one of `names` in `text`, if any.
fn definition_of(text: &str, names: &[&str]) -> Option<String> {
    tokens(text).windows(2).find_map(|w| {
        (matches!(w[0], "struct" | "enum" | "type" | "fn" | "const") && names.contains(&w[1]))
            .then(|| w.join(" "))
    })
}

/// Text of the engine module file `rel` (`<rel>.rs` or `<rel>/mod.rs`); `None` when gone.
fn engine_module(rel: &str) -> Option<(String, String)> {
    let src = repo_root().join("crates/engine/src");
    [format!("{rel}.rs"), format!("{rel}/mod.rs")]
        .into_iter()
        .map(|f| src.join(f))
        .find_map(|p| Some((p.display().to_string(), std::fs::read_to_string(&p).ok()?)))
}

/// A plain `pub use` statement in `text` naming a moved item, if any
/// (`pub(crate) use` and private `use` are allowed).
fn moved_reexport(text: &str) -> Option<String> {
    text.split(';').find_map(|stmt| {
        let t = tokens(stmt);
        let start = t.windows(2).position(|w| w == ["pub", "use"])?;
        t[start..]
            .iter()
            .find(|x| MOVED.contains(x))
            .map(|x| format!("pub use … {x}"))
    })
}

#[test]
fn moved_session_items_are_gone_from_engine_session() {
    // Where each moved item is defined in the engine today.
    for (module, names) in [
        ("session", &["shown", "PREVIEW_BYTES"][..]),
        (
            "session/dialect",
            &["Row", "Step", "WsOut", "DialectEvent"][..],
        ),
    ] {
        let Some((path, text)) = engine_module(module) else {
            continue;
        };
        if let Some(m) = definition_of(&text, names) {
            panic!("{path} still defines a moved item: {m}");
        }
    }
    for (path, text) in engine_session_sources() {
        if let Some(m) = moved_reexport(&text) {
            panic!("{path} still re-exports a moved item: {m}");
        }
    }
}
