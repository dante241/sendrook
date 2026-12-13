//! Chart scales: a rounded value axis and a time axis with readable ticks.

use sendrook_model::{AxisTick, ChartAxis};

/// Time-axis steps in seconds, smallest first.
const STEPS_S: [u64; 12] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];
/// Most intervals between time ticks.
const MAX_INTERVALS: u64 = 5;

/// Axis for values up to `max_value` over `duration_ms`: `y_max` is the smallest
/// {1, 2, 5}·10^k not below `max_value` (1 when `max_value ≤ 0`), with five even ticks;
/// time ticks every step from 0 to `duration_ms`, labelled `m:ss`.
pub fn axis(max_value: f64, duration_ms: u64) -> ChartAxis {
    let y_max = nice_max(max_value);
    let step_ms = STEPS_S
        .iter()
        .find(|step| duration_ms <= MAX_INTERVALS * *step * 1000)
        .unwrap_or(&STEPS_S[STEPS_S.len() - 1])
        * 1000;
    let x_ticks = (0..=duration_ms / step_ms)
        .map(|k| {
            let at_ms = k * step_ms;
            let seconds = at_ms / 1000;
            AxisTick {
                at_ms,
                label: format!("{}:{:02}", seconds / 60, seconds % 60),
            }
        })
        .collect();
    ChartAxis {
        y_max,
        y_ticks: [0.0, 0.25, 0.5, 0.75, 1.0].map(|f| f * y_max).to_vec(),
        x_ticks,
    }
}

/// The smallest {1, 2, 5}·10^k at or above `max_value`; 1 when not positive.
fn nice_max(max_value: f64) -> f64 {
    if !max_value.is_finite() || max_value <= 0.0 {
        return 1.0;
    }
    let mut base = 10f64.powf(max_value.log10().floor());
    // `log10` may round up across a power of ten; keep `base ≤ max_value`.
    if base > max_value {
        base /= 10.0;
    }
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * base)
        .find(|v| *v >= max_value)
        .unwrap_or(10.0 * base)
}
