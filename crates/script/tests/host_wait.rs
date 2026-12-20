//! The deadline counts JS time only: waiting in `Host::send_request` is left out, also when
//! the script keeps running after the call.
//!
//! Clause map:
//! - AC-05.e: a 1.5 s host wait followed by ~200 ms of JS stays under a 1000 ms deadline;
//!   control: ~1200 ms of JS after the same wait does time out (the deadline is still
//!   checked after the host call)

use crate::pm_support;

use std::time::Duration;

use pm_support::*;
use sendrook_script::Limits;

fn after_slow_send(busy_ms: u64) -> sendrook_script::ScriptOutcome {
    let mut host = FakeHost::ok(response(200, "OK", &[], b"slow"));
    host.delay = Duration::from_millis(1500);
    let job = pre(&format!(
        r#"pm.sendRequest("http://localhost/slow", () => {{}});
const t = Date.now(); while (Date.now() - t < {busy_ms}) {{}}
console.log("done");"#
    ));
    let limits = Limits {
        timeout_ms: 1000,
        ..Limits::default()
    };
    sendrook_script::run(&job, &mut host, &limits, &|| false)
}

#[test]
fn ac05_e_host_wait_is_left_out_when_js_runs_after_the_call() {
    let outcome = after_slow_send(200);
    assert_eq!(outcome.error, None);
    assert_eq!(texts(&outcome), vec!["done"]);
}

#[test]
fn ac05_e_control_js_time_after_the_call_still_counts() {
    let outcome = after_slow_send(1200);
    let code = outcome.error.map(|e| e.code);
    assert_eq!(code, Some("script.timeout"));
}
