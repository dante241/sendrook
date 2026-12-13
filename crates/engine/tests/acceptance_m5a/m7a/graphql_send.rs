//! AC-04: sending a GraphQL request; AC-05: variables, leaks and masking in its fields.

use sendrook_model::{HistoryBody, RawLang, TemplateField};
use serde_json::{Value, json};

use super::support::*;

fn wire(fx: &Proto) -> Hit {
    let hits = fx.gql.on("/graphql");
    assert_eq!(hits.len(), 1, "{hits:?}");
    hits.into_iter().next().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_countries_posts_query_variables_operation_in_order() {
    let fx = proto().await;
    fx.ok(fx.ids.countries).await;
    let hit = wire(&fx);
    assert_eq!(hit.method, "POST");
    let body = hit.body_text();
    assert_eq!(key_order(&body), ["query", "variables", "operationName"]);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["query"], json!(COUNTRIES_QUERY));
    assert_eq!(v["variables"], json!({"continent": "AS"}));
    assert_eq!(v["operationName"], json!("Countries"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_empty_variables_and_no_operation_are_left_out() {
    for variables in ["", "  \n "] {
        let mut id = None;
        let fx = proto_with(|ws, _| {
            id = Some(add(ws, gql_request("Bare", "/graphql", variables)));
        })
        .await;
        fx.ok(id.unwrap()).await;
        let body = wire(&fx).body_text();
        assert_eq!(key_order(&body), ["query"], "{body}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_invalid_variables_fail_before_sending() {
    let mut id = None;
    let fx = proto_with(|ws, _| {
        id = Some(add(
            ws,
            gql_request("Broken", "/graphql", "{\"continent\": }"),
        ));
    })
    .await;
    let (code, args) = err_of(fx.exec(id.unwrap()).await);
    assert_eq!(code, "graphql.variables_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert_eq!(args.get("column").map(String::as_str), Some("15"));
    assert_eq!(fx.gql.hits().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_automatic_headers_and_overrides() {
    let fx = proto().await;
    fx.ok(fx.ids.countries).await;
    let hit = wire(&fx);
    assert_eq!(hit.header_all("content-type"), ["application/json"]);
    assert_eq!(
        hit.header_all("accept"),
        ["application/graphql-response+json, application/json"]
    );

    let (mut user_accept, mut no_ct) = (None, None);
    let fx = proto_with(|ws, _| {
        let mut r = gql_request("UserAccept", "/graphql", "");
        r.headers = vec![kv("Accept", "application/json")];
        user_accept = Some(add(ws, r));
        let mut r = gql_request("NoCt", "/graphql", "");
        r.disabled_auto_headers = vec!["Content-Type".into()];
        no_ct = Some(add(ws, r));
    })
    .await;
    fx.ok(user_accept.unwrap()).await;
    let hit = wire(&fx);
    assert_eq!(hit.header_all("accept"), ["application/json"]);
    fx.ok(no_ct.unwrap()).await;
    let last = fx.gql.on("/graphql").pop().unwrap();
    assert!(last.header("content-type").is_none(), "{last:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_graphql_file_with_get_is_posted() {
    let fx = proto_with(|ws, ids| req_mut(ws, ids.countries).method = "GET".into()).await;
    fx.ok(fx.ids.countries).await;
    assert_eq!(wire(&fx).method, "POST");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_sent_request_history_and_console_like_http() {
    let fx = proto().await;
    let history_before = fx.history_count().await;
    let console_before = fx.console().len();
    let sent = fx.send_tab(fx.ids.countries).await.sent.unwrap();
    let hit = wire(&fx);
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.body_size, hit.body.len() as u64);
    assert_eq!(
        sent_values(&sent, "content-type"),
        ["application/json".to_string()]
    );

    assert_eq!(fx.history_count().await, history_before + 1);
    let page = fx.engine.history_list(history_query()).await.unwrap();
    let summary = page
        .entries
        .iter()
        .find(|e| e.request_id == fx.ids.countries)
        .unwrap();
    assert_eq!(summary.method, "POST");
    assert_eq!(summary.status, Some(200));
    let entry = fx.engine.history_get(summary.id).await.unwrap();
    let HistoryBody::Text { text, .. } = &entry.request_body else {
        panic!("history body: {:?}", entry.request_body)
    };
    assert_eq!(text.as_bytes(), hit.body.as_slice());

    let console = fx.console();
    assert_eq!(console.len(), console_before + 1);
    let entry = console.last().unwrap();
    assert_eq!(entry.request_id, fx.ids.countries);
    assert_eq!(entry.method, "POST");
    assert!(entry.sent.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_graphql_kind_with_raw_body_is_sent_as_written() {
    let fx = proto_with(|ws, ids| {
        let r = req_mut(ws, ids.countries);
        r.method = "PUT".into();
        r.body = sendrook_model::Body::Raw {
            lang: RawLang::Text,
            text: "hand-written".into(),
            extra: Default::default(),
        };
    })
    .await;
    fx.ok(fx.ids.countries).await;
    let hit = wire(&fx);
    assert_eq!(hit.method, "PUT");
    assert_eq!(hit.body_text(), "hand-written");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_i_disabled_accept_sends_no_graphql_accept() {
    let fx = proto_with(|ws, ids| {
        req_mut(ws, ids.countries).disabled_auto_headers = vec!["Accept".into()];
    })
    .await;
    fx.ok(fx.ids.countries).await;
    let hit = wire(&fx);
    assert!(
        !hit.header_all("accept")
            .iter()
            .any(|v| v == "application/graphql-response+json, application/json"),
        "{hit:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_undefined_variable_located_in_its_graphql_field() {
    let (mut in_vars, mut in_query) = (None, None);
    let vars = "{\"continent\": \"{{nope}}\"}";
    let query = "{ continent(code: \"{{nope}}\") { name } }";
    let fx = proto_with(|ws, _| {
        in_vars = Some(add(ws, gql_request("InVars", "/graphql", vars)));
        let mut r = gql_request("InQuery", "/graphql", "");
        r.body = graphql_body(query, "", None);
        in_query = Some(add(ws, r));
    })
    .await;
    for (id, field, text) in [
        (in_vars.unwrap(), TemplateField::GraphqlVariables, vars),
        (in_query.unwrap(), TemplateField::GraphqlQuery, query),
    ] {
        let ctx = fx.engine.variable_context(id).await.unwrap();
        let issue = ctx
            .issues
            .iter()
            .find(|i| i.diagnostic.code == "template.undefined")
            .unwrap_or_else(|| panic!("no template.undefined: {:?}", ctx.issues));
        assert_eq!(issue.field, field);
        let at = text.find("{{nope}}").unwrap() as u32;
        assert_eq!((issue.start, issue.end), (at, at + "{{nope}}".len() as u32));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_variable_context_has_continent() {
    let fx = proto().await;
    let ctx = fx.engine.variable_context(fx.ids.countries).await.unwrap();
    assert!(
        ctx.variables.iter().any(|v| v.name == "continent"),
        "{:?}",
        ctx.variables
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_secret_in_variables_masked_in_history_and_console() {
    let fx = proto_with(|ws, ids| {
        if let sendrook_model::Body::Graphql { variables, .. } =
            &mut req_mut(ws, ids.countries).body
        {
            *variables = "{\"continent\": \"{{continent}}\", \"t\": \"{{token}}\"}".into();
        }
    })
    .await;
    fx.send_tab(fx.ids.countries).await;
    assert!(wire(&fx).body_text().contains(TOKEN));

    let page = fx.engine.history_list(history_query()).await.unwrap();
    let id = page.entries[0].id;
    let entry = fx.engine.history_get(id).await.unwrap();
    let HistoryBody::Text { text, .. } = &entry.request_body else {
        panic!("history body: {:?}", entry.request_body)
    };
    assert!(text.contains("***"), "{text}");
    assert!(!format!("{entry:?}").contains(TOKEN));

    let console = format!("{:?}", fx.console());
    assert!(!console.contains(TOKEN));
    assert!(console.contains("***"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_typed_secret_reported_per_graphql_field() {
    let key = "AKIAIOSFODNN7EXAMPLE";
    let (mut in_query, mut in_vars) = (None, None);
    let fx = proto_with(|ws, _| {
        let mut r = gql_request("LeakQ", "/graphql", "");
        r.body = graphql_body(&format!("{{ a(k: \"{key}\") }}"), "", None);
        in_query = Some(add(ws, r));
        in_vars = Some(add(
            ws,
            gql_request("LeakV", "/graphql", &format!("{{\"k\": \"{key}\"}}")),
        ));
    })
    .await;
    for (id, field, label) in [
        (
            in_query.unwrap(),
            TemplateField::GraphqlQuery,
            "graphql.query",
        ),
        (
            in_vars.unwrap(),
            TemplateField::GraphqlVariables,
            "graphql.variables",
        ),
    ] {
        let ctx = fx.engine.variable_context(id).await.unwrap();
        let leak = ctx
            .issues
            .iter()
            .find(|i| i.diagnostic.code == "secret.plaintext")
            .unwrap_or_else(|| panic!("no secret.plaintext: {:?}", ctx.issues));
        assert_eq!(leak.field, field);
        assert_eq!(
            leak.diagnostic.args.get("field").map(String::as_str),
            Some(label)
        );
    }
}
