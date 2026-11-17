//! T9: request chaining — `{{response("<ref>"[, policy]).<selector>}}` refs,
//! selectors, the per-(request, env) `ChainCache`, resend policies, dependency
//! graph (dedup, cycles), shared `SendContext`, cancel, failures and strict.
//!
//! Clauses: AC-12.a–g, AC-13.a–k; D15 (cache), D16 (strict).

#[path = "acceptance_m3/common.rs"]
mod common;

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, ExecutionResult};
use sendrook_model::{
    ConsoleFilter, ConsoleOutcome, Diagnostic, EnvironmentSelection, Id, Item, Request, SendContext,
};

use common::{
    Fx, Hit, Reply, Server, codes, collection, dead_base, environment, err_code, err_of, folder,
    raw_body, request, serve, var, var_prompt, vars, with_code, with_headers, workspace,
};

/// Pretty-printed on purpose: `.body` must keep it verbatim, `.body("$.user")`
/// must compact it.
const LOGIN_BODY: &str = "{\n  \"token\": \"t1\",\n  \"user\": { \"id\": 7 }\n}";
const LOGIN2_BODY: &str = r#"{"token":"t2","user":{"id":8}}"#;
const MIB: usize = 1024 * 1024;

fn chain_server() -> Server {
    serve(|hit| match hit.path() {
        "/login" => Reply::json(201, LOGIN_BODY).header("X-Session", "s1"),
        "/login2" => Reply::json(200, LOGIN2_BODY),
        "/login-slow" => Reply::json(201, LOGIN_BODY).delayed(Duration::from_secs(3)),
        "/multi" => Reply::json(200, r#"{"a":{"id":1},"b":{"id":2}}"#),
        "/text" => Reply::new(200, "plain text, not json"),
        "/eight" => Reply::new(200, vec![b'e'; 8 * MIB]),
        "/over" => Reply::new(200, vec![b'o'; 8 * MIB + 1]),
        p if p.starts_with("/mid/") => Reply::new(200, vec![b'm'; 15 * MIB / 2]),
        "/c" => Reply::json(200, r#"{"token":"from-c"}"#),
        "/fail" => Reply::json(500, r#"{"error":"e1"}"#),
        _ => Reply::new(200, "ok"),
    })
}

fn at(server: &Server, name: &str, path: &str) -> Request {
    request(name, "GET", &format!("{}{path}", server.base))
}

fn login(server: &Server) -> Request {
    request("Login", "POST", &format!("{}/login", server.base))
}

fn me(server: &Server, headers: &[(&str, &str)]) -> Request {
    with_headers(at(server, "Me", "/me"), headers)
}

/// One collection "C" holding `reqs`; opened.
async fn open(reqs: Vec<Request>) -> Fx {
    Fx::open(&workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )]))
    .await
}

fn hdr(hit: &Hit, name: &str) -> String {
    hit.header(name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", hit.headers))
}

fn one<'a>(warnings: &'a [Diagnostic], code: &str) -> &'a Diagnostic {
    let w = with_code(warnings, code);
    assert_eq!(w.len(), 1, "one {code}: {warnings:?}");
    w[0]
}

fn has(warnings: &[Diagnostic], code: &str) -> bool {
    codes(warnings).iter().any(|c| c == code)
}

fn in_env(id: Id) -> SendContext {
    SendContext {
        environment: EnvironmentSelection::Id(id),
        ..SendContext::default()
    }
}

fn strict() -> SendContext {
    SendContext {
        strict: true,
        ..SendContext::default()
    }
}

// ---------------------------------------------------------------- AC-12

/// AC-12.a
#[tokio::test]
async fn ac12_a_body_token_reaches_the_dependent_header() {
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
    assert_eq!(server.paths(), ["/login", "/me"], "no implicit resend");
}

/// AC-12.b
#[tokio::test]
async fn ac12_b_every_selector() {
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
                ("X-Token-Path", "{{response(\"Login\").body(\"$.token\")}}"),
            ],
        ),
        "{{response(\"Login\").body}}",
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    fx.ok(lid).await;
    let (_, _, warnings) = fx.ok(mid).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-status"), "201");
    assert_eq!(hdr(&hit, "x-session"), "s1", "header name case-insensitive");
    assert_eq!(hdr(&hit, "x-uid"), "7");
    assert_eq!(hdr(&hit, "x-user"), r#"{"id":7}"#, "compact JSON");
    assert_eq!(hdr(&hit, "x-token"), "t1", "strings without quotes");
    assert_eq!(hdr(&hit, "x-token-path"), "t1", "strings without quotes");
    assert_eq!(hit.body_text(), LOGIN_BODY, ".body is the raw text");
}

