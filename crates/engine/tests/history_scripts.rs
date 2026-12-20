//! Test results and script logs kept in history.
//!
//! Clause map:
//! - AC-09.e: the history entry of a tab send of `Echo user` is written after the
//!   post-response scripts: it has the 3 tests
//! - AC-17.a: `history_get` of that send has 3 `tests` (run order) + `script_logs`;
//!   `history_view` gives a `ResponseView` with the same `tests` + `script_logs`
//! - AC-17.b: an old history database (earlier `user_version`) opens; its entry has
//!   `tests = []`, no logs, and its `request.scripts` Postman event list reads typed; a new
//!   send is then recorded with its tests in that database
//! - AC-17.c: `console.log` of a secret value is stored as `***`
//! - AC-17.e: a test name and error holding a secret value are stored as `***`; the
//!   database files hold no secret value

use crate::history_scripts_support;

use history_scripts_support::*;

const OLD_ENTRY: &str = "01HXM5AE0000000000000000E1";
const ECHO_TESTS: [&str; 3] = ["collection ok", "echoes name", "status 200"];

#[tokio::test]
async fn ac09_e_history_entry_is_written_after_the_post_scripts() {
    let t = trusted().await;
    let view = tab_send(&t.engine, t.ids.echo).await;
    let entry = stored(&t.engine, &view).await;
    assert_eq!(verdicts(&entry.tests), pass(&ECHO_TESTS));
}

#[tokio::test]
async fn ac17_a_history_get_has_tests_and_logs() {
    let t = trusted().await;
    let view = tab_send(&t.engine, t.ids.echo).await;
    let entry = stored(&t.engine, &view).await;
    assert_eq!(entry.tests, view.tests);
    assert_eq!(log_texts(&entry.script_logs), ["lastUser = \"Sendrook\""]);
    assert_eq!(entry.script_logs, view.script_logs);
}

#[tokio::test]
async fn ac17_a_history_view_restores_tests_and_logs() {
    let t = trusted().await;
    let sent = tab_send(&t.engine, t.ids.echo).await;
    let entry = stored(&t.engine, &sent).await;
    let reopened = t
        .engine
        .history_view("tab-2", entry.summary.id)
        .await
        .unwrap()
        .expect("a stored response");
    assert_eq!(verdicts(&reopened.tests), pass(&ECHO_TESTS));
    assert_eq!(reopened.tests, sent.tests);
    assert_eq!(reopened.script_logs, sent.script_logs);
}

#[tokio::test]
async fn ac17_b_old_database_opens_with_empty_tests_and_typed_scripts() {
    let old = old_history().await;
    let entry = old.engine.history_get(OLD_ENTRY.parse().unwrap()).await;
    let entry = entry.unwrap();
    assert!(entry.tests.is_empty(), "{:?}", entry.tests);
    assert!(entry.script_logs.is_empty(), "{:?}", entry.script_logs);
    assert_eq!(
        entry.request.scripts.pre_request,
        "pm.variables.set(\"a\", \"1\");\npm.variables.set(\"b\", \"2\");"
    );
    assert_eq!(
        entry.request.scripts.post_response,
        "pm.test(\"legacy\", () => {});"
    );
}

#[tokio::test]
async fn ac17_b_old_database_records_new_tests_after_opening() {
    let old = old_history().await;
    let view = tab_send(&old.engine, old.ids.echo).await;
    let entry = stored(&old.engine, &view).await;
    assert_eq!(verdicts(&entry.tests), pass(&ECHO_TESTS));
    assert_eq!(log_texts(&entry.script_logs), ["lastUser = \"Sendrook\""]);
}

#[tokio::test]
async fn ac17_c_logged_secret_is_stored_masked() {
    let r = scripted(
        request("Log token", "GET", &at("/plain")),
        post(r#"console.log("tok", pm.environment.get("token"));"#),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let view = tab_send(&t.engine, id).await;
    let entry = stored(&t.engine, &view).await;
    assert_eq!(log_texts(&entry.script_logs), ["tok ***"]);
}

#[tokio::test]
async fn ac17_e_secret_in_test_name_and_error_is_stored_masked() {
    let r = scripted(
        request("Leaky test", "GET", &at("/plain")),
        post(concat!(
            r#"pm.test("tok " + pm.environment.get("token"), () => "#,
            r#"pm.expect(pm.environment.get("token")).to.equal("x"));"#,
        )),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    let view = tab_send(&t.engine, id).await;
    let entry = stored(&t.engine, &view).await;
    assert_eq!(entry.tests.len(), 1, "{:?}", entry.tests);
    let test = &entry.tests[0];
    assert_eq!(test.name, "tok ***");
    assert!(!test.passed);
    let error = test.error.as_deref().expect("a failed test has an error");
    assert!(error.contains("***") && !error.contains(SECRET), "{error}");
    let bytes = history_bytes(t.data.path());
    assert!(!bytes.is_empty());
    assert!(
        !bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()),
        "the history database holds the secret"
    );
}
