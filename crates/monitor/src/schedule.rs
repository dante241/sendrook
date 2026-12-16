//! Monitor schedules: validation and the next fire time.

use croner::Cron;
use croner::parser::{CronParser, Seconds, Year};
use sendrook_engine::EngineError;
use sendrook_model::Schedule;

/// Longest interval schedule, one day.
pub const MAX_INTERVAL_MINUTES: u32 = 1440;

/// Checks an interval range or a five-field cron expression.
pub fn validate(s: &Schedule) -> Result<(), EngineError> {
    match s {
        Schedule::Interval { minutes } => interval_ms(*minutes).map(drop),
        Schedule::Cron { expr } => parse_cron(expr).map(drop),
    }
}

/// The first fire time after `after_unix_ms`, with cron fields read in `tz`.
pub fn next_fire_in<Tz: chrono::TimeZone>(
    s: &Schedule,
    after_unix_ms: u64,
    tz: &Tz,
) -> Result<u64, EngineError> {
    match s {
        Schedule::Interval { minutes } => Ok(after_unix_ms + interval_ms(*minutes)?),
        Schedule::Cron { expr } => {
            let cron = parse_cron(expr)?;
            let invalid = || invalid(expr.clone());
            let after = i64::try_from(after_unix_ms).map_err(|_| invalid())?;
            let start = tz
                .timestamp_millis_opt(after)
                .single()
                .ok_or_else(invalid)?;
            let next = cron
                .find_next_occurrence(&start, false)
                .map_err(|_| invalid())?;
            u64::try_from(next.timestamp_millis()).map_err(|_| invalid())
        }
    }
}

/// The first fire time after `after_unix_ms` in local time.
pub fn next_fire(s: &Schedule, after_unix_ms: u64) -> Result<u64, EngineError> {
    next_fire_in(s, after_unix_ms, &chrono::Local)
}

fn interval_ms(minutes: u32) -> Result<u64, EngineError> {
    if (1..=MAX_INTERVAL_MINUTES).contains(&minutes) {
        Ok(u64::from(minutes) * 60_000)
    } else {
        Err(invalid(minutes.to_string()))
    }
}

fn parse_cron(expr: &str) -> Result<Cron, EngineError> {
    CronParser::builder()
        .seconds(Seconds::Disallowed)
        .year(Year::Disallowed)
        .build()
        .parse(expr)
        .map_err(|_| invalid(expr.to_string()))
}

fn invalid(value: String) -> EngineError {
    EngineError::ScheduleInvalid { value }
}
