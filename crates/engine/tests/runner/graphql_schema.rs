//! GraphQL schema introspection of a request's endpoint and its cache.
//!
//! The server is a local hyper server that records every request and answers the
//! introspection query on `/graphql` with an 18-type schema; `/graphql-500`,
//! `/graphql-errors`, `/graphql-html` and `/graphql-big` answer the failure cases.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Body, Extra, GraphqlSchemaInfo, HistoryQuery, Id, Item,
    KeyValue, Request, RequestKind, SecretScope, SendContext,
};
use sendrook_script::Limits;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::{
    Fx, bearer, collection, console, environment, request, secret_var, store, team_options, var,
    workspace,
};

const SECRET: &str = "tok-7f3a";
const MAX: usize = 8_388_608;
const TYPES: [(&str, &str); 18] = [
    ("OBJECT", "Query"),
    ("OBJECT", "Mutation"),
    ("OBJECT", "Continent"),
    ("OBJECT", "Country"),
    ("OBJECT", "Language"),
    ("SCALAR", "ID"),
    ("SCALAR", "String"),
    ("SCALAR", "Boolean"),
    ("SCALAR", "Int"),
    ("SCALAR", "Float"),
    ("OBJECT", "__Schema"),
    ("OBJECT", "__Type"),
    ("ENUM", "__TypeKind"),
    ("OBJECT", "__Field"),
    ("OBJECT", "__InputValue"),
    ("OBJECT", "__EnumValue"),
    ("OBJECT", "__Directive"),
    ("ENUM", "__DirectiveLocation"),
];

/// `__schema` with the 18 types; `padding` bytes of description on `Query`.
fn schema(padding: usize) -> Value {
    let types: Vec<Value> = (TYPES.iter())
        .map(|(kind, name)| {
            let description = match *name {
                "Query" if padding > 0 => Value::String("x".repeat(padding)),
                _ => Value::Null,
            };
            json!({"kind": kind, "name": name, "description": description})
        })
        .collect();
    json!({
        "queryType": {"name": "Query"},
        "mutationType": {"name": "Mutation"},
        "subscriptionType": null,
        "types": types,
        "directives": [],
    })
}

// ---------------------------------------------------------------- server

/// One request as the server read it (header names lowercase).
#[derive(Debug, Clone)]
struct Got {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        (self.headers.iter())
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

type Log = Arc<Mutex<Vec<Got>>>;

async fn server() -> (String, Log) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let hits = log.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let hits = hits.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| answer(req, hits.clone()));
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                    .await;
            });
        }
    });
    (base, log)
}

async fn answer(
    req: hyper::Request<hyper::body::Incoming>,
    log: Log,
) -> Result<hyper::Response<String>, Infallible> {
    use hyper::body::Body as _;
    let (parts, body) = req.into_parts();
    let mut body = std::pin::pin!(body);
    let mut bytes = Vec::new();
    while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
        if let Ok(data) = frame.unwrap().into_data() {
            bytes.extend_from_slice(&data);
        }
    }
    let got = Got {
        path: parts.uri.path().to_owned(),
        headers: (parts.headers.iter())
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
            .collect(),
        body: String::from_utf8_lossy(&bytes).into_owned(),
    };
    let introspection = got.body.contains("__schema");
    let (status, content_type, text) = match got.path.as_str() {
        "/graphql-500" => (500, "text/plain", "oops".to_owned()),
        "/graphql-errors" => (
            200,
            "application/json",
            json!({"errors": [{"message": "Cannot query field \"__schema\""}]}).to_string(),
        ),
        "/graphql-html" => (200, "text/html", "<p>no</p>".to_owned()),
        "/graphql-big" => (
            200,
            "application/json",
            json!({"data": {"__schema": schema(MAX + 1024)}}).to_string(),
        ),
        _ if introspection => (
            200,
            "application/json",
            json!({"data": {"__schema": schema(0)}}).to_string(),
        ),
        _ => (200, "application/json", r#"{"data":{}}"#.to_owned()),
    };
    log.lock().unwrap().push(got);
    Ok(hyper::Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(text)
        .unwrap())
}

