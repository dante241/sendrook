//! AC-12 (`{{response("Login").…}}` selectors and refs) and AC-13 (resend
//! policies, dedup, cycles, cancel, failures, shared context, cache scope/limits).

use std::time::Duration;

use sendrook_engine::{CancellationToken, EngineError, ExecutionResult};
use sendrook_model::{ConsoleFilter, EnvironmentSelection, Id, Item, Request, SendContext};

use crate::m3::common::{
    Fx, Reply, Server, codes, collection, dead_base, environment, err_of, folder, raw_body,
    request, serve, var, var_prompt, vars, with_code, with_headers, workspace,
};

const LOGIN_BODY: &str = r#"{"token":"t1","user":{"id":7}}"#;
const MIB: usize = 1024 * 1024;

fn chain_server() -> Server {
    serve(|hit| match hit.path() {
        "/login" => Reply::json(201, LOGIN_BODY).header("X-Session", "s1"),
        "/login-slow" => Reply::json(201, LOGIN_BODY).delayed(Duration::from_secs(3)),
        "/multi" => Reply::json(200, r#"{"a":{"id":1},"b":{"id":2}}"#),
        "/text" => Reply::new(200, "plain text"),
        "/big" => Reply::new(200, vec![b'x'; 9 * MIB]),
        p if p.starts_with("/mid/") => Reply::new(200, vec![b'm'; 15 * MIB / 2]),
        _ => Reply::new(200, "ok"),
    })
}

fn login(server: &Server) -> Request {
    request("Login", "POST", &format!("{}/login", server.base))
}

fn me(server: &Server, headers: &[(&str, &str)]) -> Request {
    with_headers(
        request("Me", "GET", &format!("{}/me", server.base)),
        headers,
    )
}

/// One collection "C" with `reqs`; opened.
async fn open(reqs: Vec<Request>) -> Fx {
    Fx::open(&workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )]))
    .await
}

