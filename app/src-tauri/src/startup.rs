//! Launch-time state: startup duration.

use std::sync::OnceLock;
use std::time::Instant;

/// When the process began starting ([`mark_started`] at the top of `run`).
static STARTED: OnceLock<Instant> = OnceLock::new();
/// Startup duration, fixed at its first read (the UI reads it once it is shown).
static STARTUP_MS: OnceLock<u64> = OnceLock::new();

/// Records now as the moment the app started; later calls keep the first moment.
pub(crate) fn mark_started() {
    STARTED.get_or_init(Instant::now);
}

/// Milliseconds the app took to start, rounded up; the first call logs `startup_ms=<n>`.
pub(crate) fn startup_ms() -> u64 {
    *STARTUP_MS.get_or_init(|| {
        let micros = STARTED.get_or_init(Instant::now).elapsed().as_micros();
        let ms = u64::try_from(micros.div_ceil(1000)).unwrap_or(u64::MAX);
        eprintln!("startup_ms={ms}");
        ms
    })
}
