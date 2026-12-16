//! Local mock servers of the workspace for the API Design window: the saved mocks, and
//! starting, stopping, tuning and the traffic of running ones. Each mock listens on
//! `127.0.0.1`. Hits and state changes arrive as `mock://traffic` (`MockHit`) and
//! `mock://changed` (`MockInfo`).

use std::collections::BTreeMap;

use sendrook_engine::i18n::Translator;
use sendrook_model::{ErrorInfo, Id, MockHit, MockInfo, MockKnobs, SavedMock};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine_mocks;

/// `id` as a mock id; one that is no id at all names no mock (`mock.not_found`).
fn mock_id(id: &str) -> Result<Id, ErrorInfo> {
    id.parse().map_err(|_| {
        let detail = BTreeMap::from([("id".to_owned(), id.to_owned())]);
        ErrorInfo {
            code: "mock.not_found".to_owned(),
            message: Translator::new("en").error("mock.not_found", &detail),
            detail,
        }
    })
}

/// Starts saved mock `id` on its saved port with its saved knobs.
#[tauri::command]
#[specta::specta]
pub async fn mock_start<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<MockInfo, ErrorInfo> {
    let id = mock_id(&id)?;
    let (engine, mocks) = engine_mocks(&window)?;
    mocks
        .mock_start_saved(&engine, id)
        .await
        .map_err(error_info)
}

/// Stops mock `id`; `false` when it was not running.
#[tauri::command]
#[specta::specta]
pub async fn mock_stop<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<bool, ErrorInfo> {
    let Ok(id) = id.parse() else {
        return Ok(false);
    };
    let (engine, mocks) = engine_mocks(&window)?;
    mocks.mock_stop(&engine, id).await.map_err(error_info)
}

/// Running mocks, in start order.
#[tauri::command]
#[specta::specta]
pub async fn mock_list<R: Runtime>(window: WebviewWindow<R>) -> Result<Vec<MockInfo>, ErrorInfo> {
    let (engine, mocks) = engine_mocks(&window)?;
    Ok(mocks.mock_list(&engine))
}

/// Traffic log of running mock `id`, oldest first.
#[tauri::command]
#[specta::specta]
pub async fn mock_traffic<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<Vec<MockHit>, ErrorInfo> {
    let id = mock_id(&id)?;
    let (engine, mocks) = engine_mocks(&window)?;
    mocks.mock_traffic(&engine, id).map_err(error_info)
}

/// Sets the latency and error rate of running mock `id`, and saves them.
#[tauri::command]
#[specta::specta]
pub async fn mock_update<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    knobs: MockKnobs,
) -> Result<MockInfo, ErrorInfo> {
    let id = mock_id(&id)?;
    let (engine, mocks) = engine_mocks(&window)?;
    mocks
        .mock_update(&engine, id, knobs)
        .await
        .map_err(error_info)
}

/// Saved mocks of the workspace.
#[tauri::command]
#[specta::specta]
pub async fn mock_server_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Vec<SavedMock>, ErrorInfo> {
    let (engine, mocks) = engine_mocks(&window)?;
    Ok(mocks.mock_servers(&engine))
}

/// Saves a mock of the spec at `path`.
#[tauri::command]
#[specta::specta]
pub async fn mock_server_create<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<SavedMock, ErrorInfo> {
    let (engine, mocks) = engine_mocks(&window)?;
    mocks
        .mock_server_create(&engine, &path)
        .await
        .map_err(error_info)
}

/// Stops saved mock `id` if it runs, then deletes it.
#[tauri::command]
#[specta::specta]
pub async fn mock_server_delete<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<(), ErrorInfo> {
    let id = mock_id(&id)?;
    let (engine, mocks) = engine_mocks(&window)?;
    mocks
        .mock_server_delete(&engine, id)
        .await
        .map_err(error_info)
}