fn hdr(hit: &crate::m3::common::Hit, name: &str) -> String {
    hit.header(name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", hit.headers))
}

// ---------------------------------------------------------------- AC-12

#[tokio::test]
async fn ac12_a_body_path_feeds_dependent_header() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[("Authorization", "Bearer {{response(\"Login\").body.token}}")],
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.ok(lid).await;
    let (_, _, warnings) = fx.ok(mid).await;
    assert_eq!(hdr(&server.last(), "authorization"), "Bearer t1");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[tokio::test]
async fn ac12_b_status_header_body_selectors() {
    let server = chain_server();
    let l = login(&server);
    let m = raw_body(
        me(
            &server,
            &[
                ("X-Status", "{{response(\"Login\").status}}"),
                ("X-Session", "{{response(\"Login\").header(\"x-session\")}}"),
                ("X-Uid", "{{response(\"Login\").body.user.id}}"),
                ("X-User", "{{response(\"Login\").body(\"$.user\")}}"),
                ("X-Token", "{{response(\"Login\").body.token}}"),
            ],
        ),
        "{{response(\"Login\").body}}",
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.ok(lid).await;
    fx.ok(mid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-status"), "201");
    assert_eq!(hdr(&hit, "x-session"), "s1");
    assert_eq!(hdr(&hit, "x-uid"), "7");
    assert_eq!(hdr(&hit, "x-user"), r#"{"id":7}"#);
    assert_eq!(hdr(&hit, "x-token"), "t1", "strings without quotes");
    assert_eq!(hit.body_text(), LOGIN_BODY);
}

#[tokio::test]
async fn ac12_c_no_match_multiple_and_not_json_warn_and_keep_tokens() {
    let server = chain_server();
    let l = login(&server);
    let multi = request("Multi", "GET", &format!("{}/multi", server.base));
    let text = request("Text", "GET", &format!("{}/text", server.base));
    let nope = "{{response(\"Login\").body.nope}}";
    let many = "{{response(\"Multi\").body(\"$..id\")}}";
    let notjson = "{{response(\"Text\").body.a}}";
    let m = me(&server, &[("X-A", nope), ("X-B", many), ("X-C", notjson)]);
    let ids = [l.id, multi.id, text.id];
    let mid = m.id;
    let fx = open(vec![l, multi, text, m]).await;
    for id in ids {
        fx.ok(id).await;
    }
    let (_, _, warnings) = fx.ok(mid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-a"), nope);
    assert_eq!(hdr(&hit, "x-b"), many);
    assert_eq!(hdr(&hit, "x-c"), notjson);

    let w = with_code(&warnings, "template.chain_no_match");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["ref"], "Login");
    assert!(w[0].args.contains_key("path"));
    let w = with_code(&warnings, "template.chain_multiple");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["ref"], "Multi");
    assert_eq!(w[0].args["count"], "2");
    let w = with_code(&warnings, "template.chain_not_json");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["ref"], "Text");
}

#[tokio::test]
async fn ac12_d_ref_by_path_by_id_and_unknown() {
    let server = chain_server();
    let other_login = login(&server);
    let other_id = other_login.id;
    let other = collection(
        "Other",
        vec![Item::Folder(folder(
            "Auth",
            vec![Item::Request(other_login)],
        ))],
    );
    let by_id = format!("{{{{response(\"{other_id}\").status}}}}");
    let m = me(
        &server,
        &[
            ("X-Path", "{{response(\"Other/Auth/Login\").body.token}}"),
            ("X-Id", &by_id),
            ("X-Unknown", "{{response(\"Nobody\").status}}"),
        ],
    );
    let mid = m.id;
    let fx = Fx::open(&workspace(vec![
        collection("C", vec![Item::Request(m)]),
        other,
    ]))
    .await;
    fx.ok(other_id).await;
    let (_, _, warnings) = fx.ok(mid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-path"), "t1");
    assert_eq!(hdr(&hit, "x-id"), "201");
    assert_eq!(hdr(&hit, "x-unknown"), "{{response(\"Nobody\").status}}");
    let w = with_code(&warnings, "template.chain_unknown");
    assert_eq!(w.len(), 1, "{warnings:?}");
    assert_eq!(w[0].args["ref"], "Nobody");
}

#[tokio::test]
async fn ac12_e_ambiguous_name_fails_before_network() {
    let server = chain_server();
    let a = login(&server);
    let b = login(&server);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![a, b, m]).await;
    let e = err_of(fx.send(mid).await);
    assert_eq!(e.code(), "template.chain_ambiguous");
    assert_eq!(e.args()["ref"], "Login");
    assert_eq!(server.count(), 0);
}

#[tokio::test]
async fn ac12_f_no_cached_response_without_resend_warns_and_sends_nothing_else() {
    let server = chain_server();
    let l = login(&server);
    let t1 = "{{response(\"Login\").body.token}}";
    let t2 = "{{response(\"Login\", \"never\").body.token}}";
    let m = me(&server, &[("X-A", t1), ("X-B", t2)]);
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let (_, _, warnings) = fx.ok(mid).await;
    assert_eq!(server.paths(), ["/me"], "Login not sent");
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-a"), t1);
    assert_eq!(hdr(&hit, "x-b"), t2);
    let w = with_code(&warnings, "template.chain_no_response");
    assert!(!w.is_empty(), "{warnings:?}");
    assert_eq!(w[0].args["ref"], "Login");
}

#[tokio::test]
async fn ac12_g_cache_is_per_environment() {
    let server = chain_server();
    let l = login(&server);
    let m = me(&server, &[("X-T", "{{response(\"Login\").body.token}}")]);
    let (lid, mid) = (l.id, m.id);
    let mut ws = workspace(vec![collection(
        "C",
        vec![Item::Request(l), Item::Request(m)],
    )]);
    let dev = environment("Dev", vec![var("a", "1")]);
    let prod = environment("Prod", vec![var("a", "2")]);
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    let fx = Fx::open(&ws).await;
    let in_env = |id| SendContext {
        environment: EnvironmentSelection::Id(id),
        ..SendContext::default()
    };
    fx.ok_ctx(lid, in_env(dev_id)).await;
    let (_, _, warnings) = fx.ok_ctx(mid, in_env(prod_id)).await;
    assert!(
        codes(&warnings).contains(&"template.chain_no_response".to_string()),
        "{warnings:?}"
    );
    let (_, _, warnings) = fx.ok_ctx(mid, in_env(dev_id)).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
}

// ---------------------------------------------------------------- AC-13

#[tokio::test]
async fn ac13_a_missing_sends_dependency_first_and_logs_it() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[(
            "Authorization",
            "Bearer {{response(\"Login\", \"missing\").body.token}}",
        )],
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.ok(mid).await;
    assert_eq!(server.paths(), ["/login", "/me"]);
    assert_eq!(hdr(&server.last(), "authorization"), "Bearer t1");
    // Newest first: Me, then Login.
    let entries = fx.engine.console_list(ConsoleFilter::default()).entries;
    let order: Vec<Id> = entries.iter().map(|e| e.request_id).collect();
    assert_eq!(order, [mid, lid]);
}

#[tokio::test]
async fn ac13_b_missing_with_cache_does_not_resend() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.ok(lid).await;
    fx.ok(mid).await;
    fx.ok(mid).await;
    assert_eq!(server.count_path("/login"), 1);
    assert_eq!(server.count_path("/me"), 2);
}

