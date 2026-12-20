//! `sendrook-http` integration tests that share process-wide state, one binary: each
//! former `tests/<file>.rs` binary is the module `<file>` (`cargo test -p sendrook-http
//! --test serial <file>::`). They scan the temp dir for spill files, so every test holds
//! `serial_guard()`.

use std::sync::{Mutex, MutexGuard, PoisonError};

#[path = "../common/mod.rs"]
mod common;

#[path = "../send_stream_cancel.rs"]
#[expect(
    clippy::await_holding_lock,
    reason = "tests hold serial_guard() for their whole run"
)]
mod send_stream_cancel;

/// Runs the tests of this binary one at a time; a panicked holder does not block the
/// next one.
pub fn serial_guard() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}
