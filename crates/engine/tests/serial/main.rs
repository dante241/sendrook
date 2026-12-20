//! Engine integration tests that share process-wide state, one binary: each former
//! `tests/<file>.rs` binary is the module `<file>` (`cargo test -p sendrook-engine
//! --test serial <file>::`). They scan the temp dir for spill files, count worker
//! processes and hold time budgets, so every test holds `serial_guard()`, and spill
//! files go to `private_temp_dir()`.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

#[path = "../history_record.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod history_record;
#[path = "../perf_load.rs"]
mod perf_load;
#[path = "../perf_response.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod perf_response;
#[path = "../perf_transform.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod perf_transform;
#[path = "../response_files.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod response_files;
#[path = "../response_store.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod response_store;
#[path = "../snapshots.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod snapshots;
#[path = "../transform.rs"]
mod transform;

/// Temp dir private to this test process: every later `tempfile` file of the process
/// (spilled bodies included) is created under it.
pub fn private_temp_dir() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        tempfile::env::override_temp_dir(dir.path()).unwrap();
        dir
    })
    .path()
}

/// Runs the tests of this binary one at a time; a panicked holder does not block the
/// next one.
pub fn serial_guard() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}
