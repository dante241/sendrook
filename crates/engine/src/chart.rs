//! Chart scales: a rounded value axis and a time axis with readable ticks.

use sendrook_model::ChartAxis;

/// Axis for values up to `max_value` over `duration_ms`.
pub fn axis(_max_value: f64, _duration_ms: u64) -> ChartAxis {
    ChartAxis {
        y_max: 0.0,
        y_ticks: vec![],
        x_ticks: vec![],
    }
}
