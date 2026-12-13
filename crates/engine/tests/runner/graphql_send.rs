//! GraphQL requests sent by the engine: wire body, headers, variables, history,
//! console, template and leak warnings, and the realtime kinds a send refuses.
//!
//! The server is a local hyper server that records every request (method, path,
//! headers, body) and answers 200 with a fixed GraphQL result.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use sendrook_engine::{CancellationToken, Engine, EngineShared};
use sendrook_model::{
    Body, Extra, HeaderOriginKind, HistoryBody, HistoryQuery, Id, Item, RawLang, Request,
    RequestKind, SecretScope, SendContext, TemplateField, TemplateIssue,
};
use sendrook_script::Limits;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::{
    Fx, bearer, collection, completed, console, dump, environment, err_of, origin_kind, request,
    secret_var, store, team_options, var, workspace,
};

const QUERY: &str = "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n    countries {\n      code\n      name\n      capital\n    }\n  }\n}\n";
const VARIABLES: &str = r#"{"continent": "{{continent}}"}"#;
const GRAPHQL_ACCEPT: &str = "application/graphql-response+json, application/json";
const DATA: &str = r#"{"data":{"continent":{"name":"Asia","countries":[{"code":"VN","name":"Vietnam"},{"code":"JP","name":"Japan"}]}}}"#;
const SECRET: &str = "tok-7f3a";
const AWS: &str = "AKIAIOSFODNN7EXAMPLE";

// ---------------------------------------------------------------- server

/// One request as the server read it (header names lowercase).
#[derive(Debug, Clone)]
struct Got {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Got {
    fn values(&self, name: &str) -> Vec<String> {
        (self.headers.iter())
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.text()))
    }
}

type Log = Arc<Mutex<Vec<Got>>>;

/// `http://127.0.0.1:<port>` of a hyper server recording every request.
async fn graphql_server() -> (String, Log) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let hits = log.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let hits = hits.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| record(req, hits.clone()));
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                    .await;
            });
        }
    });
    (base, log)
}

async fn record(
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
    log.lock().unwrap().push(Got {
        method: parts.method.to_string(),
        path: parts.uri.path().to_owned(),
        headers: (parts.headers.iter())
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
            .collect(),
        body: bytes,
    });
    Ok(hyper::Response::builder()
        .header("content-type", "application/json")
        .body(DATA.to_owned())
        .unwrap())
}

// ---------------------------------------------------------------- fixture

/// Collection `Protocols` (Bearer `{{token}}`) with `Countries`, `Chat stream` and
/// `Live prices`; environment `Local` selected (`countriesApi`, `continent` = `AS`,
/// secret `token` = `tok-7f3a`).
struct Proto {
    fx: Fx,
    _data: TempDir,
    log: Log,
    local: Id,
    countries: Id,
    chat: Id,
    live: Id,
}

fn graphql(query: &str, variables: &str, operation_name: Option<&str>) -> Body {
    Body::Graphql {
        query: query.into(),
        variables: variables.into(),
        operation_name: operation_name.map(Into::into),
        extra: Extra::new(),
    }
}

