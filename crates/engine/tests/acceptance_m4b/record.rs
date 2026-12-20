//! AC-02: what a send from a tab records (one entry per wire exchange or transport
//! failure) and what it never records (cancelled sends, chained dependencies, OAuth2
//! token requests, failures before the wire).

use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_model::{
    Auth, AuthPlacement, Body, Extra, HistoryOutcome, Id, OAuth2Auth, OAuth2ClientAuth,
    OAuth2Grant, SendContext,
};

use crate::m4b::common::*;

#[tokio::test]
async fn ac02_a_send_from_tab_records_one_completed_entry() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.login).await;
    let all = fx.all().await;
    assert_eq!(all.len(), 1, "{all:?}");
    let e = &all[0];
    assert_eq!(e.outcome, HistoryOutcome::Completed);
    assert_eq!(e.status, Some(200));
    assert_eq!(e.request_id, fx.ids.login);
    assert_eq!(e.request_name, "Login");
    assert_eq!(e.workspace_id, fx.ids.workspace);
    assert_eq!(e.environment_id, Some(fx.ids.dev));
    assert_eq!(e.environment_name.as_deref(), Some("Development"));
    assert_eq!(e.method, "POST");
    assert!(e.url.ends_with("/auth/login"), "{}", e.url);
    assert!(e.elapsed_us.unwrap_or(0) > 0, "{e:?}");
    assert!(e.started_unix_ms > 0);
    assert!(e.reason.is_some());
}

#[tokio::test]
async fn ac02_b_transport_error_records_one_failed_entry() {
    let dead = dead_base();
    let fx = Fx::open(&dead).await;
    let tab = Id::new().to_string();
    let r = fx.send_tab(&tab, fx.ids.me).await;
    assert_eq!(err_code(r), "http.connect");
    let all = fx.all().await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].outcome, HistoryOutcome::Failed);
    assert_eq!(all[0].status, None);
    assert_eq!(all[0].error_code.as_deref(), Some("http.connect"));
    assert_eq!(all[0].request_id, fx.ids.me);
}

#[tokio::test]
async fn ac02_c_cancelled_send_records_nothing() {
    let srv = Server::with(|h| fixture_route(h).delayed(Duration::from_secs(3)));
    let fx = Fx::open(&srv.base).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        trigger.cancel();
    });
    let tab = Id::new().to_string();
    let r = fx
        .engine
        .send_for_tab(&tab, fx.ids.me, SendContext::default(), cancel)
        .await
        .unwrap();
    assert!(r.is_none(), "send was not cancelled");
    assert!(fx.all().await.is_empty());
}

#[tokio::test]
async fn ac02_d_chained_dependency_is_not_recorded() {
    let srv = Server::fixture();
    let mut chained = request("Me chained", "GET", "{{baseUrl}}/me");
    chained.headers = vec![kv(
        "Authorization",
        "Bearer {{response(\"Login\", \"missing\").body.access_token}}",
    )];
    let id = chained.id;
    let fx = Fx::open_extra(&srv.base, vec![chained]).await;
    fx.send(id).await;
    assert_eq!(
        srv.paths(),
        ["/auth/login", "/me"],
        "Login ran as a dependency"
    );
    let all = fx.all().await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].request_id, id);
}

#[tokio::test]
async fn ac02_e_oauth2_token_request_is_not_recorded() {
    let provider = Server::with(|h| match h.path() {
        "/token" => Reply::json(
            200,
            r#"{"access_token":"at1","token_type":"Bearer","expires_in":3600}"#,
        ),
        _ => Reply::new(404, ""),
    });
    let srv = Server::fixture();
    let mut api = request("Api", "GET", &format!("{}/api", srv.base));
    api.auth = Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: format!("{}/token", provider.base),
        auth_url: None,
        device_url: None,
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    });
    let id = api.id;
    let fx = Fx::open_extra(&srv.base, vec![api]).await;
    fx.send(id).await;
    assert_eq!(provider.paths(), ["/token"], "token fetched");
    let all = fx.all().await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].request_id, id);
    assert!(all.iter().all(|e| !e.url.contains("/token")), "{all:?}");
}

#[tokio::test]
async fn ac02_f_failures_before_the_wire_record_nothing() {
    let srv = Server::fixture();
    let missing_var = request("Missing var", "GET", "{{baseUrl}}/x/{{nope}}");
    let mut missing_file = request("Missing file", "POST", "{{baseUrl}}/upload");
    missing_file.body = Body::binary("no/such/file.bin");
    let prompted = request("Prompted", "GET", "{{baseUrl}}/p/{{answer}}");
    let ids = (missing_var.id, missing_file.id, prompted.id);
    let fx = Fx::open_extra(&srv.base, vec![missing_var, missing_file, prompted]).await;
    // `answer` is a prompt variable of the selected environment, with no answer given.
    let snap = fx.engine.environments().await.unwrap();
    let mut dev = snap
        .environments
        .into_iter()
        .find(|e| e.id == fx.ids.dev)
        .unwrap();
    dev.variables.push(prompt_var("answer"));
    fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();

    let strict = SendContext {
        strict: true,
        ..SendContext::default()
    };
    let tab = Id::new().to_string();
    let r = fx
        .engine
        .send_for_tab(&tab, ids.0, strict, CancellationToken::new())
        .await;
    assert!(
        r.is_err(),
        "strict send with an undefined variable succeeded"
    );
    assert!(
        fx.send_tab(&tab, ids.1).await.is_err(),
        "missing body file sent"
    );
    assert_eq!(
        err_code(fx.send_tab(&tab, ids.2).await),
        "template.prompt_required"
    );
    assert!(srv.hits().is_empty(), "something reached the wire");
    assert!(fx.all().await.is_empty());
}

#[tokio::test]
async fn ac02_h_entry_ids_are_new_ulids() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    fx.send(fx.ids.login).await;
    fx.send(fx.ids.login).await;
    let all = fx.all().await;
    assert_eq!(all.len(), 2);
    assert_ne!(all[0].id, all[1].id);
    for e in &all {
        let text = e.id.to_string();
        assert_eq!(text.len(), 26, "{text}");
        assert_eq!(text.parse::<Id>().unwrap(), e.id);
        assert_ne!(e.id, fx.ids.login);
    }
}