/// AC-12.c
#[tokio::test]
async fn ac12_c_no_match_multiple_not_json_warn_and_keep_tokens() {
    let server = chain_server();
    let l = login(&server);
    let multi = at(&server, "Multi", "/multi");
    let text = at(&server, "Text", "/text");
    let nope = "{{response(\"Login\").body.nope}}";
    let many = "{{response(\"Multi\").body(\"$..id\")}}";
    let dotted = "{{response(\"Text\").body.a}}";
    let path = "{{response(\"Text\").body(\"$.a\")}}";
    let m = raw_body(
        me(
            &server,
            &[
                ("X-A", nope),
                ("X-B", many),
                ("X-C", dotted),
                ("X-D", path),
                ("X-S", "{{response(\"Text\").status}}"),
            ],
        ),
        "{{response(\"Text\").body}}",
    );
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
    assert_eq!(hdr(&hit, "x-c"), dotted);
    assert_eq!(hdr(&hit, "x-d"), path);
    assert_eq!(hdr(&hit, "x-s"), "200", "status of a text response");
    assert_eq!(hit.body_text(), "plain text, not json", ".body of text");

    let w = one(&warnings, "template.chain_no_match");
    assert_eq!(w.args["ref"], "Login");
    assert!(w.args["path"].contains("nope"), "{:?}", w.args);
    let w = one(&warnings, "template.chain_multiple");
    assert_eq!(w.args["ref"], "Multi");
    assert!(w.args["path"].contains("$..id"), "{:?}", w.args);
    assert_eq!(w.args["count"], "2");
    let w = with_code(&warnings, "template.chain_not_json");
    assert_eq!(w.len(), 2, "both JSONPath forms on text: {warnings:?}");
    assert!(w.iter().all(|d| d.args["ref"] == "Text"), "{warnings:?}");
}