/// `proto-api` with `Countries` changed by `edit` before it is saved.
async fn proto(edit: impl FnOnce(&mut Request)) -> Proto {
    let (base, log) = graphql_server().await;
    let mut countries = request("Countries", "POST", "{{countriesApi}}/graphql");
    countries.kind = RequestKind::Graphql;
    countries.body = graphql(QUERY, VARIABLES, Some("Countries"));
    edit(&mut countries);
    let host = base.trim_start_matches("http://");
    let mut chat = request(
        "Chat stream",
        "GET",
        &format!("ws://{host}/ws/chat?room=ops"),
    );
    chat.kind = RequestKind::Websocket;
    let mut live = request("Live prices", "GET", &format!("{base}/sse/prices"));
    live.kind = RequestKind::Sse;
    let ids = (countries.id, chat.id, live.id);
    let mut c = collection(
        "Protocols",
        vec![
            Item::Request(countries),
            Item::Request(chat),
            Item::Request(live),
        ],
    );
    c.auth = bearer("{{token}}");
    let mut ws = workspace(vec![c]);
    let env = environment(
        "Local",
        vec![
            var("countriesApi", &base),
            var("continent", "AS"),
            secret_var("token"),
        ],
    );
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    fx.engine
        .secret_set(
            SecretScope::Environment { id: local },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Proto {
        fx,
        _data: data,
        log,
        local,
        countries: ids.0,
        chat: ids.1,
        live: ids.2,
    }
}

impl Proto {
    fn hits(&self) -> Vec<Got> {
        self.log.lock().unwrap().clone()
    }

    /// The only request the server got.
    fn one(&self) -> Got {
        let hits = self.hits();
        assert_eq!(hits.len(), 1, "{hits:?}");
        hits[0].clone()
    }

    /// Sends `Countries` as a tab does (recorded in history); its wire request.
    async fn send_tab(&self) -> sendrook_model::SentRequest {
        let view = (self.fx.engine)
            .send_for_tab(
                "t",
                self.countries,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("cancelled");
        view.sent.expect("no sent request")
    }

    async fn issues(&self, code: &str) -> Vec<TemplateIssue> {
        let ctx = self
            .fx
            .engine
            .variable_context(self.countries)
            .await
            .unwrap();
        ctx.issues
            .into_iter()
            .filter(|i| i.diagnostic.code == code)
            .collect()
    }
}

/// Top-level keys of a JSON object text, in the order they are written.
fn key_order(text: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(text).unwrap();
    let mut keys: Vec<(usize, String)> = (value.as_object().unwrap().keys())
        .map(|k| {
            let at = text
                .find(&format!("\"{k}\":"))
                .or_else(|| text.find(&format!("\"{k}\" :")));
            (
                at.unwrap_or_else(|| panic!("key {k} not in {text}")),
                k.clone(),
            )
        })
        .collect();
    keys.sort();
    keys.into_iter().map(|(_, k)| k).collect()
}

// ---------------------------------------------------------------- AC-04

#[tokio::test]
async fn ac04_a_countries_posts_query_variables_operation_name_in_order() {
    let p = proto(|_| {}).await;
    completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/graphql")
    );
    assert_eq!(
        got.json(),
        json!({"query": QUERY, "variables": {"continent": "AS"}, "operationName": "Countries"})
    );
    assert_eq!(
        key_order(&got.text()),
        ["query", "variables", "operationName"]
    );
}

#[tokio::test]
async fn ac04_b_empty_variables_and_no_operation_name_are_omitted() {
    for variables in ["", "  \n\t "] {
        let p = proto(|r| r.body = graphql(QUERY, variables, None)).await;
        completed(p.fx.send(p.countries).await.unwrap());
        assert_eq!(
            p.one().json(),
            json!({"query": QUERY}),
            "variables {variables:?}"
        );
    }
}

#[tokio::test]
async fn ac04_c_invalid_variables_fail_before_the_network() {
    let p = proto(|r| r.body = graphql(QUERY, r#"{"continent": }"#, Some("Countries"))).await;
    let e = err_of(p.fx.send(p.countries).await);
    assert_eq!(e.code(), "graphql.variables_invalid");
    let args = e.args();
    assert_eq!(args.get("line").map(String::as_str), Some("1"), "{args:?}");
    assert_eq!(
        args.get("column").map(String::as_str),
        Some("15"),
        "{args:?}"
    );
    assert!(p.hits().is_empty(), "{:?}", p.hits());
}

#[tokio::test]
async fn ac04_d_auto_content_type_and_graphql_accept_overridable() {
    let p = proto(|_| {}).await;
    let (_, sent, _) = completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert_eq!(got.values("content-type"), ["application/json"]);
    assert_eq!(got.values("accept"), [GRAPHQL_ACCEPT]);
    assert_eq!(origin_kind(&sent, "Accept"), HeaderOriginKind::Auto);

    let p =
        proto(|r| r.headers = vec![sendrook_model::KeyValue::new("Accept", "application/json")])
            .await;
    completed(p.fx.send(p.countries).await.unwrap());
    assert_eq!(p.one().values("accept"), ["application/json"]);

    let p = proto(|r| r.disabled_auto_headers = vec!["Content-Type".into()]).await;
    completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert!(got.values("content-type").is_empty(), "{:?}", got.headers);
    assert_eq!(got.json()["query"], QUERY);
}

#[tokio::test]
async fn ac04_e_graphql_written_as_get_is_sent_as_post() {
    let p = proto(|r| r.method = "GET".into()).await;
    let (_, sent, _) = completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert_eq!(got.method, "POST");
    assert_eq!(sent.method, "POST");
    assert_eq!(got.json()["operationName"], "Countries");
}

#[tokio::test]
async fn ac04_g_sent_request_history_and_console_carry_the_wire_body() {
    let p = proto(|_| {}).await;
    let sent = p.send_tab().await;
    let got = p.one();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.body_size, got.body.len() as u64);

    let engine = &p.fx.engine;
    engine.history_idle().await;
    let page = engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(p.countries),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1, "{:?}", page.entries);
    assert_eq!(page.entries[0].method, "POST");
    assert_eq!(page.entries[0].status, Some(200));
    let entry = engine.history_get(page.entries[0].id).await.unwrap();
    match &entry.request_body {
        HistoryBody::Text { text, .. } => {
            assert_eq!(serde_json::from_str::<Value>(text).unwrap(), got.json());
        }
        other => panic!("history body {other:?}"),
    }

    let entries: Vec<_> = (console(engine).into_iter())
        .filter(|e| e.request_id == p.countries)
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = &entries[0];
    assert_eq!(
        e.sent.as_ref().map(|s| s.body_size),
        Some(got.body.len() as u64)
    );
    let body = e.response.as_ref().and_then(|r| r.body.text.clone());
    let body: Value = serde_json::from_str(&body.expect("no console response body")).unwrap();
    assert_eq!(body, serde_json::from_str::<Value>(DATA).unwrap());
}

#[tokio::test]
async fn ac04_h_hand_edited_raw_body_is_sent_as_written() {
    let raw = r#"{"hand":"made"}"#;
    let p = proto(|r| {
        r.method = "PUT".into();
        r.body = Body::Raw {
            lang: RawLang::Json,
            text: raw.into(),
            extra: Extra::new(),
        };
    })
    .await;
    completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert_eq!(got.method, "PUT");
    assert_eq!(got.text(), raw);
    assert!(
        !got.values("accept").iter().any(|v| v == GRAPHQL_ACCEPT),
        "{:?}",
        got.headers
    );
}

#[tokio::test]
async fn ac04_i_disabled_accept_sends_no_graphql_accept() {
    let p = proto(|r| r.disabled_auto_headers = vec!["Accept".into()]).await;
    completed(p.fx.send(p.countries).await.unwrap());
    let got = p.one();
    assert!(
        !got.values("accept").iter().any(|v| v == GRAPHQL_ACCEPT),
        "{:?}",
        got.headers
    );
    assert_eq!(got.json()["variables"], json!({"continent": "AS"}));
}

// ---------------------------------------------------------------- AC-05

/// UTF-16 offset of the first `needle` in `text`.
fn offset(text: &str, needle: &str) -> u32 {
    text[..text.find(needle).unwrap()].encode_utf16().count() as u32
}

fn undefined_on<'a>(issues: &'a [TemplateIssue], field: &TemplateField) -> &'a TemplateIssue {
    issues
        .iter()
        .find(|i| {
            &i.field == field && i.diagnostic.args.get("name").map(String::as_str) == Some("nope")
        })
        .unwrap_or_else(|| panic!("no template.undefined `nope` on {field:?}: {issues:?}"))
}

