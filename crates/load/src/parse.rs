//! Durations and percentages as written on the command line.

use sendrook_engine::EngineError;

/// Units with their size in milliseconds; `ms` comes before `m` so it matches first.
/// A duration lists its units largest first, each at most once.
const UNITS: [(&str, u64); 4] = [("ms", 1), ("h", 3_600_000), ("m", 60_000), ("s", 1000)];

/// `text` (`500ms`, `30s`, `2m`, `1h`, `1m30s`; a bare number is seconds) in milliseconds.
pub fn parse_duration(text: &str) -> Result<u64, EngineError> {
    let invalid = || EngineError::LoadDurationInvalid {
        value: text.to_string(),
    };
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        let seconds: u64 = text.parse().map_err(|_| invalid())?;
        return seconds
            .checked_mul(1000)
            .filter(|ms| *ms > 0)
            .ok_or_else(invalid);
    }
    let mut rest = text;
    let mut total: u64 = 0;
    let mut last_factor = u64::MAX;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return Err(invalid());
        }
        let number: u64 = rest[..digits].parse().map_err(|_| invalid())?;
        rest = &rest[digits..];
        let &(unit, factor) = UNITS
            .iter()
            .find(|(unit, _)| rest.starts_with(unit))
            .ok_or_else(invalid)?;
        if factor >= last_factor {
            return Err(invalid());
        }
        last_factor = factor;
        rest = &rest[unit.len()..];
        total = number
            .checked_mul(factor)
            .and_then(|ms| total.checked_add(ms))
            .ok_or_else(invalid)?;
    }
    if total == 0 {
        return Err(invalid());
    }
    Ok(total)
}

/// `text` (`1`, `1.5`, `2%`) as a percentage in `[0, 100]`.
pub fn parse_error_rate(text: &str) -> Result<f64, EngineError> {
    let number = text.strip_suffix('%').unwrap_or(text);
    number
        .parse::<f64>()
        .ok()
        .filter(|pct| (0.0..=100.0).contains(pct))
        .ok_or_else(|| EngineError::LoadThresholdInvalid {
            value: text.to_string(),
        })
}
