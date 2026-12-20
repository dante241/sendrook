//! Auth over IPC: `item_config_set` with `auth`, `request_edit {Auth}`,
//! `request_inherited_auth`, and the OAuth2 flow commands on paths that touch
//! neither the OS keychain nor the system browser (see the header of main.rs).

use std::time::Duration;

use serde_json::{Value, json};

use crate::m3b::{
    Server, WAIT, Window, code, err, harness, invoke, ok, on_window, revision, send, set_globals,
    var, workspace,
};

fn basic(user: &str, pass: &str) -> Value {
    json!({ "type": "basic", "username": user, "password": pass })
}

fn set_auth(w: &Window, id: &str, auth: Value) -> Value {
    ok(
        w,
        "item_config_set",
        json!({
            "id": id,
            "variables": [],
            "headers": [],
            "auth": auth,
            "expectedRevision": revision(w),
        }),
    )
}

fn edit_auth(w: &Window, id: &str, auth: Value) {
    ok(
        w,
        "request_edit",
        json!({ "id": id, "edit": { "Auth": auth } }),
    );
    ok(w, "request_save", json!({ "id": id }));
}

fn oauth2(grant: &str, token_url: &str, callback_url: Option<&str>) -> Value {
    json!({
        "type": "oauth2",
        "grant": grant,
        "token_url": token_url,
        "auth_url": format!("{token_url}/authorize"),
        "client_id": "cid",
        "client_secret": "csec",
        "username": "alice",
        "password": "pw-alice",
        "pkce": true,
        "callback_url": callback_url,
        "client_auth": "body",
        "add_to": "header",
        "auto_refresh": true,
    })
}

#[test]
fn ac10_c_request_inherited_auth_names_collection_owner() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    set_auth(&h.main, &ws.collection, basic("u", "p"));
    let got = h.ok("request_inherited_auth", json!({ "id": ws.request }));
    assert_eq!(got["auth"]["type"], "basic", "{got}");
    assert_eq!(got["auth"]["username"], "u");
    assert_eq!(got["owner"]["kind"], "collection", "{got}");
    assert_eq!(got["owner"]["id"], ws.collection.as_str());
    assert_eq!(got["owner"]["name"], "Users");
}

#[test]
fn ac10_c_request_inherited_auth_without_owner_is_none() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let got = h.ok("request_inherited_auth", json!({ "id": ws.request }));
    assert_eq!(got["auth"]["type"], "none", "never inherit: {got}");
    assert!(got["owner"].is_null(), "{got}");
}

#[test]
fn ac10_d_item_config_set_with_auth_round_trips_and_is_sent() {
    let h = harness();
    let srv = Server::start();
    let ws = workspace(&h.main, "{{base}}/me");
    set_globals(&h.main, json!([var("base", &srv.base)]));
    let r = revision(&h.main);
    let cfg = set_auth(&h.main, &ws.collection, basic("u", "p"));
    assert_eq!(cfg["revision"].as_u64(), Some(r + 1), "{cfg}");
    assert_eq!(cfg["auth"], basic("u", "p"), "{cfg}");

    let got = h.ok("item_config_get", json!({ "id": ws.collection }));
    assert_eq!(got["auth"], basic("u", "p"), "{got}");

    let yaml: String = crate::m3b::files(&ws.root())
        .into_iter()
        .filter(|(rel, _)| rel.ends_with("_collection.yaml"))
        .map(|(_, b)| String::from_utf8(b).unwrap())
        .collect();
    assert!(yaml.contains("auth:"), "{yaml}");
    assert!(yaml.contains("type: basic"), "{yaml}");

    send(&h.main, &ws.request);
    let hits = srv.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some("Basic dTpw")
    );

    let stale = err(
        &h.main,
        "item_config_set",
        json!({
            "id": ws.collection,
            "variables": [],
            "headers": [],
            "auth": { "type": "none" },
            "expectedRevision": r,
        }),
    );
    assert_eq!(code(&stale), "vars.stale_revision", "{stale}");
}

#[test]
fn ac10_b_request_edit_auth_reaches_the_wire() {
    let h = harness();
    let srv = Server::start();
    let ws = workspace(&h.main, &format!("{}/me", srv.base));
    set_auth(&h.main, &ws.collection, basic("u", "p"));
    edit_auth(
        &h.main,
        &ws.request,
        json!({ "type": "bearer", "token": "t1" }),
    );
    send(&h.main, &ws.request);
    assert_eq!(
        srv.hits()[0].header("authorization").as_deref(),
        Some("Bearer t1"),
        "request auth wins over the collection's"
    );
    let inherited = h.ok("request_inherited_auth", json!({ "id": ws.request }));
    assert_eq!(inherited["auth"]["type"], "bearer", "{inherited}");
    assert!(inherited["owner"].is_null(), "own auth: {inherited}");
}