#[tokio::test]
async fn ac05_a_undefined_variable_is_located_in_its_graphql_field() {
    let variables = r#"{"continent": "{{continent}}", "x": "{{nope}}"}"#;
    let p = proto(|r| r.body = graphql(QUERY, variables, None)).await;
    let issues = p.issues("template.undefined").await;
    let i = undefined_on(&issues, &TemplateField::GraphqlVariables);
    let at = offset(variables, "{{nope}}");
    assert_eq!((i.start, i.end), (at, at + 8));

    let query = "query Q { continent(code: \"{{nope}}\") { name } }";
    let p = proto(|r| r.body = graphql(query, "", None)).await;
    let issues = p.issues("template.undefined").await;
    let i = undefined_on(&issues, &TemplateField::GraphqlQuery);
    let at = offset(query, "{{nope}}");
    assert_eq!((i.start, i.end), (at, at + 8));
}

#[tokio::test]
async fn ac05_b_variable_used_in_variables_counts_as_referenced() {
    let p = proto(|_| {}).await;
    let used =
        p.fx.engine
            .environment_usage(p.local, Some("continent"))
            .await
            .unwrap();
    assert_eq!(used, 1);
    assert!(p.issues("template.undefined").await.is_empty());
}

#[tokio::test]
async fn ac05_c_secret_in_variables_is_masked_in_history_and_console() {
    let variables = r#"{"continent": "{{continent}}", "token": "{{token}}"}"#;
    let p = proto(|r| r.body = graphql(QUERY, variables, Some("Countries"))).await;
    p.send_tab().await;
    assert_eq!(p.one().json()["variables"]["token"], SECRET);

    let engine = &p.fx.engine;
    engine.history_idle().await;
    let page = engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(p.countries),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let entry = engine.history_get(page.entries[0].id).await.unwrap();
    match &entry.request_body {
        HistoryBody::Text { text, .. } => {
            assert!(text.contains("***"), "{text}");
            assert!(!text.contains(SECRET), "{text}");
        }
        other => panic!("history body {other:?}"),
    }
    assert!(!dump(&entry).contains(SECRET));

    let e = (console(engine).into_iter())
        .find(|e| e.request_id == p.countries)
        .expect("no console entry");
    let text = dump(&e);
    assert!(text.contains("***"), "{text}");
    assert!(!text.contains(SECRET), "{text}");
}