// ---------------------------------------------------------------- fixture

/// Collection `Protocols` (Bearer `{{token}}`, header `X-Team: ops`) with `Countries`
/// (row `Status eq 404`, which fails), one GraphQL request per failure path and
/// `Chat stream` (websocket); environments `Local` (selected) and `Other`, both
/// pointing at the server, with secret `token` = `tok-7f3a`.
struct Proto {
    fx: Fx,
    _data: TempDir,
    log: Log,
    local: Id,
    other: Id,
    ids: Vec<(String, Id)>,
}

fn gql(name: &str, path: &str) -> Request {
    let mut r = request(name, "POST", &format!("{{{{countriesApi}}}}{path}"));
    r.kind = RequestKind::Graphql;
    r.body = Body::Graphql {
        query: "query Countries { countries { code } }".into(),
        variables: String::new(),
        operation_name: None,
        extra: Extra::new(),
    };
    r
}

async fn proto() -> Proto {
    let (base, log) = server().await;
    let mut countries = gql("Countries", "/graphql");
    countries.assertions = vec![Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "404".into(),
        enabled: true,
        extra: Extra::new(),
    }];
    let host = base.trim_start_matches("http://");
    let mut chat = request("Chat stream", "GET", &format!("ws://{host}/ws/chat"));
    chat.kind = RequestKind::Websocket;
    let mut typing = gql("Typing", "/graphql");
    if let Body::Graphql { variables, .. } = &mut typing.body {
        *variables = r#"{"first": {{$randomInt}}, "continent": }"#.into();
    }
    let requests = vec![
        countries,
        typing,
        gql("Fails", "/graphql-500"),
        gql("Errors", "/graphql-errors"),
        gql("Html", "/graphql-html"),
        gql("Big", "/graphql-big"),
        chat,
    ];
    let ids = (requests.iter()).map(|r| (r.name.clone(), r.id)).collect();
    let mut c = collection(
        "Protocols",
        requests.into_iter().map(Item::Request).collect(),
    );
    c.auth = bearer("{{token}}");
    c.headers = vec![KeyValue::new("X-Team", "ops")];
    let mut ws = workspace(vec![c]);
    let env = |name| environment(name, vec![var("countriesApi", &base), secret_var("token")]);
    let (local, other) = (env("Local"), env("Other"));
    let (local_id, other_id) = (local.id, other.id);
    ws.environments = vec![local, other];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    let fx = Fx::open_on(&ws, engine).await;
    for env in [local_id, other_id] {
        (fx.engine)
            .secret_set(
                SecretScope::Environment { id: env },
                "token".into(),
                SECRET.into(),
            )
            .await
            .unwrap();
    }
    fx.select(local_id).await;
    Proto {
        fx,
        _data: data,
        log,
        local: local_id,
        other: other_id,
        ids,
    }
}

impl Proto {
    fn id(&self, name: &str) -> Id {
        (self.ids.iter()).find(|(n, _)| n == name).unwrap().1
    }

    fn hits(&self) -> Vec<Got> {
        self.log.lock().unwrap().clone()
    }

    async fn schema(&self, name: &str, refresh: bool) -> Result<GraphqlSchemaInfo, EngineError> {
        (self.fx.engine)
            .graphql_schema(self.id(name), SendContext::default(), refresh)
            .await
    }

    async fn history_len(&self) -> usize {
        let engine = &self.fx.engine;
        engine.history_idle().await;
        (engine.history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 0,
        }))
        .await
        .unwrap()
        .entries
        .len()
    }
}

fn arg(e: &EngineError, key: &str) -> String {
    e.args()
        .get(key)
        .cloned()
        .unwrap_or_else(|| panic!("no {key} in {} {:?}", e.code(), e.args()))
}

// ---------------------------------------------------------------- AC-06

