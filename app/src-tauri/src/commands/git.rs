//! Source control of the workspace folder: status, repository creation, branches,
//! commits, diffs, staging, sync with the upstream and merge conflicts. Status changes
//! arrive as `git://changed` (`GitStatus`) in the main and Git windows of the workspace.

use sendrook_model::{
    ErrorInfo, GitBranch, GitCommit, GitConflict, GitDiff, GitResolution, GitStatus, GitSyncKind,
    Id,
};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Source control state of the workspace.
#[tauri::command]
#[specta::specta]
pub async fn git_status<R: Runtime>(window: WebviewWindow<R>) -> Result<GitStatus, ErrorInfo> {
    engine(&window)?.git_status().await.map_err(error_info)
}

/// Makes the workspace folder a repository with a first commit of its files.
#[tauri::command]
#[specta::specta]
pub async fn git_init<R: Runtime>(window: WebviewWindow<R>) -> Result<(), ErrorInfo> {
    engine(&window)?.git_init().await.map_err(error_info)
}

/// Local branches.
#[tauri::command]
#[specta::specta]
pub async fn git_branches<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Vec<GitBranch>, ErrorInfo> {
    engine(&window)?.git_branches().await.map_err(error_info)
}

/// The last `limit` commits.
#[tauri::command]
#[specta::specta]
pub async fn git_log<R: Runtime>(
    window: WebviewWindow<R>,
    limit: u32,
) -> Result<Vec<GitCommit>, ErrorInfo> {
    engine(&window)?.git_log(limit).await.map_err(error_info)
}

/// Diff of `path` (relative to the workspace root), staged or not.
#[tauri::command]
#[specta::specta]
pub async fn git_diff<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    staged: bool,
) -> Result<GitDiff, ErrorInfo> {
    engine(&window)?
        .git_diff(path, staged)
        .await
        .map_err(error_info)
}

/// Stages `paths`.
#[tauri::command]
#[specta::specta]
pub async fn git_stage<R: Runtime>(
    window: WebviewWindow<R>,
    paths: Vec<String>,
) -> Result<(), ErrorInfo> {
    engine(&window)?.git_stage(paths).await.map_err(error_info)
}

/// Unstages `paths`.
#[tauri::command]
#[specta::specta]
pub async fn git_unstage<R: Runtime>(
    window: WebviewWindow<R>,
    paths: Vec<String>,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .git_unstage(paths)
        .await
        .map_err(error_info)
}

/// Commits the staged changes with `message`.
#[tauri::command]
#[specta::specta]
pub async fn git_commit<R: Runtime>(
    window: WebviewWindow<R>,
    message: String,
) -> Result<GitCommit, ErrorInfo> {
    engine(&window)?
        .git_commit(message)
        .await
        .map_err(error_info)
}

/// Switches to `branch`, creating it from `HEAD` when `create`.
#[tauri::command]
#[specta::specta]
pub async fn git_switch<R: Runtime>(
    window: WebviewWindow<R>,
    branch: String,
    create: bool,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .git_switch(branch, create)
        .await
        .map_err(error_info)
}

/// Fetches, pulls or pushes as operation `op` (cancelled with `git_cancel`).
#[tauri::command]
#[specta::specta]
pub async fn git_sync<R: Runtime>(
    window: WebviewWindow<R>,
    kind: GitSyncKind,
    op: Id,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .git_sync(kind, op)
        .await
        .map_err(error_info)
}

/// Cancels sync `op`; `false` when none runs under that id.
#[tauri::command]
#[specta::specta]
pub async fn git_cancel<R: Runtime>(window: WebviewWindow<R>, op: Id) -> Result<bool, ErrorInfo> {
    Ok(engine(&window)?.git_cancel(op))
}

/// Both sides of conflicted file `path`.
#[tauri::command]
#[specta::specta]
pub async fn git_conflict<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<GitConflict, ErrorInfo> {
    engine(&window)?
        .git_conflict(path)
        .await
        .map_err(error_info)
}

/// Resolves conflicted file `path` as `resolution` says.
#[tauri::command]
#[specta::specta]
pub async fn git_resolve<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    resolution: GitResolution,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .git_resolve(path, resolution)
        .await
        .map_err(error_info)
}

/// Aborts the merge in progress.
#[tauri::command]
#[specta::specta]
pub async fn git_merge_abort<R: Runtime>(window: WebviewWindow<R>) -> Result<(), ErrorInfo> {
    engine(&window)?.git_merge_abort().await.map_err(error_info)
}
