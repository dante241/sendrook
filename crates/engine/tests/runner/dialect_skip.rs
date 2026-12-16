//! Socket.IO and subscription requests refused by send and skipped by runs.
//!
//! `team-api` (trusted) plus collection `Realtime`: `Prices`, `Prices legacy`, `Prices
//! once` (GraphQL subscriptions, `POST {{baseUrl}}/graphql` on the recording fixture
//! server, so any HTTP request or WebSocket upgrade is a hit) and `SIO Notifications`,
//! `SIO root` (`kind: socketio`, pointing at the Socket.IO fixture server, which records
//! every handshake). Collection `Queries` holds GraphQL documents that are not
//! subscriptions (`POST {{baseUrl}}/echo`).

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Body, Diagnostic, EnvironmentSelection, ExportFormat, Extra, GraphqlWsProtocol, GraphqlWsSpec,
    Id, Item, KeyValue, LoadConfig, LoadEvent, LoadOptions, LoadThresholds, Monitor, Request,
    RequestKind, RunOptions, RunRecordReport, RunReport, RunTarget, SavedEmit, Schedule,
    SendContext, SnippetLang, SocketioSpec,
};
use sendrook_monitor::MonitorEngine;
use sendrook_test_support::sio::{self, SioFixture, SioOptions};
use serde_json::Value;

use crate::support::ops::now_ms;
use crate::support::{
    Team, TeamOptions, at, collection, err_of, hits_on, request, team_with, with_code,
};

const ON_PRICE: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";
const ONCE: &str = "subscription Once { price { value } }";
/// A query and a subscription in one document (AC-16.c, AC-16.f).
const TWO_OPERATIONS: &str = "query Q { a }\nsubscription S { b }";

fn graphql(name: &str, url: &str, query: &str, operation_name: Option<&str>) -> Request {
    let mut r = request(name, "POST", url);
    r.kind = RequestKind::Graphql;
    r.body = Body::Graphql {
        query: query.into(),
        variables: String::new(),
        operation_name: operation_name.map(Into::into),
        extra: Extra::new(),
    };
    r
}