#[test]
fn ac09_h_unknown_flow_is_flow_unknown_for_wait_and_cancel() {
    let h = harness();
    workspace(&h.main, "http://127.0.0.1:9/");
    for cmd in ["auth_oauth2_wait", "auth_oauth2_cancel"] {
        let e = h.err(cmd, json!({ "flowId": "no-such-flow" }));
        assert_eq!(code(&e), "auth.flow_unknown", "{cmd}: {e}");
    }
}

#[test]
fn ac09_i_non_loopback_callback_is_unsupported() {
    let h = harness();
    let idp = Server::start();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    edit_auth(
        &h.main,
        &ws.request,
        oauth2(
            "authorization_code",
            &idp.base,
            Some("https://app.example/cb"),
        ),
    );
    let e = h.err("auth_oauth2_authorize", json!({ "ownerId": ws.request }));
    assert_eq!(code(&e), "auth.oauth2_callback_unsupported", "{e}");
    assert_eq!(idp.count(), 0);
}

/// Password grant against a provider answering `400 invalid_client` after
/// 1.5 s: nothing to open, nothing stored. When the flow runs asynchronously,
/// its progress reaches `auth://<flow_id>` on the calling window only and
/// `auth_oauth2_wait` ends with `auth.oauth2_token_failed`.
#[test]
fn ac09_f_failed_password_flow_emits_auth_event_to_calling_window_only() {
    let h = harness();
    let idp = Server::with(Duration::from_millis(1500), |_| {
        (
            "400 Bad Request",
            vec![],
            "application/json",
            r#"{"error":"invalid_client"}"#.to_string(),
        )
    });
    let target = Server::start();
    let ws = workspace(&h.main, &format!("{}/me", target.base));
    edit_auth(
        &h.main,
        &ws.request,
        oauth2("password", &format!("{}/token", idp.base), None),
    );
    let other = h.open_request_window(&h.main, &ws.request);
    std::thread::sleep(Duration::from_millis(300));

    match invoke(
        &h.main,
        "auth_oauth2_authorize",
        json!({ "ownerId": ws.request }),
    ) {
        Err(e) => assert_eq!(code(&e), "auth.oauth2_token_failed", "{e}"),
        Ok(flow) => {
            let id = flow["flow_id"].as_str().expect("OAuth2Flow.flow_id");
            assert!(flow["authorize_url"].is_null(), "{flow}");
            assert!(flow["verification_uri"].is_null(), "{flow}");
            let topic = format!("auth://{id}");
            let mine = on_window(&h.main, &topic);
            let theirs = on_window(&other, &topic);
            let e = h.err("auth_oauth2_wait", json!({ "flowId": id }));
            assert_eq!(code(&e), "auth.oauth2_token_failed", "{e}");
            assert!(
                mine.wait_match(WAIT, |v| v["flow_id"] == id && v["status"] == "error")
                    .is_some(),
                "calling window got no auth://{id} error: {:?}",
                mine.all()
            );
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(theirs.len(), 0, "other window got {:?}", theirs.all());
        }
    }
    assert_eq!(target.count(), 0, "no target request");
    let calls = idp.hits();
    assert_eq!(calls.len(), 1, "one token request");
    assert!(
        calls[0].body.contains("grant_type=password"),
        "{}",
        calls[0].body
    );
    assert!(
        calls[0].body.contains("username=alice"),
        "{}",
        calls[0].body
    );
}

/// A sign-in page that is not an `http`/`https` link — `auth_url` from the
/// workspace or `verification_uri` from the provider — is `app.invalid_link`
/// and is never handed to the system browser.
#[test]
fn ac10_non_http_sign_in_link_is_invalid_link() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    for bad in ["file:///etc/passwd", "smb://x", "myapp://x"] {
        let mut auth = oauth2("authorization_code", "http://127.0.0.1:9", None);
        auth["auth_url"] = json!(bad);
        edit_auth(&h.main, &ws.request, auth);
        let e = h.err("auth_oauth2_authorize", json!({ "ownerId": ws.request }));
        assert_eq!(code(&e), "app.invalid_link", "auth_url {bad}: {e}");

        let reply = format!(
            r#"{{"device_code":"dc","user_code":"UC","verification_uri":"{bad}","interval":5,"expires_in":600}}"#
        );
        let idp = Server::with(Duration::ZERO, move |_| {
            ("200 OK", vec![], "application/json", reply.clone())
        });
        let mut auth = oauth2("device_code", &format!("{}/token", idp.base), None);
        auth["device_url"] = json!(format!("{}/device", idp.base));
        edit_auth(&h.main, &ws.request, auth);
        let e = h.err("auth_oauth2_authorize", json!({ "ownerId": ws.request }));
        assert_eq!(code(&e), "app.invalid_link", "verification_uri {bad}: {e}");
        assert_eq!(idp.count(), 1, "only the device authorization request");
    }
}