/// Sends `Countries` (body `body`) with secret `token` = `secret`; the history entry
/// and console entry of the send, as text.
async fn masked_send(body: Body, secret: &str) -> (Got, String, String) {
    let p = proto(|r| r.body = body).await;
    (p.fx.engine)
        .secret_set(
            SecretScope::Environment { id: p.local },
            "token".into(),
            secret.into(),
        )
        .await
        .unwrap();
    p.send_tab().await;
    let engine = &p.fx.engine;
    engine.history_idle().await;
    let page = engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(p.countries),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let entry = engine.history_get(page.entries[0].id).await.unwrap();
    let e = (console(engine).into_iter())
        .find(|e| e.request_id == p.countries)
        .expect("no console entry");
    (p.one(), dump(&entry), dump(&e))
}

#[tokio::test]
async fn ac05_c_secret_escaped_or_reserialized_in_the_body_is_masked() {
    let secret = r#"p"w\1"#;
    let query = "query Q { login(key: \"{{token}}\") { ok } }";
    let (got, history, console) = masked_send(graphql(query, "", None), secret).await;
    assert_eq!(
        got.json()["query"],
        format!("query Q {{ login(key: \"{secret}\") {{ ok }} }}")
    );
    // The entries are dumped with `Debug`, which escapes once more.
    let escaped = r#"p\"w\\1"#;
    for text in [&history, &console] {
        for form in [secret, escaped] {
            let debug = format!("{form:?}");
            assert!(
                !text.contains(&debug[1..debug.len() - 1]),
                "{form} in {text}"
            );
        }
    }

    let secret = r#"{"user": "svc", "zone": "eu-7f3a"}"#;
    let body = graphql(QUERY, r#"{"creds": {{token}}}"#, None);
    let (got, history, console) = masked_send(body, secret).await;
    assert_eq!(got.json()["variables"]["creds"]["zone"], "eu-7f3a");
    for text in [&history, &console] {
        assert!(!text.contains("eu-7f3a"), "{text}");
    }
}

#[tokio::test]
async fn ac05_d_plaintext_secret_in_query_or_variables_is_reported_by_field() {
    let query = format!("query Q {{ login(key: \"{AWS}\") {{ ok }} }}");
    let p = proto(|r| r.body = graphql(&query, "", None)).await;
    let issues = p.issues("secret.plaintext").await;
    assert!(
        issues.iter().any(|i| i.field == TemplateField::GraphqlQuery
            && i.diagnostic.args.get("field").map(String::as_str) == Some("graphql.query")),
        "{issues:?}"
    );

    let variables = format!(r#"{{"key": "{AWS}"}}"#);
    let p = proto(|r| r.body = graphql(QUERY, &variables, None)).await;
    let issues = p.issues("secret.plaintext").await;
    assert!(
        issues
            .iter()
            .any(|i| i.field == TemplateField::GraphqlVariables
                && i.diagnostic.args.get("field").map(String::as_str) == Some("graphql.variables")),
        "{issues:?}"
    );
}

// ---------------------------------------------------------------- AC-15

#[tokio::test]
async fn ac15_e_sending_a_realtime_request_is_refused() {
    let p = proto(|_| {}).await;
    for (id, kind) in [(p.live, "sse"), (p.chat, "websocket")] {
        let e = err_of(
            p.fx.engine
                .execute(id, SendContext::default(), CancellationToken::new())
                .await,
        );
        assert_eq!(e.code(), "send.kind_unsupported");
        assert_eq!(e.args().get("kind").map(String::as_str), Some(kind));
    }
    assert!(p.hits().is_empty(), "{:?}", p.hits());
}