#[tokio::test]
async fn ac13_c_expired_policy() {
    let server = chain_server();
    let l = login(&server);
    let zero = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"expired:0\").body.token}}")],
    );
    let mut sixty = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"expired:60\").body.token}}")],
    );
    sixty.name = "Me60".into();
    let (lid, zid, sid) = (l.id, zero.id, sixty.id);
    let fx = open(vec![l, zero, sixty]).await;
    fx.ok(lid).await;
    fx.ok(zid).await;
    assert_eq!(server.count_path("/login"), 2, "expired:0 resends");
    fx.ok(sid).await;
    assert_eq!(
        server.count_path("/login"),
        2,
        "fresh cache within 60 minutes"
    );
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
}

#[tokio::test]
async fn ac13_d_dependency_sent_once_per_send() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[
            ("X-T", "{{response(\"Login\", \"missing\").body.token}}"),
            (
                "X-S",
                "{{response(\"Login\", \"missing\").header(\"X-Session\")}}",
            ),
        ],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    fx.ok(mid).await;
    assert_eq!(server.count_path("/login"), 1);
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-t"), "t1");
    assert_eq!(hdr(&hit, "x-s"), "s1");
}

#[tokio::test]
async fn ac13_e_cycles_fail_before_network() {
    let server = chain_server();
    let a = with_headers(
        request("A", "GET", &format!("{}/a", server.base)),
        &[("X-B", "{{response(\"B\", \"missing\").status}}")],
    );
    let b = with_headers(
        request("B", "GET", &format!("{}/b", server.base)),
        &[("X-A", "{{response(\"A\", \"missing\").status}}")],
    );
    let selfref = with_headers(
        request("S", "GET", &format!("{}/s", server.base)),
        &[("X-S", "{{response(\"S\", \"missing\").status}}")],
    );
    let (aid, sid) = (a.id, selfref.id);
    let fx = open(vec![a, b, selfref]).await;
    let e = err_of(fx.send(aid).await);
    assert_eq!(e.code(), "template.chain_cycle");
    assert_eq!(e.args()["path"], "A → B → A");
    let e = err_of(fx.send(sid).await);
    assert_eq!(e.code(), "template.chain_cycle");
    assert_eq!(e.args()["path"], "S → S");
    assert_eq!(server.count(), 0);
}

#[tokio::test]
async fn ac13_f_cancel_propagates_to_dependency() {
    let server = chain_server();
    let mut l = login(&server);
    l.url = format!("{}/login-slow", server.base);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trigger.cancel();
    });
    let r = fx.engine.execute(mid, SendContext::default(), cancel).await;
    assert!(matches!(r, Ok(ExecutionResult::Cancelled)), "{r:?}");
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert_eq!(server.count_path("/me"), 0);
}

#[tokio::test]
async fn ac13_g_dependency_transport_error_fails_the_send() {
    let server = chain_server();
    let l = request("Login", "POST", &format!("{}/login", dead_base()));
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let e = err_of(fx.send(mid).await);
    assert_eq!(e.code(), "template.chain_failed");
    let args = e.args();
    assert_eq!(args["ref"], "Login");
    assert_eq!(args["code"], "http.connect");
    assert_eq!(server.count_path("/me"), 0);
}

