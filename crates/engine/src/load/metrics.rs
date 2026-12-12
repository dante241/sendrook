//! Samples of a load test summed per second and over the whole test.

use sendrook_model::{ErrorCount, LoadBucket, LoadThresholds, LoadTotals, ThresholdResult};

/// The `pct` percentile of `sorted` by nearest rank.
pub fn nearest_rank(_sorted: &[u32], _pct: u32) -> u32 {
    0
}

/// One finished send; `latency_us` is `None` when no response came, `error` is its code.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub latency_us: Option<u32>,
    pub connect_us: u32,
    pub tls_us: u32,
    pub status: Option<u16>,
    pub error: Option<String>,
}

/// Everything a load test measured; `totals.checks_*` are filled by the driver.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoadSummary {
    pub totals: LoadTotals,
    pub buckets: Vec<LoadBucket>,
    pub errors_by_code: Vec<ErrorCount>,
    pub connect_p50_us: u32,
    pub tls_p50_us: u32,
}

/// Collects samples into one-second buckets.
#[derive(Debug, Default)]
pub struct Metrics {}

impl Metrics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `sample`, finished at `at_ms` from the start.
    pub fn record(&mut self, _at_ms: u64, _sample: Sample) {}

    /// Counts a send skipped at `at_ms` because no VU was free.
    pub fn dropped(&mut self, _at_ms: u64) {}

    /// Notes `vus` users busy at `at_ms`.
    pub fn active(&mut self, _at_ms: u64, _vus: u32) {}

    /// The bucket of `second` as measured so far.
    pub fn bucket(&self, _second: u32) -> LoadBucket {
        LoadBucket::default()
    }

    /// Totals and buckets of a test that ran `elapsed_ms`.
    pub fn finish(self, _elapsed_ms: u64) -> LoadSummary {
        LoadSummary::default()
    }
}

/// `thresholds` checked against `totals`, error rate first.
pub fn evaluate_thresholds(
    _thresholds: &LoadThresholds,
    _totals: &LoadTotals,
) -> Vec<ThresholdResult> {
    vec![]
}
