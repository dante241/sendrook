//! Helpers of the history tests of scripts, on top of the shared `team-api` fixture
//! (`scripts_support`): tab sends (only those are recorded) and the stored entry.

#![allow(dead_code, unused_imports)]

#[path = "../scripts_support/mod.rs"]
mod scripts;
pub use scripts::*;

use std::fs;
use std::path::Path;

use sendrook_engine::{CancellationToken, Engine, EngineShared};
use sendrook_model::{HistoryEntry, Id, ResponseView, SecretScope, SendContext, TrustDecision};
use tempfile::TempDir;

/// The history entry a tab send was recorded as, once written.
pub async fn stored(engine: &Engine, view: &ResponseView) -> HistoryEntry {
    engine.history_idle().await;
    let id = view.history_id.expect("the tab send is recorded");
    engine.history_get(id).await.unwrap()
}

/// Sends `id` from tab `tab-1` of `engine` and returns the view.
pub async fn tab_send(engine: &Engine, id: Id) -> ResponseView {
    engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view")
}

/// Bytes of `history.sqlite` and its `-wal` / `-shm` companions under `data`.
pub fn history_bytes(data: &Path) -> Vec<u8> {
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

/// A trusted engine over `team-api` whose data dir starts with
/// `fixtures/history-v1.sqlite` (a history database written before scripts existed).
///
/// That file has the schema of `user_version = 1` (table `entry` without script
/// columns, plus `entry_fts`) and one entry `01HXM5AE0000000000000000E1` whose
/// `request_json` holds the Postman event list under `scripts`. Its `started_unix_ms`
/// is 4102444800000 (year 2100) so opening it never prunes the entry by age. Made with
/// the `sqlite3` CLI: `UPDATE entry SET started_unix_ms = 4102444800000; VACUUM;`
/// then `PRAGMA wal_checkpoint(TRUNCATE);` and the `-wal`/`-shm` files removed.
pub struct OldHistory {
    pub data: TempDir,
    pub dir: TempDir,
    pub server: Server,
    pub ids: Ids,
    pub engine: Engine,
}

pub async fn old_history() -> OldHistory {
    let data = tempfile::tempdir().unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/acceptance_m5a/fixtures/history-v1.sqlite"),
        data.path().join("history.sqlite"),
    )
    .unwrap();
    let server = fixture_server();
    let (ws, ids) = team_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    write_team(dir.path(), &ws, true);
    let options = team_options(&store(), data.path(), sendrook_script::Limits::default());
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine.open_workspace(dir.path()).await.unwrap();
    engine.select_environment(Some(ids.dev)).await.unwrap();
    let token = SecretScope::Environment { id: ids.dev };
    (engine.secret_set(token, "token".into(), SECRET.into()))
        .await
        .unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    OldHistory {
        data,
        dir,
        server,
        ids,
        engine,
    }
}