/// AC-12.d
#[tokio::test]
async fn ac12_d_ref_by_name_then_path_then_id_and_unknown() {
    let server = chain_server();
    let local = login(&server);
    let mut remote = at(&server, "Login", "/login2");
    remote.method = "POST".into();
    let (local_id, remote_id) = (local.id, remote.id);
    let other = collection(
        "Other",
        vec![Item::Folder(folder("Auth", vec![Item::Request(remote)]))],
    );
    let by_id = format!("{{{{response(\"{remote_id}\").status}}}}");
    let unknown = "{{response(\"Nobody\").status}}";
    let m = me(
        &server,
        &[
            ("X-Name", "{{response(\"Login\").body.token}}"),
            ("X-Path", "{{response(\"Other/Auth/Login\").body.token}}"),
            ("X-Id", &by_id),
            ("X-Unknown", unknown),
        ],
    );
    let mid = m.id;
    let fx = Fx::open(&workspace(vec![
        collection("C", vec![Item::Request(local), Item::Request(m)]),
        other,
    ]))
    .await;
    fx.ok(local_id).await;
    fx.ok(remote_id).await;
    let (_, _, warnings) = fx.ok(mid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-name"), "t1", "same-collection name first");
    assert_eq!(hdr(&hit, "x-path"), "t2");
    assert_eq!(hdr(&hit, "x-id"), "200");
    assert_eq!(hdr(&hit, "x-unknown"), unknown);
    let w = one(&warnings, "template.chain_unknown");
    assert_eq!(w.args["ref"], "Nobody");
}

/// AC-12.d: a path ref when the dependent's collection has no `Login`.
#[tokio::test]
async fn ac12_d_path_ref_without_same_collection_name() {
    let server = chain_server();
    let remote = login(&server);
    let rid = remote.id;
    let m = me(
        &server,
        &[("X-T", "{{response(\"Other/Auth/Login\").body.token}}")],
    );
    let mid = m.id;
    let fx = Fx::open(&workspace(vec![
        collection("C", vec![Item::Request(m)]),
        collection(
            "Other",
            vec![Item::Folder(folder("Auth", vec![Item::Request(remote)]))],
        ),
    ]))
    .await;
    fx.ok(rid).await;
    let (_, _, warnings) = fx.ok(mid).await;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
}

/// AC-12.e: with and without a resend policy, before any network.
#[tokio::test]
async fn ac12_e_ambiguous_name_is_an_error_before_network() {
    for token in [
        "{{response(\"Login\").body.token}}",
        "{{response(\"Login\", \"missing\").body.token}}",
    ] {
        let server = chain_server();
        let m = me(&server, &[("X-T", token)]);
        let mid = m.id;
        let fx = open(vec![login(&server), login(&server), m]).await;
        let e = err_of(fx.send(mid).await);
        assert_eq!(e.code(), "template.chain_ambiguous", "{token}");
        assert_eq!(e.args()["ref"], "Login");
        assert_eq!(server.count(), 0, "{token}");
    }
}

/// AC-12.f
#[tokio::test]
async fn ac12_f_no_cache_with_never_warns_and_sends_only_the_request() {
    let server = chain_server();
    let never = "{{response(\"Login\", \"never\").body.token}}";
    let m = me(&server, &[("X-B", never)]);
    let mid = m.id;
    let fx = open(vec![login(&server), m]).await;
    let (_, _, warnings) = fx.ok(mid).await;
    assert_eq!(server.paths(), ["/me"], "Login not sent");
    assert_eq!(hdr(&server.last(), "x-b"), never);
    let w = one(&warnings, "template.chain_no_response");
    assert_eq!(w.args["ref"], "Login");
}

/// AC-12.g: a response cached under Dev is not used under Prod or no env.
#[tokio::test]
async fn ac12_g_cache_is_per_environment() {
    let server = chain_server();
    let l = login(&server);
    let token = "{{response(\"Login\").body.token}}";
    let m = me(&server, &[("X-T", token)]);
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

    fx.ok_ctx(lid, in_env(dev_id)).await;
    let (_, _, w) = fx.ok_ctx(mid, in_env(prod_id)).await;
    assert!(has(&w, "template.chain_no_response"), "{w:?}");
    assert_eq!(hdr(&server.last(), "x-t"), token);
    let none = SendContext {
        environment: EnvironmentSelection::None,
        ..SendContext::default()
    };
    let (_, _, w) = fx.ok_ctx(mid, none).await;
    assert!(has(&w, "template.chain_no_response"), "{w:?}");

    let (_, _, w) = fx.ok_ctx(mid, in_env(dev_id)).await;
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
    assert_eq!(server.count_path("/login"), 1);
}

// ---------------------------------------------------------------- AC-13

/// AC-13.a: dependency first, its own console entry before the main one.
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

    let entries = fx.engine.console_list(ConsoleFilter::default()).entries;
    assert_eq!(entries.len(), 2, "{entries:?}");
    let of = |id: Id| {
        let e: Vec<_> = entries.iter().filter(|e| e.request_id == id).collect();
        assert_eq!(e.len(), 1, "one entry for {id}: {entries:?}");
        e[0].id
    };
    let (le, me_) = (of(lid), of(mid));
    let login_entry = fx.engine.console_get(le).unwrap();
    let me_entry = fx.engine.console_get(me_).unwrap();
    assert!(login_entry.sent.is_some() && login_entry.response.is_some());
    assert!(login_entry.started_unix_ms <= me_entry.started_unix_ms);
}

/// AC-13.b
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
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
}

/// AC-13.c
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

    // No cache yet: expired:60 sends.
    fx.ok(sid).await;
    assert_eq!(server.paths(), ["/login", "/me"]);
    // Fresh cache: expired:60 does not resend.
    fx.ok(sid).await;
    assert_eq!(server.count_path("/login"), 1);
    // expired:0 resends whenever a cached response exists.
    fx.ok(zid).await;
    assert_eq!(server.count_path("/login"), 2);
    fx.ok(zid).await;
    assert_eq!(server.count_path("/login"), 3);
    fx.ok(lid).await;
    fx.ok(sid).await;
    assert_eq!(server.count_path("/login"), 4);
    assert_eq!(hdr(&server.last(), "x-t"), "t1");
}

