// Contract quoted from M9A-CONTEXT.md:
// AC-12.a: "`lint(big_spec(1600))` < 500 ms ở `--release`; `paths 1600`, `operations 3200`"
// Hợp đồng chung › crate `sendrook-spec`: "`perf.rs`: ở debug — `cfg!(debug_assertions)` —
// chỉ kiểm `paths 1600`/`operations 3200` rồi `eprintln!` dòng bỏ qua thời gian ...; ở
// `--release` kiểm thêm < 500 ms; không `#[ignore]`"
// "`pub fn big_spec(paths: usize) -> String`", "`pub fn lint(text: &str) -> SpecLint`"

use std::time::{Duration, Instant};

use crate::fixture::big_spec;
use crate::lint;

#[test]
fn big_spec_lints_within_budget() {
    let text = big_spec(1600);
    let start = Instant::now();
    let l = lint(&text);
    let took = start.elapsed();
    assert_eq!((l.paths, l.operations), (1600, 3200));
    if cfg!(debug_assertions) {
        eprintln!("lint time check skipped: debug build (took {took:?}; use --release)");
    } else {
        assert!(took < Duration::from_millis(500), "lint took {took:?}");
    }
}
