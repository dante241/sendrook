//! Parsing a saved load test spec (`LoadSpec`) into a `LoadConfig` with `load::spec_config`.
//!
//! Clause map:
//! - AC-02.a: the example spec parses to its config
//! - AC-02.b: empty `rps` = unset, `ramp_up` accepts zero, surrounding blanks ignored
//! - AC-02.c: text that does not parse → `load.invalid {field}`, first field in order wins
//! - AC-02.d: a parsed spec over the caps → `load_plan` `load.cap_exceeded`; never `no_limits`

use std::collections::BTreeMap;

use sendrook_engine::EngineError;
use sendrook_load::LoadEngine as _;
use sendrook_load::spec_config;
use sendrook_model::{LoadConfig, LoadSpec, RunTarget};

use crate::support::load::*;

fn spec(vus: &str, rps: &str, duration: &str, ramp_up: &str) -> LoadSpec {
    LoadSpec {
        vus: vus.into(),
        rps: rps.into(),
        duration: duration.into(),
        ramp_up: ramp_up.into(),
        environment: None,
    }
}

fn parsed(s: &LoadSpec) -> LoadConfig {
    let c = spec_config(s).unwrap_or_else(|e| panic!("spec_config({s:?}) = {e:?}"));
    assert!(!c.no_limits, "no_limits from {s:?}");
    c
}

fn code_args(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_owned(), e.args())
}

fn want(code: &str, pairs: &[(&str, &str)]) -> (String, BTreeMap<String, String>) {
    let args = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()));
    (code.to_owned(), args.collect())
}

fn invalid_field(s: &LoadSpec) -> String {
    match spec_config(s) {
        Err(e) => {
            assert_eq!(e.code(), "load.invalid", "{s:?}: {e:?}");
            e.args().get("field").cloned().unwrap_or_default()
        }
        Ok(c) => panic!("spec_config({s:?}) = Ok({c:?}), want load.invalid"),
    }
}

#[test]
fn ac02_a_example_spec_parses_to_its_config() {
    assert_eq!(
        parsed(&spec("50", "200", "2m", "30s")),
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
fn ac02_b_empty_rps_is_unset() {
    assert_eq!(parsed(&spec("5", "", "10s", "0")).rps, None);
}

#[test]
fn ac02_b_ramp_up_accepts_zero() {
    assert_eq!(parsed(&spec("5", "", "10s", "0")).ramp_up_ms, 0);
    assert_eq!(parsed(&spec("5", "", "10s", "0s")).ramp_up_ms, 0);
}

#[test]
fn ac02_b_surrounding_blanks_are_ignored() {
    assert_eq!(
        parsed(&spec(" 50 ", " 200 ", " 2m ", " 30s ")),
        parsed(&spec("50", "200", "2m", "30s"))
    );
    assert_eq!(parsed(&spec("5", "  ", "10s", "0")).rps, None);
}

#[test]
fn ac02_c_unparsed_text_names_its_field() {
    assert_eq!(invalid_field(&spec("abc", "", "10s", "0")), "vus");
    assert_eq!(invalid_field(&spec("5", "x", "10s", "0")), "rps");
    assert_eq!(invalid_field(&spec("5", "", "2x", "0")), "duration");
    assert_eq!(invalid_field(&spec("5", "", "10s", "-1")), "ramp_up");
}

#[test]
fn ac02_c_first_bad_field_in_order_wins() {
    assert_eq!(invalid_field(&spec("abc", "x", "2x", "-1")), "vus");
    assert_eq!(invalid_field(&spec("5", "x", "2x", "-1")), "rps");
    assert_eq!(invalid_field(&spec("5", "", "2x", "-1")), "duration");
    assert_eq!(invalid_field(&spec("5", "200", "10s", "-1")), "ramp_up");
}

#[tokio::test]
async fn ac02_d_parsed_spec_over_the_caps_is_refused_by_load_plan() {
    let l = load_api().await;
    let refused = async |s: LoadSpec| {
        let options = with_config(parsed(&s));
        let e = l
            .engine
            .load_plan(RunTarget::Item(l.id("Ok")), &options)
            .await
            .expect_err("plan passed");
        code_args(&e)
    };
    assert_eq!(
        refused(spec("101", "", "10s", "0")).await,
        want("load.cap_exceeded", &[("field", "vus"), ("max", "100")])
    );
    assert_eq!(
        refused(spec("5", "", "11m", "0")).await,
        want(
            "load.cap_exceeded",
            &[("field", "duration"), ("max", "10m")]
        )
    );
}

#[tokio::test]
async fn ac02_d_spec_within_the_caps_plans() {
    let l = load_api().await;
    let options = with_config(parsed(&spec("50", "200", "2m", "30s")));
    l.engine
        .load_plan(RunTarget::Item(l.id("Ok")), &options)
        .await
        .expect("plan within the caps");
}