/// AC-13.d: one send per dependency per send (also across a diamond), and
/// again on the next send.
#[tokio::test]
async fn ac13_d_dependency_sent_once_per_send() {
    let server = chain_server();
    let l = login(&server);
    let m = me(
        &server,
        &[
            ("X-T", "{{response(\"Login\", \"expired:0\").body.token}}"),
            (
                "X-S",
                "{{response(\"Login\", \"expired:0\").header(\"X-Session\")}}",
            ),
            ("X-U", "{{response(\"B\", \"missing\").status}}"),
        ],
    );
    // Me → Login and Me → B → Login.
    let b = with_headers(
        at(&server, "B", "/b"),
        &[("X-T", "{{response(\"Login\", \"expired:0\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, b, m]).await;
    fx.ok(mid).await;
    assert_eq!(server.count_path("/login"), 1);
    assert_eq!(server.count_path("/b"), 1);
    let hit = server.last();
    assert_eq!(hit.path(), "/me");
    assert_eq!(hdr(&hit, "x-t"), "t1");
    assert_eq!(hdr(&hit, "x-s"), "s1");
    assert_eq!(hdr(&hit, "x-u"), "200");

    fx.ok(mid).await;
    assert_eq!(server.count_path("/login"), 2, "dedup is per send");
}

/// Dependency graph: transitive dependencies are sent in dependency order.
#[tokio::test]
async fn ac13_transitive_dependencies_in_order() {
    let server = chain_server();
    let c = at(&server, "C1", "/c");
    let b = with_headers(
        at(&server, "B", "/b"),
        &[("X-T", "{{response(\"C1\", \"missing\").body.token}}")],
    );
    let a = with_headers(
        at(&server, "A", "/a"),
        &[("X-B", "{{response(\"B\", \"missing\").status}}")],
    );
    let aid = a.id;
    let fx = open(vec![a, b, c]).await;
    fx.ok(aid).await;
    assert_eq!(server.paths(), ["/c", "/b", "/a"]);
    let hits = server.hits();
    assert_eq!(hdr(&hits[1], "x-t"), "from-c");
    assert_eq!(hdr(&hits[2], "x-b"), "200");
}

/// AC-13.e
#[tokio::test]
async fn ac13_e_cycles_fail_before_network() {
    let server = chain_server();
    let a = with_headers(
        at(&server, "A", "/a"),
        &[("X-B", "{{response(\"B\", \"missing\").status}}")],
    );
    let b = with_headers(
        at(&server, "B", "/b"),
        &[("X-A", "{{response(\"A\", \"missing\").status}}")],
    );
    let s = with_headers(
        at(&server, "S", "/s"),
        &[("X-S", "{{response(\"S\", \"missing\").status}}")],
    );
    let (aid, bid, sid) = (a.id, b.id, s.id);
    let fx = open(vec![a, b, s]).await;
    let e = err_of(fx.send(aid).await);
    assert_eq!(e.code(), "template.chain_cycle");
    assert_eq!(e.args()["path"], "A → B → A");
    let e = err_of(fx.send(bid).await);
    assert_eq!(e.code(), "template.chain_cycle");
    assert_eq!(e.args()["path"], "B → A → B");
    let e = err_of(fx.send(sid).await);
    assert_eq!(e.code(), "template.chain_cycle");
    assert_eq!(e.args()["path"], "S → S");
    assert_eq!(server.count(), 0);
}

/// AC-13.f: cancel during the dependency: `Cancelled` at once, Me never sent,
/// nothing cached.
#[tokio::test]
async fn ac13_f_cancel_propagates_to_dependency() {
    let server = chain_server();
    let mut l = login(&server);
    l.url = format!("{}/login-slow", server.base);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mut probe = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"never\").body.token}}")],
    );
    probe.name = "Probe".into();
    let (mid, pid) = (m.id, probe.id);
    let fx = open(vec![l, m, probe]).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let r = fx.engine.execute(mid, SendContext::default(), cancel).await;
    assert!(matches!(r, Ok(ExecutionResult::Cancelled)), "{r:?}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "dropped at once"
    );
    tokio::time::sleep(Duration::from_millis(3200)).await;
    assert_eq!(server.count_path("/me"), 0);

    let (_, _, w) = fx.ok(pid).await;
    assert!(has(&w, "template.chain_no_response"), "{w:?}");
}

