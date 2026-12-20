//! AC-15.c: `request_send` without the answer of a prompt variable fails
//! synchronously with `template.prompt_required` before `Started` or any network;
//! with the answer it sends it.

use std::time::Duration;

use serde_json::json;

use crate::m3::{
    Server, add_env, completed, harness, new_id, on_window, prompt_var, send, templated_workspace,
};

#[test]
fn ac15_c_request_send_without_prompt_answer_fails_synchronously() {
    let h = harness();
    let srv = Server::start();
    let ws = templated_workspace(&h.main, &srv, "{{base}}/otp/{{otp}}");
    let dev = add_env(&h.main, "Dev", json!([prompt_var("otp", "000")]));
    h.ok("env_select", json!({ "id": dev }));

    let tab = new_id();
    let ev = on_window(&h.main, &format!("response://{tab}"));
    let e = h.err(
        "request_send",
        json!({ "tabId": tab, "id": ws.request, "promptAnswers": {}, "remember": false }),
    );
    assert_eq!(e["code"], "template.prompt_required", "{e}");
    assert_eq!(e["detail"]["keys"], "otp", "{e}");
    assert_eq!(e["detail"]["default:otp"], "000", "{e}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(ev.len(), 0, "no response event: {:?}", ev.all());
    assert_eq!(srv.count(), 0, "no request reached the server");

    let view = completed(&send(&h.main, &ws.request, json!({ "otp": "123" })));
    assert_eq!(view["status"], 200, "{view}");
    assert_eq!(srv.paths(), vec!["/otp/123".to_string()]);
}
