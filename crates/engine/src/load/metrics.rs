//! Samples of a load test summed per second and over the whole test.

use std::collections::BTreeMap;

use sendrook_model::{
    ErrorCount, LoadBucket, LoadThresholdKind, LoadThresholds, LoadTotals, ThresholdResult,
};

use super::MAX_POINTS;

/// Most error codes kept in `errors_by_code`.
const MAX_ERROR_CODES: usize = 10;

/// The `pct` percentile of `sorted` by nearest rank (`⌈pct·n/100⌉`); 0 when empty.
pub fn nearest_rank(sorted: &[u32], pct: u32) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (u64::from(pct) * sorted.len() as u64).div_ceil(100).max(1) as usize;
    sorted[rank.min(sorted.len()) - 1]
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

/// What one second (or a merged run of seconds) measured.
#[derive(Debug, Clone, Default)]
struct Slot {
    requests: u32,
    errors: u32,
    dropped: u32,
    vus: u32,
    /// Status counts of 2xx, 3xx, 4xx, 5xx.
    statuses: [u32; 4],
    latencies: Vec<u32>,
}

impl Slot {
    fn add(&mut self, other: &Slot) {
        self.requests += other.requests;
        self.errors += other.errors;
        self.dropped += other.dropped;
        self.vus = self.vus.max(other.vus);
        for (sum, n) in self.statuses.iter_mut().zip(other.statuses) {
            *sum += n;
        }
        self.latencies.extend_from_slice(&other.latencies);
    }

    /// The bucket of this slot; sorts its latencies in place.
    fn bucket(&mut self, at_ms: u64, width_ms: u64) -> LoadBucket {
        self.latencies.sort_unstable();
        LoadBucket {
            at_ms,
            width_ms,
            requests: self.requests,
            errors: self.errors,
            dropped: self.dropped,
            vus: self.vus,
            p50_us: nearest_rank(&self.latencies, 50),
            p95_us: nearest_rank(&self.latencies, 95),
            p99_us: nearest_rank(&self.latencies, 99),
            status_2xx: self.statuses[0],
            status_3xx: self.statuses[1],
            status_4xx: self.statuses[2],
            status_5xx: self.statuses[3],
        }
    }
}

/// Collects samples into one-second buckets.
#[derive(Debug, Default)]
pub struct Metrics {
    seconds: Vec<Slot>,
    errors_by_code: BTreeMap<String, u32>,
    connect_us: Vec<u32>,
    tls_us: Vec<u32>,
}

impl Metrics {
    pub fn new() -> Self {
        Self::default()
    }

    fn slot(&mut self, at_ms: u64) -> &mut Slot {
        let second = (at_ms / 1000) as usize;
        if self.seconds.len() <= second {
            self.seconds.resize_with(second + 1, Slot::default);
        }
        &mut self.seconds[second]
    }

    /// Records `sample`, finished at `at_ms` from the start.
    pub fn record(&mut self, at_ms: u64, sample: Sample) {
        let slot = self.slot(at_ms);
        slot.requests += 1;
        if let Some(class @ 2..=5) = sample.status.map(|s| s / 100) {
            slot.statuses[usize::from(class) - 2] += 1;
        }
        if let Some(latency) = sample.latency_us {
            slot.latencies.push(latency);
        }
        if sample.error.is_some() {
            slot.errors += 1;
        }
        if sample.latency_us.is_some() {
            self.connect_us.push(sample.connect_us);
            self.tls_us.push(sample.tls_us);
        }
        if let Some(code) = sample.error {
            *self.errors_by_code.entry(code).or_default() += 1;
        }
    }

    /// Counts a send skipped at `at_ms` because no VU was free.
    pub fn dropped(&mut self, at_ms: u64) {
        self.slot(at_ms).dropped += 1;
    }

    /// Notes `vus` users busy at `at_ms`.
    pub fn active(&mut self, at_ms: u64, vus: u32) {
        let slot = self.slot(at_ms);
        slot.vus = slot.vus.max(vus);
    }

    /// The bucket of `second` as measured so far.
    pub fn bucket(&self, second: u32) -> LoadBucket {
        let mut slot = self
            .seconds
            .get(second as usize)
            .cloned()
            .unwrap_or_default();
        slot.bucket(u64::from(second) * 1000, 1000)
    }

    /// Totals and buckets of a test that ran `elapsed_ms`; more than [`MAX_POINTS`]
    /// seconds merge adjacent seconds, recomputing percentiles from their samples.
    pub fn finish(mut self, elapsed_ms: u64) -> LoadSummary {
        let n = self.seconds.len().max(elapsed_ms.div_ceil(1000) as usize);
        self.seconds.resize_with(n, Slot::default);
        let group = n.div_ceil(MAX_POINTS).max(1);
        let width_ms = group as u64 * 1000;

        let mut all = Slot::default();
        let mut buckets = Vec::with_capacity(n.div_ceil(group));
        for (i, chunk) in self.seconds.chunks(group).enumerate() {
            let mut merged = Slot::default();
            chunk.iter().for_each(|slot| merged.add(slot));
            buckets.push(merged.bucket(i as u64 * width_ms, width_ms));
            all.add(&merged);
        }
        all.latencies.sort_unstable();
        let totals = LoadTotals {
            requests: all.requests,
            errors: all.errors,
            dropped: all.dropped,
            error_rate: if all.requests == 0 {
                0.0
            } else {
                f64::from(all.errors) * 100.0 / f64::from(all.requests)
            },
            rps: if elapsed_ms == 0 {
                0.0
            } else {
                f64::from(all.requests) * 1000.0 / elapsed_ms as f64
            },
            min_us: all.latencies.first().copied().unwrap_or(0),
            p50_us: nearest_rank(&all.latencies, 50),
            p95_us: nearest_rank(&all.latencies, 95),
            p99_us: nearest_rank(&all.latencies, 99),
            max_us: all.latencies.last().copied().unwrap_or(0),
            ..LoadTotals::default()
        };

        let mut errors_by_code: Vec<ErrorCount> = self
            .errors_by_code
            .into_iter()
            .map(|(code, count)| ErrorCount { code, count })
            .collect();
        // Stable over code order: count descending, then code ascending.
        errors_by_code.sort_by_key(|e| std::cmp::Reverse(e.count));
        errors_by_code.truncate(MAX_ERROR_CODES);

        self.connect_us.sort_unstable();
        self.tls_us.sort_unstable();
        LoadSummary {
            totals,
            buckets,
            errors_by_code,
            connect_p50_us: nearest_rank(&self.connect_us, 50),
            tls_p50_us: nearest_rank(&self.tls_us, 50),
        }
    }
}

/// `thresholds` checked against `totals`, error rate (percent) first, then p95 (ms).
pub fn evaluate_thresholds(
    thresholds: &LoadThresholds,
    totals: &LoadTotals,
) -> Vec<ThresholdResult> {
    let error_rate = thresholds
        .max_error_rate_pct
        .map(|limit| (LoadThresholdKind::ErrorRate, limit, totals.error_rate));
    let p95 = thresholds.max_p95_ms.map(|limit| {
        let actual = f64::from(totals.p95_us) / 1000.0;
        (LoadThresholdKind::P95, limit as f64, actual)
    });
    [error_rate, p95]
        .into_iter()
        .flatten()
        .map(|(kind, limit, actual)| ThresholdResult {
            kind,
            limit,
            actual,
            passed: actual <= limit,
        })
        .collect()
}