#[tokio::test]
async fn ac06_a_introspection_is_sent_with_auth_and_inherited_headers() {
    let p = proto().await;
    let info = p.schema("Countries", false).await.unwrap();
    let hits = p.hits();
    assert_eq!(hits.len(), 1, "{hits:?}");
    let got = &hits[0];
    assert_eq!(got.path, "/graphql");
    assert!(got.body.contains("__schema"), "{}", got.body);
    assert_eq!(
        got.header("authorization"),
        Some(&*format!("Bearer {SECRET}"))
    );
    assert_eq!(got.header("x-team"), Some("ops"));
    assert_eq!(info.type_count, 18);
    let parsed: Value = serde_json::from_str(&info.schema_json).unwrap();
    assert!(parsed.get("queryType").is_some(), "{parsed}");
    assert_eq!(parsed, schema(0));
}

#[tokio::test]
async fn ac06_a_variables_that_are_not_json_do_not_block_introspection() {
    let p = proto().await;
    let info = p.schema("Typing", false).await.unwrap();
    assert_eq!(info.type_count, 18);
    let hits = p.hits();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].body.contains("__schema"), "{}", hits[0].body);
}

#[tokio::test]
async fn ac06_b_cache_by_request_url_and_environment() {
    let p = proto().await;
    let first = p.schema("Countries", false).await.unwrap();
    let again = p.schema("Countries", false).await.unwrap();
    assert_eq!(p.hits().len(), 1, "{:?}", p.hits());
    assert_eq!(again.fetched_unix_ms, first.fetched_unix_ms);
    assert_eq!(again, first);

    p.schema("Countries", true).await.unwrap();
    assert_eq!(p.hits().len(), 2);

    p.fx.select(p.other).await;
    p.schema("Countries", false).await.unwrap();
    assert_eq!(p.hits().len(), 3);
    p.fx.select(p.local).await;
}

#[tokio::test]
async fn ac06_c_no_history_entry_and_one_console_entry() {
    let p = proto().await;
    (p.fx.engine)
        .send_for_tab(
            "t",
            p.id("Countries"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let history = p.history_len().await;
    assert_eq!(history, 1);
    let entries = console(&p.fx.engine).len();
    p.schema("Countries", false).await.unwrap();
    assert_eq!(p.history_len().await, history);
    assert_eq!(console(&p.fx.engine).len(), entries + 1);
}

#[tokio::test]
async fn ac06_d_failed_introspection_names_status_or_server_message() {
    let p = proto().await;
    let e = p.schema("Fails", false).await.unwrap_err();
    assert_eq!(e.code(), "graphql.introspection_failed");
    assert_eq!(arg(&e, "status"), "500");

    let e = p.schema("Errors", false).await.unwrap_err();
    assert_eq!(e.code(), "graphql.introspection_failed");
    assert_eq!(arg(&e, "message"), "Cannot query field \"__schema\"");

    let e = p.schema("Html", false).await.unwrap_err();
    assert_eq!(e.code(), "graphql.introspection_failed");
    assert_eq!(arg(&e, "status"), "200");
}

#[tokio::test]
async fn ac06_e_schema_over_the_limit_is_refused() {
    let p = proto().await;
    let e = p.schema("Big", false).await.unwrap_err();
    assert_eq!(e.code(), "graphql.schema_too_large");
    assert_eq!(arg(&e, "max"), MAX.to_string());
    let bytes: u64 = arg(&e, "bytes").parse().unwrap();
    assert!(bytes > MAX as u64, "{bytes}");
}

#[tokio::test]
async fn ac06_f_websocket_request_is_refused() {
    let p = proto().await;
    let e = p.schema("Chat stream", false).await.unwrap_err();
    assert_eq!(e.code(), "send.kind_unsupported");
    assert_eq!(arg(&e, "kind"), "websocket");
    assert!(p.hits().is_empty(), "{:?}", p.hits());
}

#[tokio::test]
async fn ac06_g_reopening_the_workspace_empties_the_cache() {
    let p = proto().await;
    p.schema("Countries", false).await.unwrap();
    p.fx.engine.open_workspace(p.fx.root()).await.unwrap();
    p.fx.select(p.local).await;
    p.schema("Countries", false).await.unwrap();
    assert_eq!(p.hits().len(), 2, "{:?}", p.hits());
}