/// AC-13.g: `code` is the dependency's own error code; nothing cached.
#[tokio::test]
async fn ac13_g_dependency_transport_error_fails_the_send() {
    let server = chain_server();
    let l = request("Login", "POST", &format!("{}/login", dead_base()));
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let (lid, mid) = (l.id, m.id);
    let fx = open(vec![l, m]).await;
    let direct = err_code(fx.send(lid).await);
    let e = err_of(fx.send(mid).await);
    assert_eq!(e.code(), "template.chain_failed");
    let args = e.args();
    assert_eq!(args["ref"], "Login");
    assert_eq!(args["code"], direct);
    assert_eq!(server.count(), 0, "Me not sent");
}

/// AC-13.h: overrides, env and prompt answers apply to the dependency.
#[tokio::test]
async fn ac13_h_dependency_shares_the_send_context() {
    let server = chain_server();
    let l = with_headers(
        request("Login", "POST", "{{host}}/login"),
        &[("X-Env", "{{who}}"), ("X-Otp", "{{otp}}")],
    );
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
    let dev = environment("Dev", vec![var("who", "dev")]);
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let fx = Fx::open(&ws).await;
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(dev_id),
        overrides: vars(&[("host", server.base.as_str())]),
        prompt_answers: vars(&[("otp", "4242")]),
        ..SendContext::default()
    };
    fx.ok_ctx(mid, ctx).await;
    assert_eq!(server.paths(), ["/login", "/me"]);
    let hits = server.hits();
    assert_eq!(hdr(&hits[0], "x-env"), "dev");
    assert_eq!(hdr(&hits[0], "x-otp"), "4242");
    assert_eq!(hdr(&hits[1], "x-t"), "t1");
}

/// AC-13.h + D16: a static warning inside the dependency fails strict before
/// any network.
#[tokio::test]
async fn ac13_h_strict_covers_dependency_warnings_before_network() {
    let server = chain_server();
    let l = with_headers(login(&server), &[("X-Missing", "{{undefined_var}}")]);
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.token}}")],
    );
    let mid = m.id;
    let fx = open(vec![l, m]).await;
    let e = err_of(fx.send_ctx(mid, strict()).await);
    assert_eq!(e.code(), "template.strict");
    assert_eq!(server.count(), 0);
}

/// AC-13.i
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
    let (_, _, w) = fx.ok(mid).await;
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(hdr(&server.last(), "x-t"), "t1");

    fx.engine.open_workspace(fx.root()).await.unwrap();
    let (_, _, w) = fx.ok(mid).await;
    assert!(has(&w, "template.chain_no_response"), "{w:?}");
    assert_eq!(server.count_path("/login"), 1);
}

