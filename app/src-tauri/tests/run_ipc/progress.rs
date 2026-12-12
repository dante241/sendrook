//! `run_start` → `Ok(())`, then `RunProgress` on `run://<run_id>` of the calling window:
//! `Event`s, then exactly one terminal `Completed`/`Failed`.

use serde_json::{Value, json};

use crate::support::*;

fn history_len(w: &Window) -> usize {
    let query =
        json!({ "query": { "text": null, "request_id": null, "before": null, "limit": 50 } });
    ok(w, "history_list", query)["entries"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn ac21_a_a_one_request_run_sends_started_events_then_one_completed_to_the_caller() {
    let f = fx(true);
    let id = run_id();
    let event = format!("run://{id}");
    let mine = record(&f.runner, &event);
    let main = record(&f.h.main, &event);
    let args = start_args(&id, &f.ws.shop, options(&[&f.ws.get_json], 1));
    assert_eq!(ok(&f.runner, "run_start", args), Value::Null);

    let all = finished(&mine);
    assert_eq!(all[0]["Event"]["kind"], "started", "{all:?}");
    assert_eq!(all.iter().filter(|v| is_terminal(v)).count(), 1, "{all:?}");
    let (last, rest) = all.split_last().unwrap();
    assert!(last.get("Completed").is_some(), "{last}");
    assert!(rest.iter().all(|v| v.get("Event").is_some()), "{all:?}");
    let done = rest.iter().filter(|v| v["Event"]["kind"] == "request_done");
    assert_eq!(done.count(), 1, "{all:?}");
    assert!(
        main.lock().unwrap().is_empty(),
        "only the calling window gets the run"
    );
}

#[test]
fn ac21_b_the_server_gets_the_chosen_requests_in_user_order_per_iteration() {
    let f = fx(true);
    let before = history_len(&f.h.main);
    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let opts = options(&[&f.ws.status, &f.ws.get_json], 2);
    ok(&f.runner, "run_start", start_args(&id, &f.ws.shop, opts));

    let all = finished(&events);
    let report = &all.last().unwrap()["Completed"];
    assert_eq!(report["cancelled"], false, "{report}");
    assert_eq!(
        f.srv.paths(),
        ["/status/200", "/json", "/status/200", "/json"],
        "selected requests in the user's order, once per iteration"
    );
    assert_eq!(history_len(&f.h.main), before, "a run writes no history");
}
