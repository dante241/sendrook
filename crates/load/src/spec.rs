//! A load test spec as typed in the GUI, parsed into a `LoadConfig`.

use sendrook_model::{LoadConfig, LoadSpec};

use crate::parse_duration;
use sendrook_engine::EngineError;

/// Parses the fields of `spec`, in the order vus, rps, duration, ramp-up; text that does
/// not parse is `load.invalid {field}`. An empty `rps` is unset, `ramp_up` may be zero.
/// Limits are checked by `load_plan`.
pub fn spec_config(spec: &LoadSpec) -> Result<LoadConfig, EngineError> {
    let invalid = |field: &str| EngineError::LoadInvalid {
        field: field.into(),
    };
    let vus = spec.vus.trim().parse().map_err(|_| invalid("vus"))?;
    let rps = match spec.rps.trim() {
        "" => None,
        rps => Some(rps.parse().map_err(|_| invalid("rps"))?),
    };
    let duration_ms = parse_duration(spec.duration.trim()).map_err(|_| invalid("duration"))?;
    let ramp_up_ms = ramp_up(spec.ramp_up.trim()).ok_or_else(|| invalid("ramp_up"))?;
    Ok(LoadConfig {
        vus,
        rps,
        duration_ms,
        ramp_up_ms,
        no_limits: false,
    })
}

/// A duration as `parse_duration` reads it, or zero written as one (`0`, `0s`).
fn ramp_up(text: &str) -> Option<u64> {
    if let Ok(ms) = parse_duration(text) {
        return Some(ms);
    }
    let mut digits = text.bytes().filter(u8::is_ascii_digit).peekable();
    let zero = digits.peek().is_some() && digits.all(|b| b == b'0');
    // Same shape with every digit non-zero: zero only if the form itself is valid.
    (zero && parse_duration(&text.replace('0', "1")).is_ok()).then_some(0)
}