fn prices(name: &str, query: &str, operation: &str, protocol: GraphqlWsProtocol) -> Request {
    let mut r = graphql(name, &at("/graphql"), query, Some(operation));
    r.headers = vec![KeyValue::new("Authorization", "Bearer {{token}}")];
    r.graphql_ws = Some(GraphqlWsSpec {
        protocol,
        init_payload: r#"{"token": "{{token}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

fn socketio(name: &str, url: String, spec: SocketioSpec) -> Request {
    let mut r = request(name, "GET", &url);
    r.kind = RequestKind::Socketio;
    r.socketio = Some(spec);
    r
}

struct Ids {
    realtime: Id,
    prices: Id,
    sio_notifications: Id,
    /// `query ""`, two operations without a name, two operations naming the query.
    empty: Id,
    unnamed: Id,
    named_query: Id,
}

struct Fx {
    t: Team,
    sio: SioFixture,
    ids: Ids,
}

impl Fx {
    /// HTTP requests (or upgrades) on the GraphQL subscription URL.
    fn subscription_hits(&self) -> usize {
        hits_on(&self.t.server, "/graphql").len()
    }

    /// Nothing left the engine for the five `Realtime` requests.
    fn assert_nothing_opened(&self) {
        assert_eq!(self.subscription_hits(), 0, "{:?}", self.t.server.hits());
        assert!(
            self.sio.handshakes().is_empty(),
            "{:?}",
            self.sio.handshakes()
        );
    }
}

async fn fixture() -> Fx {
    let sio = sio::spawn(SioOptions::default());
    let p = prices("Prices", ON_PRICE, "OnPrice", GraphqlWsProtocol::Auto);
    let legacy = prices(
        "Prices legacy",
        ON_PRICE,
        "OnPrice",
        GraphqlWsProtocol::Legacy,
    );
    let once = prices("Prices once", ONCE, "Once", GraphqlWsProtocol::Auto);
    let notifications = socketio(
        "SIO Notifications",
        format!("{}?token=1", sio.url("/admin")),
        SocketioSpec {
            auth: r#"{"token": "{{token}}"}"#.into(),
            listeners: vec!["notify".into()],
            messages: vec![SavedEmit {
                name: "Join ops".into(),
                event: "join".into(),
                args: r#"["ops"]"#.into(),
                ack: true,
            }],
            ..SocketioSpec::default()
        },
    );
    let root = socketio("SIO root", sio.url(""), SocketioSpec::default());
    let empty = graphql("Empty", &at("/echo"), "", None);
    let unnamed = graphql("Unnamed", &at("/echo"), TWO_OPERATIONS, None);
    let named_query = graphql("Named query", &at("/echo"), TWO_OPERATIONS, Some("Q"));
    let ids = (p.id, notifications.id, empty.id, unnamed.id, named_query.id);
    let mut realtime_id = None;
    let t = team_with(TeamOptions::default(), |ws, _| {
        let realtime = collection(
            "Realtime",
            [p, legacy, once, notifications, root]
                .into_iter()
                .map(Item::Request)
                .collect(),
        );
        realtime_id = Some(realtime.id);
        ws.collections.push(realtime);
        ws.collections.push(collection(
            "Queries",
            [empty, unnamed, named_query]
                .into_iter()
                .map(Item::Request)
                .collect(),
        ));
    })
    .await;
    t.trust().await;
    Fx {
        t,
        sio,
        ids: Ids {
            realtime: realtime_id.unwrap(),
            prices: ids.0,
            sio_notifications: ids.1,
            empty: ids.2,
            unnamed: ids.3,
            named_query: ids.4,
        },
    }
}

/// Every diagnostic of a run report: the run error and each item's warnings and error.
fn diagnostics(report: &RunReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for item in report.iterations.iter().flat_map(|i| &i.items) {
        out.extend(item.warnings.iter().cloned());
        out.extend(item.error.iter().cloned());
    }
    out
}

/// `kind` of each `code` diagnostic, sorted.
fn kinds_of(list: &[Diagnostic], code: &str) -> Vec<String> {
    let mut kinds: Vec<String> = (with_code(list, code).into_iter())
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

/// Three `graphql_subscription` and two `socketio`: the requests of `Realtime`.
fn five_kinds() -> Vec<String> {
    let mut want = vec!["graphql_subscription".to_string(); 3];
    want.extend(vec!["socketio".to_string(); 2]);
    want
}

fn load_options() -> LoadOptions {
    LoadOptions {
        config: LoadConfig {
            vus: 1,
            rps: None,
            duration_ms: 300,
            ramp_up_ms: 0,
            no_limits: false,
        },
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: Default::default(),
    }
}

// ---------------------------------------------------------------- send

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_sending_a_subscription_is_refused_without_http() {
    let fx = fixture().await;
    for (id, kind) in [
        (fx.ids.prices, "graphql_subscription"),
        (fx.ids.sio_notifications, "socketio"),
    ] {
        let e = err_of(
            (fx.t.engine)
                .execute(id, SendContext::default(), CancellationToken::new())
                .await,
        );
        assert_eq!(e.code(), "send.kind_unsupported", "{kind}: {e:?}");
        assert_eq!(e.args().get("kind").map(String::as_str), Some(kind));
        let e = err_of(
            (fx.t.engine)
                .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
                .await,
        );
        assert_eq!(e.code(), "send.kind_unsupported", "{kind}: {e:?}");
        assert_eq!(e.args().get("kind").map(String::as_str), Some(kind));
    }
    fx.assert_nothing_opened();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_ac16_f_documents_that_are_not_subscriptions_post_over_http() {
    let fx = fixture().await;
    // `operation_name: Q` picks the query (AC-16.c); `""` and two operations without a
    // name are no subscription either (AC-16.f): all POST like any GraphQL request.
    for (n, id) in [fx.ids.named_query, fx.ids.empty, fx.ids.unnamed]
        .into_iter()
        .enumerate()
    {
        let sent = (fx.t.engine)
            .execute(id, SendContext::default(), CancellationToken::new())
            .await;
        assert!(sent.is_ok(), "{sent:?}");
        let hits = hits_on(&fx.t.server, "/echo");
        assert_eq!(hits.len(), n + 1, "{hits:?}");
        assert_eq!(hits[n].method, "POST", "{:?}", hits[n]);
    }
}

// ---------------------------------------------------------------- runs

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_run_skips_every_socketio_and_subscription_request() {
    let fx = fixture().await;
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let report = (fx.t.engine)
        .run_collection(
            RunTarget::Item(fx.ids.realtime),
            RunOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let items: Vec<_> = report.iterations.iter().flat_map(|i| &i.items).collect();
    for item in &items {
        assert_eq!(
            kinds_of(&item.warnings, "run.kind_skipped").len(),
            1,
            "{item:?}"
        );
    }
    let all = diagnostics(&report);
    assert_eq!(kinds_of(&all, "run.kind_skipped"), five_kinds(), "{all:?}");
    assert_eq!(report.totals.skipped, 5, "{:?}", report.totals);
    assert_eq!(report.totals.failed, 0, "{:?}", report.totals);
    fx.assert_nothing_opened();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_load_test_skips_every_socketio_and_subscription_request() {
    let fx = fixture().await;
    let target = RunTarget::Item(fx.ids.realtime);
    let plan = (fx.t.engine)
        .load_plan(target, &load_options())
        .await
        .unwrap();
    assert_eq!(
        kinds_of(&plan.warnings, "run.kind_skipped"),
        five_kinds(),
        "{plan:?}"
    );
    assert!(plan.requests.is_empty(), "{:?}", plan.requests);

    let (tx, mut rx) = mpsc::channel(256);
    let events = tokio::spawn(async move {
        let mut started = Vec::new();
        while let Some(e) = rx.recv().await {
            if let LoadEvent::Started { warnings, .. } = e {
                started = warnings;
            }
        }
        started
    });
    let report = (fx.t.engine)
        .load_test(target, load_options(), tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(kinds_of(&report.warnings, "run.kind_skipped"), five_kinds());
    assert_eq!(
        kinds_of(&events.await.unwrap(), "run.kind_skipped"),
        five_kinds()
    );
    fx.assert_nothing_opened();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_monitor_skips_every_socketio_and_subscription_request() {
    let fx = fixture().await;
    let monitor = Monitor {
        id: Id::new(),
        workspace_id: fx.t.ws.id,
        root: fx.t.root().to_string_lossy().into_owned(),
        name: "Realtime".into(),
        target: RunTarget::Item(fx.ids.realtime),
        target_path: "realtime".into(),
        environment: Some("Development".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let ran = fx.t.engine.run_monitor(&monitor, now_ms()).await.unwrap();
    assert!(ran.recorded, "{ran:?}");
    let record = fx.t.engine.run_history_get(ran.summary.id).await.unwrap();
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("no collection report: {record:?}");
    };
    assert_eq!(
        kinds_of(&diagnostics(&report), "run.kind_skipped"),
        five_kinds()
    );
    assert_eq!(report.totals.skipped, 5, "{:?}", report.totals);
    fx.assert_nothing_opened();
}

// ---------------------------------------------------------------- export

/// Every object of `v` (at any depth) that has a `request` key: the Postman items.
fn postman_items(v: &Value, out: &mut Vec<Value>) {
    match v {
        Value::Object(map) => {
            if map.contains_key("request") {
                out.push(v.clone());
            }
            map.values().for_each(|x| postman_items(x, out));
        }
        Value::Array(list) => list.iter().for_each(|x| postman_items(x, out)),
        _ => {}
    }
}

/// Every object key of `v`, at any depth.
fn keys(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, x) in map {
                out.push(k.clone());
                keys(x, out);
            }
        }
        Value::Array(list) => list.iter().for_each(|x| keys(x, out)),
        _ => {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_collection_exports_skip_socketio() {
    let fx = fixture().await;
    for format in [
        ExportFormat::Postman,
        ExportFormat::Har,
        ExportFormat::Openapi3,
    ] {
        let exported = (fx.t.engine)
            .export_items(fx.ids.realtime, format)
            .await
            .unwrap();
        assert_eq!(
            kinds_of(&exported.warnings, "export.kind_skipped"),
            ["socketio", "socketio"],
            "{format:?}: {:?}",
            exported.warnings
        );
        // `Realtime` holds two Socket.IO requests: one warning each.
        for name in ["SIO Notifications", "SIO root"] {
            assert!(
                !exported.text.contains(name),
                "{format:?}: {name} in\n{}",
                exported.text
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_curl_and_snippets_of_socketio_unsupported() {
    let fx = fixture().await;
    for lang in [SnippetLang::Curl, SnippetLang::PythonRequests] {
        let e = err_of(
            (fx.t.engine)
                .export_snippet(fx.ids.sio_notifications, lang, EnvironmentSelection::Active)
                .await,
        );
        assert_eq!(e.code(), "export.kind_unsupported", "{lang:?}: {e:?}");
        assert_eq!(
            e.args().get("kind").map(String::as_str),
            Some("socketio"),
            "{lang:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_postman_exports_prices_as_graphql_without_graphql_ws() {
    let fx = fixture().await;
    let exported = (fx.t.engine)
        .export_items(fx.ids.realtime, ExportFormat::Postman)
        .await
        .unwrap();
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let mut items = Vec::new();
    postman_items(&doc, &mut items);
    let mut names: Vec<&str> = items.iter().filter_map(|i| i["name"].as_str()).collect();
    names.sort();
    assert_eq!(names, ["Prices", "Prices legacy", "Prices once"], "{doc}");
    let p = (items.iter())
        .find(|i| i["name"] == "Prices")
        .expect("Prices");
    assert_eq!(p["request"]["body"]["mode"], "graphql", "{p}");
    assert_eq!(p["request"]["body"]["graphql"]["query"], ON_PRICE, "{p}");
    let mut all = Vec::new();
    keys(&doc, &mut all);
    for key in all {
        assert!(
            !key.contains("graphql_ws") && !key.contains("init_payload"),
            "{key} in {doc}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_curl_of_prices_posts_json() {
    let fx = fixture().await;
    let curl = (fx.t.engine)
        .export_snippet(
            fx.ids.prices,
            SnippetLang::Curl,
            EnvironmentSelection::Active,
        )
        .await
        .unwrap();
    // Boundary of AC-18: cURL of `Prices` is the JSON POST GraphQL requests export as.
    assert!(curl.text.contains("POST"), "{}", curl.text);
    assert!(curl.text.contains("OnPrice"), "{}", curl.text);
}
