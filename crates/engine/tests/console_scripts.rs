//! Script logs in the console list: the summaries carry them, the filter searches their
//! text and a `warn`/`error` log makes its entry an error.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-18.c (data) | `summaries_carry_the_script_logs_of_their_entry` |
//! | AC-18.e | `warn_and_error_logs_put_their_entry_under_the_error_level` |
//! | AC-18.f | `the_query_matches_script_log_text` |

use crate::scripts_support;

use scripts_support::*;
use sendrook_model::{ConsoleFilter, ConsoleLevel, ConsoleSummary, Id};

fn listed(t: &Team, filter: ConsoleFilter) -> Vec<ConsoleSummary> {
    t.engine.console_list(filter).entries
}

fn ids(list: &[ConsoleSummary]) -> Vec<Id> {
    list.iter().map(|s| s.request_id).collect()
}

/// Three completed sends of `/plain` (200, no resolve warnings): one logging plainly, one
/// warning, one with an error log.
async fn logged() -> (Team, [Id; 3]) {
    let plain = scripted(
        request("Plain log", "GET", &at("/plain")),
        post("console.log(\"lastUser = Sendrook\");"),
    );
    let warned = scripted(
        request("Warned", "GET", &at("/plain")),
        post("console.warn(\"slow upstream\");"),
    );
    let errored = scripted(
        request("Errored", "GET", &at("/plain")),
        post("console.error(\"bad shape\");"),
    );
    let all = [plain.id, warned.id, errored.id];
    let t = trusted_lab(vec![plain, warned, errored]).await;
    for id in all {
        t.ok(id).await;
    }
    (t, all)
}

#[tokio::test]
async fn summaries_carry_the_script_logs_of_their_entry() {
    let (t, [plain, warned, _]) = logged().await;
    let list = listed(&t, ConsoleFilter::default());
    let of = |id: Id| {
        let s = list.iter().find(|s| s.request_id == id).expect("listed");
        serde_json::to_value(s).unwrap()["script_logs"].clone()
    };
    let logs = of(plain);
    assert_eq!(logs[0]["text"], "lastUser = Sendrook", "{logs}");
    assert_eq!(
        logs[0]["level"],
        serde_json::to_value(ConsoleLevel::Log).unwrap(),
        "{logs}"
    );
    assert_eq!(
        of(warned)[0]["level"],
        serde_json::to_value(ConsoleLevel::Warn).unwrap()
    );
}

#[tokio::test]
async fn warn_and_error_logs_put_their_entry_under_the_error_level() {
    let (t, [plain, warned, errored]) = logged().await;
    let errors = listed(
        &t,
        ConsoleFilter {
            level: Some(ConsoleLevel::Error),
            ..ConsoleFilter::default()
        },
    );
    let got = ids(&errors);
    assert!(got.contains(&warned), "{got:?}");
    assert!(got.contains(&errored), "{got:?}");
    assert!(!got.contains(&plain), "{got:?}");
}

#[tokio::test]
async fn the_query_matches_script_log_text() {
    let (t, [plain, warned, errored]) = logged().await;
    let by = |q: &str| {
        ids(&listed(
            &t,
            ConsoleFilter {
                query: q.to_owned(),
                ..ConsoleFilter::default()
            },
        ))
    };
    assert_eq!(by("lastuser = sendrook"), [plain]);
    assert_eq!(by("SLOW UPSTREAM"), [warned]);
    assert_eq!(by("bad shape"), [errored]);
    assert!(by("nowhere in any log").is_empty());
}
