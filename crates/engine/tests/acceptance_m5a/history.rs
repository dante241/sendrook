//! Test results and script logs in history (AC-17.a, AC-17.b, AC-17.c, AC-17.e).
//! `fixtures/history-v1.sqlite` is a history database written before scripts existed:
//! one entry (`ENTRY`) whose request still carries the Postman event list under
//! `scripts`.

use std::fs;
use std::path::Path;

use sendrook_engine::{CancellationToken, Engine, EngineShared};
use sendrook_model::{HistoryEntry, HistoryQuery, Id, SendContext};

use crate::support::*;

const ENTRY: &str = "01HXM5AE0000000000000000E1";

async fn last_entry(t: &Team, request: Id) -> HistoryEntry {
    t.engine.history_idle().await;
    let page = t
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(request),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let first = page.entries.first().expect("no history entry");
    t.engine.history_get(first.id).await.unwrap()
}

/// Bytes of `history.sqlite` and its `-wal` / `-shm` companions under `data`.
fn history_bytes(data: &Path) -> Vec<u8> {
    let mut out = vec![];
    for entry in fs::read_dir(data).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("history.sqlite"))
        {
            out.extend(fs::read(path).unwrap());
        }
    }
    out
}

#[tokio::test]
async fn ac17_a_history_entry_has_tests_and_logs() {
    let t = trusted().await;
    t.engine
        .send_for_tab(
            "tab-1",
            t.ids.echo,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    let entry = last_entry(&t, t.ids.echo).await;
    assert_eq!(
        verdicts(&entry.tests),
        pass(&["collection ok", "echoes name", "status 200"])
    );
    assert_eq!(log_texts(&entry.script_logs), ["lastUser = \"Sendrook\""]);
}

#[tokio::test]
async fn ac17_b_old_database_opens_with_empty_tests_and_typed_scripts() {
    let data = tempfile::tempdir().unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/acceptance_m5a/fixtures/history-v1.sqlite"),
        data.path().join("history.sqlite"),
    )
    .unwrap();
    let server = fixture_server();
    let (ws, _) = team_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    write_team(dir.path(), &ws, true);
    let engine = Engine::with_shared(
        EngineShared::new(team_options(
            &store(),
            data.path(),
            sendrook_script::Limits::default(),
        ))
        .unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
    let entry = engine.history_get(ENTRY.parse().unwrap()).await.unwrap();
    assert!(entry.tests.is_empty());
    assert!(entry.script_logs.is_empty());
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
async fn ac17_c_logged_secret_is_stored_masked() {
    let r = scripted(
        request("Log token", "GET", &at("/plain")),
        post(r#"console.log("tok", pm.environment.get("token"));"#),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    t.engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    let entry = last_entry(&t, id).await;
    assert_eq!(log_texts(&entry.script_logs), ["tok ***"]);
}

#[tokio::test]
async fn ac17_e_secret_in_test_name_and_error_is_masked_in_history() {
    let r = scripted(
        request("Leaky test", "GET", &at("/plain")),
        post(
            r#"pm.test("tok " + pm.environment.get("token"), () => pm.expect(pm.environment.get("token")).to.equal("x"));"#,
        ),
    );
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    t.engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    let entry = last_entry(&t, id).await;
    assert_eq!(entry.tests.len(), 1, "{:?}", entry.tests);
    assert_eq!(entry.tests[0].name, "tok ***");
    assert!(!dump(&entry.tests).contains(SECRET));
    let bytes = history_bytes(t.data.path());
    assert!(!bytes.is_empty());
    assert!(
        !bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()),
        "the history database holds the secret"
    );
}