/// AC-13.j: per-body limit (8 MiB cached, more not) and resend by policy.
#[tokio::test]
async fn ac13_j_body_over_8_mib_is_not_cached() {
    let server = chain_server();
    let eight = at(&server, "Eight", "/eight");
    let over = at(&server, "Over", "/over");
    let user = me(
        &server,
        &[
            ("X-Eight", "{{response(\"Eight\").status}}"),
            ("X-Over", "{{response(\"Over\").status}}"),
        ],
    );
    let missing = with_headers(
        at(&server, "Again", "/again"),
        &[("X-Over", "{{response(\"Over\", \"missing\").status}}")],
    );
    let (eid, oid, uid, aid) = (eight.id, over.id, user.id, missing.id);
    let fx = open(vec![eight, over, user, missing]).await;
    fx.ok(eid).await;
    fx.ok(oid).await;
    let (_, _, w) = fx.ok(uid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-eight"), "200", "exactly 8 MiB is cached");
    assert_eq!(hdr(&hit, "x-over"), "{{response(\"Over\").status}}");
    let w = one(&w, "template.chain_no_response");
    assert_eq!(w.args["ref"], "Over");

    fx.ok(aid).await;
    fx.ok(aid).await;
    assert_eq!(server.count_path("/over"), 3, "missing resends each time");
}

/// AC-13.j: past 64 MiB total the oldest entry goes, only as many as needed.
#[tokio::test]
async fn ac13_j_total_over_64_mib_evicts_oldest() {
    let server = chain_server();
    let mids: Vec<Request> = (0..9)
        .map(|i| at(&server, &format!("Mid{i}"), &format!("/mid/{i}")))
        .collect();
    let user = me(
        &server,
        &[
            ("X-First", "{{response(\"Mid0\").status}}"),
            ("X-Second", "{{response(\"Mid1\").status}}"),
            ("X-Last", "{{response(\"Mid8\").status}}"),
        ],
    );
    let ids: Vec<Id> = mids.iter().map(|r| r.id).collect();
    let uid = user.id;
    let mut reqs = vec![user];
    reqs.extend(mids);
    let fx = open(reqs).await;
    for id in &ids {
        fx.ok(*id).await;
    }
    let (_, _, w) = fx.ok(uid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-first"), "{{response(\"Mid0\").status}}");
    assert_eq!(hdr(&hit, "x-second"), "200", "60 MiB fits");
    assert_eq!(hdr(&hit, "x-last"), "200");
    let w = one(&w, "template.chain_no_response");
    assert_eq!(w.args["ref"], "Mid0");
}

/// AC-13.j "bỏ mục dùng lâu nhất": eviction is by last use, not by insertion:
/// an old entry read by a later send survives, the least recently used goes.
#[tokio::test]
async fn ac13_j_eviction_drops_least_recently_used_not_oldest() {
    let server = chain_server();
    let mids: Vec<Request> = (0..9)
        .map(|i| at(&server, &format!("Mid{i}"), &format!("/mid/{i}")))
        .collect();
    let touch = with_headers(
        at(&server, "Touch", "/touch"),
        &[("X-First", "{{response(\"Mid0\").status}}")],
    );
    let user = me(
        &server,
        &[
            ("X-First", "{{response(\"Mid0\").status}}"),
            ("X-Second", "{{response(\"Mid1\").status}}"),
            ("X-Third", "{{response(\"Mid2\").status}}"),
            ("X-Last", "{{response(\"Mid8\").status}}"),
        ],
    );
    let ids: Vec<Id> = mids.iter().map(|r| r.id).collect();
    let (tid, uid) = (touch.id, user.id);
    let mut reqs = vec![user, touch];
    reqs.extend(mids);
    let fx = open(reqs).await;
    for id in &ids[..8] {
        fx.ok(*id).await;
    }
    let (_, _, w) = fx.ok(tid).await;
    assert!(w.is_empty(), "Mid0 cached before eviction: {w:?}");
    fx.ok(ids[8]).await;
    let (_, _, w) = fx.ok(uid).await;
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-first"), "200", "recently used Mid0 kept");
    assert_eq!(hdr(&hit, "x-second"), "{{response(\"Mid1\").status}}");
    assert_eq!(hdr(&hit, "x-third"), "200", "only as many as needed");
    assert_eq!(hdr(&hit, "x-last"), "200");
    let w = one(&w, "template.chain_no_response");
    assert_eq!(w.args["ref"], "Mid1");
}

/// AC-13.k
#[tokio::test]
async fn ac13_k_dependency_prompts_join_the_prompt_error() {
    let server = chain_server();
    // Only the dependency has a prompt variable; the main request has none.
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
    let e = err_of(fx.send(mid).await);
    assert_eq!(e.code(), "template.prompt_required");
    assert_eq!(server.count(), 0);
}

// ------------------------------------------------------- ship-stage edges

/// AC-13.f "không lỗi giả": the cancelled send leaves no Failed console entry
/// and no entry at all for the dependent request.
#[tokio::test]
async fn ac13_f_cancel_leaves_no_failed_entry_and_no_dependent_entry() {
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
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });
    let r = fx.engine.execute(mid, SendContext::default(), cancel).await;
    assert!(matches!(r, Ok(ExecutionResult::Cancelled)), "{r:?}");
    let entries = fx.engine.console_list(ConsoleFilter::default()).entries;
    assert!(
        entries.iter().all(|e| e.request_id != mid),
        "Me never started: {entries:?}"
    );
    assert!(
        entries.iter().all(|e| e.outcome != ConsoleOutcome::Failed),
        "no spurious failure: {entries:?}"
    );
}

/// D16 second half: a warning known only once the dependency answered
/// (JSONPath 0 matches) fails strict before the main request is sent.
#[tokio::test]
async fn ac13_h_strict_fails_on_warning_known_only_after_dependency() {
    let server = chain_server();
    let m = me(
        &server,
        &[("X-T", "{{response(\"Login\", \"missing\").body.nope}}")],
    );
    let mid = m.id;
    let fx = open(vec![login(&server), m]).await;
    let e = err_of(fx.send_ctx(mid, strict()).await);
    assert_eq!(e.code(), "template.strict");
    match &e {
        sendrook_engine::EngineError::Strict { warnings } => {
            assert!(has(warnings, "template.chain_no_match"), "{warnings:?}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(server.paths(), ["/login"], "Me not sent");

    // Cached now (no dependency send): still strict, still nothing sent.
    let e = err_of(fx.send_ctx(mid, strict()).await);
    assert_eq!(e.code(), "template.strict");
    assert_eq!(server.paths(), ["/login"]);
}

/// D15: every completed response is cached whatever its status.
#[tokio::test]
async fn ac12_b_error_status_responses_are_chained_too() {
    let server = chain_server();
    let f = at(&server, "Fail", "/fail");
    let m = me(
        &server,
        &[
            ("X-S", "{{response(\"Fail\").status}}"),
            ("X-E", "{{response(\"Fail\").body.error}}"),
        ],
    );
    let (fid, mid) = (f.id, m.id);
    let fx = open(vec![f, m]).await;
    fx.ok(fid).await;
    let (_, _, w) = fx.ok(mid).await;
    assert!(w.is_empty(), "{w:?}");
    let hit = server.last();
    assert_eq!(hdr(&hit, "x-s"), "500");
    assert_eq!(hdr(&hit, "x-e"), "e1");
}

/// AC-17.a/c through a chain: the prompt answer and `.env` value used by the
/// dependency reach its wire but never its console entry, nor the error of a
/// failed dependency.
#[tokio::test]
async fn ac17_c_dependency_console_entry_masks_prompt_and_dotenv_values() {
    let key = "SR_M3_SHIP_CHAIN_SECRET";
    assert!(std::env::var(key).is_err(), "test needs {key} unset");
    let server = chain_server();
    let l = with_headers(
        login(&server),
        &[
            ("X-Otp", "{{otp}}"),
            ("X-Key", &format!("{{{{process.env.{key}}}}}")),
        ],
    );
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
    std::fs::write(fx.path(".env"), format!("{key}=s3cr3t-dotenv\n")).unwrap();
    let ctx = SendContext {
        prompt_answers: vars(&[("otp", "s3cr3t-otp")]),
        ..SendContext::default()
    };
    fx.ok_ctx(mid, ctx.clone()).await;
    let hits = server.hits();
    assert_eq!(
        hdr(&hits[0], "x-otp"),
        "s3cr3t-otp",
        "value reached the wire"
    );
    assert_eq!(hdr(&hits[0], "x-key"), "s3cr3t-dotenv");

    let snap = fx.engine.console_list(ConsoleFilter::default());
    assert_eq!(snap.entries.len(), 2, "{snap:?}");
    let listed = format!("{snap:?}");
    for e in &snap.entries {
        let detail = format!("{:?}", fx.engine.console_get(e.id).unwrap());
        for leak in ["s3cr3t-otp", "s3cr3t-dotenv"] {
            assert!(!listed.contains(leak), "{leak} in console_list: {listed}");
            assert!(!detail.contains(leak), "{leak} in entry: {detail}");
        }
    }

    // Dependency failure: the error names ref + code, never a value.
    let dead = with_headers(
        request("Dead", "POST", &format!("{}/x", dead_base())),
        &[("X-Otp", "{{otp}}")],
    );
    let d = me(
        &server,
        &[("X-T", "{{response(\"Dead\", \"missing\").body.token}}")],
    );
    let did = d.id;
    let fx = open(vec![dead, d]).await;
    let mut ws_ctx = ctx;
    ws_ctx.overrides = vars(&[("otp", "s3cr3t-over")]);
    let e = err_of(fx.send_ctx(did, ws_ctx).await);
    assert_eq!(e.code(), "template.chain_failed");
    let text = format!("{e} {:?}", e.args());
    assert!(!text.contains("s3cr3t-"), "{text}");
}
