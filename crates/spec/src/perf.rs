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

/// Lints `text`, asserting it takes under 1 s in `--release` once the embedded schemas
/// are compiled.
fn lint_within_a_second(text: &str) -> sendrook_model::SpecLint {
    lint(&spec_with("", ""));
    let start = Instant::now();
    let l = lint(text);
    let took = start.elapsed();
    if cfg!(debug_assertions) {
        eprintln!("lint time check skipped: debug build (took {took:?}; use --release)");
    } else {
        assert!(took < Duration::from_secs(1), "lint took {took:?}");
    }
    l
}

/// A 3.0 document with `paths` as the members of `paths` and `rest` after it.
fn spec_with(paths: &str, rest: &str) -> String {
    format!(
        r#"{{"openapi":"3.0.3","info":{{"title":"T","version":"1"}},"paths":{{{paths}}}{rest}}}"#
    )
}

#[test]
fn twenty_thousand_paths_lint_within_a_second() {
    // Pairs `/rN/{id}` and `/rN/{key}`: the second of each pair is ambiguous.
    let paths: Vec<String> = (0..10_000)
        .flat_map(|i| {
            [
                format!(r#""/r{i}/{{id}}":{{}}"#),
                format!(r#""/r{i}/{{key}}":{{}}"#),
            ]
        })
        .collect();
    let l = lint_within_a_second(&spec_with(&paths.join(","), ""));
    assert_eq!(l.paths, 20_000);
    let ambiguous = l.problems.iter().filter(|p| p.rule == "path-not-ambiguous");
    assert_eq!(ambiguous.count(), 10_000);
}

#[test]
fn twenty_thousand_schema_errors_lint_within_a_second() {
    // Every error sits under one long schema name, half of them one level deeper, so an
    // all-pairs ancestor check compares the long shared prefix 10^8 times.
    let props: Vec<String> = (0..10_000)
        .flat_map(|i| {
            [
                format!(r#""a{i}":{{"type":5}}"#),
                format!(r#""b{i}":{{"items":{{"type":5}}}}"#),
            ]
        })
        .collect();
    let name = "S".repeat(1000);
    let schemas = format!(
        r#","components":{{"schemas":{{"{name}":{{"properties":{{{}}}}}}}}}"#,
        props.join(",")
    );
    let get = format!(
        r##""/p":{{"get":{{"responses":{{"200":{{"description":"ok","content":{{"application/json":{{"schema":{{"$ref":"#/components/schemas/{name}"}}}}}}}}}}}}}}"##
    );
    let l = lint_within_a_second(&spec_with(&get, &schemas));
    assert_eq!(l.errors, 20_000);
}

#[test]
fn ten_thousand_rule_findings_and_schema_errors_lint_within_a_second() {
    // Ten thousand unused schemas, each with a schema error under it, and one used schema
    // with ten thousand bad properties. Every name shares one long prefix, so matching each
    // schema error against every rule finding compares that prefix 10^8 times.
    let name = "S".repeat(1000);
    let unused = (0..10_000).map(|i| format!(r#""{name}u{i}":{{"type":5}}"#));
    let props: Vec<String> = (0..10_000)
        .map(|i| format!(r#""a{i}":{{"type":5}}"#))
        .collect();
    let used = format!(r#""{name}":{{"properties":{{{}}}}}"#, props.join(","));
    let schemas: Vec<String> = unused.chain([used]).collect();
    let schemas = format!(r#","components":{{"schemas":{{{}}}}}"#, schemas.join(","));
    let get = format!(
        r##""/p":{{"get":{{"responses":{{"200":{{"description":"ok","content":{{"application/json":{{"schema":{{"$ref":"#/components/schemas/{name}"}}}}}}}}}}}}}}"##
    );
    let l = lint_within_a_second(&spec_with(&get, &schemas));
    let count = |rule: &str| l.problems.iter().filter(|p| p.rule == rule).count();
    assert_eq!(count("oas3-unused-component"), 10_000);
    // The errors under unused schemas stay hidden behind their rule finding.
    assert_eq!(count("oas3-schema"), 10_000);
    assert!(
        l.problems
            .iter()
            .filter(|p| p.rule == "oas3-schema")
            .all(|p| p.path[..3] == ["components", "schemas", name.as_str()])
    );
}
