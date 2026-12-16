//! `load::spec_config` parsing of the typed setup and the M6A caps after it (AC-02.a–d);
//! the IPC side (AC-02.e, f) is in `sendrook-app` `m6b::`.

use sendrook_load::LoadEngine as _;
use sendrook_load::spec_config;
use sendrook_model::{LoadConfig, RunTarget};

use super::support::*;

#[test]
fn ac02_a_typed_setup_parses_to_config() {
    let got = spec_config(&spec("50", "200", "2m", "30s", None)).unwrap();
    assert_eq!(
        got,
        LoadConfig {
            vus: 50,
            rps: Some(200),
            duration_ms: 120_000,
            ramp_up_ms: 30_000,
            no_limits: false,
        }
    );
}

#[test]
fn ac02_b_empty_rps_zero_ramp_and_trimmed_text() {
    let got = spec_config(&spec("10", "", "30s", "0", None)).unwrap();
    assert_eq!((got.rps, got.ramp_up_ms), (None, 0));
    let got = spec_config(&spec("10", "", "30s", "0s", None)).unwrap();
    assert_eq!(got.ramp_up_ms, 0);
    let got = spec_config(&spec(" 50 ", " 200 ", " 2m ", " 30s ", None)).unwrap();
    assert_eq!(
        (got.vus, got.rps, got.duration_ms, got.ramp_up_ms),
        (50, Some(200), 120_000, 30_000)
    );
}

#[test]
fn ac02_c_unparsable_field_is_load_invalid_first_wins() {
    let cases = [
        (spec("abc", "200", "2m", "30s", None), "vus"),
        (spec("50", "x", "2m", "30s", None), "rps"),
        (spec("50", "200", "2x", "30s", None), "duration"),
        (spec("50", "200", "2m", "-1", None), "ramp_up"),
        (spec("abc", "x", "2x", "-1", None), "vus"),
        (spec("50", "x", "2x", "-1", None), "rps"),
        (spec("50", "200", "2x", "-1", None), "duration"),
    ];
    for (s, field) in cases {
        assert_err(&spec_config(&s), "load.invalid", &[("field", field)]);
    }
}

#[tokio::test]
async fn ac02_d_caps_after_parse_and_no_limits_never_set() {
    let ops = ops_fx().await;
    let target = RunTarget::Item(ops.ids.list_orders);
    let vus = spec_config(&spec("101", "", "30s", "0s", None)).unwrap();
    assert!(!vus.no_limits);
    assert_err(
        &ops.engine.load_plan(target, &options(vus)).await,
        "load.cap_exceeded",
        &[("field", "vus"), ("max", "100")],
    );
    let long = spec_config(&spec("10", "", "11m", "0s", None)).unwrap();
    assert!(!long.no_limits);
    assert_err(
        &ops.engine.load_plan(target, &options(long)).await,
        "load.cap_exceeded",
        &[("field", "duration"), ("max", "10m")],
    );
    assert_eq!(ops.server.count(), 0);
}
