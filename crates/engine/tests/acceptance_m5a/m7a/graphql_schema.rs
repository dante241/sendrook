//! AC-06: introspection on demand, its cache and its errors.

use sendrook_model::{Environment, EnvironmentSelection, Id, SendContext};
use serde_json::Value;

use super::support::*;

fn introspections(fx: &Proto) -> usize {
    fx.gql
        .on("/graphql")
        .iter()
        .filter(|h| h.body_text().contains("__schema"))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_introspection_with_auth_and_inherited_headers() {
    let fx = proto_with(|ws, _| {
        protocols_mut(ws).headers = vec![kv("X-Team", "core")];
    })
    .await;
    let info = fx
        .engine
        .graphql_schema(fx.ids.countries, SendContext::default(), false)
        .await
        .unwrap();
    let hits = fx.gql.on("/graphql");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].body_text().contains("__schema"));
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(hits[0].header("x-team").as_deref(), Some("core"));
    assert_eq!(info.type_count, 18);
    let schema: Value = serde_json::from_str(&info.schema_json).unwrap();
    assert!(schema.get("queryType").is_some(), "{schema}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_cached_per_env_refresh_fetches_again() {
    let mut other: Option<Id> = None;
    let fx = proto_with(|ws, _| {
        let mut env: Environment = ws.environments[0].clone();
        env.id = Id::new();
        env.name = "Local 2".into();
        other = Some(env.id);
        ws.environments.push(env);
    })
    .await;
    let get = |refresh: bool, env: EnvironmentSelection| {
        let ctx = SendContext {
            environment: env,
            ..SendContext::default()
        };
        fx.engine.graphql_schema(fx.ids.countries, ctx, refresh)
    };
    let first = get(false, EnvironmentSelection::Active).await.unwrap();
    assert_eq!(introspections(&fx), 1);
    let second = get(false, EnvironmentSelection::Active).await.unwrap();
    assert_eq!(introspections(&fx), 1);
    assert_eq!(second.fetched_unix_ms, first.fetched_unix_ms);
    get(true, EnvironmentSelection::Active).await.unwrap();
    assert_eq!(introspections(&fx), 2);
    get(false, EnvironmentSelection::Id(other.unwrap()))
        .await
        .unwrap();
    assert_eq!(introspections(&fx), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_no_history_one_console_entry() {
    let fx = proto().await;
    let history = fx.history_count().await;
    let console = fx.console().len();
    fx.engine
        .graphql_schema(fx.ids.countries, SendContext::default(), false)
        .await
        .unwrap();
    assert_eq!(fx.history_count().await, history);
    assert_eq!(fx.console().len(), console + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_failed_introspection_errors() {
    let mut ids = Vec::new();
    let fx = proto_with(|ws, _| {
        for path in ["/graphql-500", "/graphql-errors", "/graphql-html"] {
            ids.push(add(ws, gql_request(path, path, "")));
        }
    })
    .await;
    let mut results = Vec::new();
    for id in &ids {
        results.push(err_of(
            fx.engine
                .graphql_schema(*id, SendContext::default(), false)
                .await,
        ));
    }
    let (code, args) = &results[0];
    assert_eq!(code, "graphql.introspection_failed");
    assert_eq!(args.get("status").map(String::as_str), Some("500"));
    let (code, args) = &results[1];
    assert_eq!(code, "graphql.introspection_failed");
    assert_eq!(
        args.get("message").map(String::as_str),
        Some("Cannot query field \"__schema\"")
    );
    let (code, args) = &results[2];
    assert_eq!(code, "graphql.introspection_failed");
    assert_eq!(args.get("status").map(String::as_str), Some("200"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_schema_over_8_mib_refused() {
    let mut id = None;
    let fx = proto_with(|ws, _| id = Some(add(ws, gql_request("Big", "/graphql-big", "")))).await;
    let (code, args) = err_of(
        fx.engine
            .graphql_schema(id.unwrap(), SendContext::default(), false)
            .await,
    );
    assert_eq!(code, "graphql.schema_too_large");
    assert_eq!(args.get("max").map(String::as_str), Some("8388608"));
    let bytes: u64 = args["bytes"].parse().unwrap();
    assert!(bytes > 8_388_608, "{bytes}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_websocket_request_unsupported() {
    let fx = proto().await;
    let (code, args) = err_of(
        fx.engine
            .graphql_schema(fx.ids.chat, SendContext::default(), false)
            .await,
    );
    assert_eq!(code, "send.kind_unsupported");
    assert_eq!(args.get("kind").map(String::as_str), Some("websocket"));
    assert_eq!(fx.ws.connections(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_g_reopening_the_workspace_empties_the_cache() {
    let fx = proto().await;
    fx.engine
        .graphql_schema(fx.ids.countries, SendContext::default(), false)
        .await
        .unwrap();
    assert_eq!(introspections(&fx), 1);
    fx.engine.open_workspace(&fx.root).await.unwrap();
    fx.engine
        .select_environment(Some(fx.ids.local))
        .await
        .unwrap();
    fx.engine
        .graphql_schema(fx.ids.countries, SendContext::default(), false)
        .await
        .unwrap();
    assert_eq!(introspections(&fx), 2);
}
