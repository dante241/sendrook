//! Monitor schedules: validation and the next fire time.

use sendrook_model::Schedule;

use crate::EngineError;

/// Longest interval schedule, one day.
pub const MAX_INTERVAL_MINUTES: u32 = 1440;

/// Checks an interval range or a five-field cron expression.
pub fn validate(_s: &Schedule) -> Result<(), EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}

/// The first fire time after `after_unix_ms`, with cron fields read in `tz`.
pub fn next_fire_in<Tz: chrono::TimeZone>(
    _s: &Schedule,
    _after_unix_ms: u64,
    _tz: &Tz,
) -> Result<u64, EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}

/// The first fire time after `after_unix_ms` in local time.
pub fn next_fire(s: &Schedule, after_unix_ms: u64) -> Result<u64, EngineError> {
    next_fire_in(s, after_unix_ms, &chrono::Local)
}
