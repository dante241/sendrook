//! Script behaviour checked through a real send of the engine (not a fake host):
//! `pm.variables` precedence over the scopes the engine builds, `pm.sendRequest` in its
//! Postman object form, a 9 MiB response body and more than 500 log lines.
//!
//! Clause map:
//! - AC-06.b: `pm.variables.get` follows AR-31 over the engine's scopes (collection < folder <
//!   environment < `--var`; a `pm.variables.set` wins)
//! - AC-08.h: `GET /big` (9 MiB) → `text().length` = 8 MiB + warning `script.body_truncated`
//! - AC-12.d: `pm.sendRequest({url, method, header, body: {mode: "raw", raw}})` reaches the
//!   server with that method, header and body; `{{…}}` in the URL is resolved
//! - AC-18.a, AC-18.b: 600 log lines → the result and the console entry keep 500, warning
//!   `script.logs_truncated`

use crate::scripts_vars_support;

use scripts_vars_support::*;
use sendrook_model::{Item, SendContext};

const BODY_LIMIT: usize = 8 * 1024 * 1024;

/// Collection `Prec` (`v` = c) → folder `F` (`v` = f) → request `R` logging
/// `pm.variables.get("v")` from its pre-request script, then setting a local `v` and
/// logging it again. `env_v` adds `v` = e to `Development`.
async fn precedence(env_v: bool) -> (Team, sendrook_model::Id) {
    let mut id = None;
    let t = team_with(TeamOptions::default(), |ws, _| {
        let r = plain(
            "R",
            pre(r#"console.log(pm.variables.get("v")); pm.variables.set("v", "l"); console.log(pm.variables.get("v"));"#),
        );
        id = Some(r.id);
        let mut f = folder("F", vec![Item::Request(r)]);
        f.variables = vec![var("v", "f")];
        let mut c = collection("Prec", vec![Item::Folder(f)]);
        c.variables = vec![var("v", "c")];
        ws.collections.push(c);
        if env_v {
            ws.environments[0].variables.push(var("v", "e"));
        }
    })
    .await;
    t.trust().await;
    (t, id.unwrap())
}

#[tokio::test]
async fn ac06_b_variables_get_follows_the_scope_order_of_a_send() {
    let (t, id) = precedence(false).await;
    assert_eq!(log_texts(&t.ok(id).await.script_logs), ["f", "l"]);

    let (t, id) = precedence(true).await;
    assert_eq!(log_texts(&t.ok(id).await.script_logs), ["e", "l"]);

    let mut ctx = SendContext::default();
    ctx.overrides.insert("v".into(), "o".into());
    let d = done(t.send_ctx(id, ctx).await.unwrap());
    assert_eq!(log_texts(&d.script_logs), ["o", "l"]);
}

#[tokio::test]
async fn ac08_h_a_9_mib_body_is_cut_to_8_mib_with_a_warning() {
    let r = scripted(
        request("Big", "GET", &at("/big")),
        post(concat!(
            r#"pm.test("cut", () => pm.expect(pm.response.text().length).to.equal(8388608));"#,
            "\n",
            r#"console.log(pm.response.text().length);"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(verdicts(&d.tests), pass(&["cut"]));
    assert_eq!(log_texts(&d.script_logs), [BODY_LIMIT.to_string()]);
    let w = with_code(&d.warnings, "script.body_truncated");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
}

#[tokio::test]
async fn ac12_d_send_request_object_form_reaches_the_server() {
    let r = plain(
        "Object form",
        pre(concat!(
            r#"pm.sendRequest({url: "{{baseUrl}}/echo?s=1", method: "POST", "#,
            r#"header: [{key: "X-A", value: "1"}], body: {mode: "raw", raw: "{\"k\":1}"}}, "#,
            r#"(err, res) => console.log(err === null, res.code));"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(log_texts(&d.script_logs), ["true 200"]);
    let hit = hits_on(&t.server, "/echo").pop().expect("no /echo request");
    assert_eq!(hit.method, "POST");
    assert_eq!(query_of(&hit, "s").as_deref(), Some("1"));
    assert_eq!(hit.header("x-a").as_deref(), Some("1"));
    assert_eq!(hit.body_text(), r#"{"k":1}"#);
}

#[tokio::test]
async fn ac18_b_more_than_500_log_lines_keep_500_in_the_result_and_console() {
    let r = plain(
        "Chatty",
        post(r#"for (let i = 0; i < 600; i++) console.log("line " + i);"#),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let d = t.ok(id).await;
    assert_eq!(d.script_logs.len(), 500);
    assert_eq!(d.script_logs[499].text, "line 499");
    assert_eq!(with_code(&d.warnings, "script.logs_truncated").len(), 1);
    assert_eq!(console_of(&t.engine, id).script_logs.len(), 500);
}