#[tokio::test]
async fn ac13_h_dependency_shares_the_send_context() {
    let server = chain_server();
    let l = request("Login", "POST", "{{host}}/login");
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let ctx = SendContext {
        overrides: vars(&[("host", server.base.as_str())]),
        ..SendContext::default()
    };
    fx.ok_ctx(mid, ctx).await;
    assert_eq!(server.paths(), ["/login", "/me"]);

    // Strict: a warning inside the dependency stops everything before any network.
    let server = chain_server();
    let l = with_headers(login(&server), &[("X-Missing", "{{missing}}")]);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let strict = SendContext {
        strict: true,
        ..SendContext::default()
    };
    let e = err_of(fx.send_ctx(mid, strict).await);
    assert_eq!(e.code(), "template.strict");
    assert_eq!(server.count(), 0);
}

#[tokio::test]
async fn ac13_i_cache_outlives_tabs_but_not_reopen() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"never\").body.token}}")],
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.engine
        .send_for_tab(
            "t-login",
            lid,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("completed");
    fx.engine.close_response("t-login");
    let (_, _, warnings) = fx.ok(mid).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(hdr(&server.last(), "x-t"), "t1");

    fx.engine.open_workspace(fx.root()).await.unwrap();
    let (_, _, warnings) = fx.ok(mid).await;
    assert!(
        codes(&warnings).contains(&"template.chain_no_response".to_string()),
        "{warnings:?}"
    );
}

#[tokio::test]
async fn ac13_j_cache_limits_per_body_and_total() {
    let server = chain_server();
    let big = request("Big", "GET", &format!("{}/big", server.base));
    let mids: Vec<Request> = (0..9)
        .map(|i| {
            request(
                &format!("Mid{i}"),
                "GET",
                &format!("{}/mid/{i}", server.base),
            )
        })
        .collect();
    let user = me(
        &server,
        &[
            ("X-Big", "{{response(\"Big\").status}}"),
            ("X-First", "{{response(\"Mid0\").status}}"),
            ("X-Last", "{{response(\"Mid8\").status}}"),
        ],
    );
    let bid = big.id;
    let mid_ids: Vec<Id> = mids.iter().map(|r| r.id).collect();
    let uid = user.id;
    let mut reqs = vec![big, user];
    reqs.extend(mids);
    let fx = open(reqs).await;
    fx.ok(bid).await;
    for id in &mid_ids {
        fx.ok(*id).await;
    }
    let (_, _, warnings) = fx.ok(uid).await;
    let hit = server.last();
    assert_eq!(
        hdr(&hit, "x-big"),
        "{{response(\"Big\").status}}",
        "8 MiB+ body not cached"
    );
    assert_eq!(
        hdr(&hit, "x-first"),
        "{{response(\"Mid0\").status}}",
        "oldest evicted past 64 MiB"
    );
    assert_eq!(hdr(&hit, "x-last"), "200");
    let refs: Vec<&str> = with_code(&warnings, "template.chain_no_response")
        .iter()
        .map(|d| d.args["ref"].as_str())
        .collect();
    assert!(refs.contains(&"Big") && refs.contains(&"Mid0"), "{refs:?}");
}

#[tokio::test]
async fn ac13_k_dependency_prompts_join_the_prompt_error() {
    let server = chain_server();
    let l = with_headers(login(&server), &[("X-Otp", "{{otp}}")]);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let mut ws = workspace(vec![collection(
        "C",
        vec![Item::Request(l), Item::Request(m)],
    )]);
    ws.variables = vec![var_prompt("otp", "000")];
    let fx = Fx::open(&ws).await;
    let fields = fx
        .engine
        .missing_prompts(mid, &SendContext::default())
        .await
        .unwrap();
    assert_eq!(
        fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(),
        ["otp"]
    );
    let e: EngineError = err_of(fx.send(mid).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_eq!(e.args()["keys"], "otp");
    assert_eq!(server.count(), 0);
}
