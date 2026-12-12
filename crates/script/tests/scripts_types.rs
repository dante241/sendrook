//! Script runtime contract types: default limits (5 s, 64 MiB).

use sendrook_script::Limits;

#[test]
fn ac05_f_default_limits_are_five_seconds_and_64_mib() {
    assert_eq!(
        Limits::default(),
        Limits {
            timeout_ms: 5000,
            memory_bytes: 64 * 1024 * 1024,
        }
    );
}
