//! AC-09.a–e: broken, looping and external `$ref`s reported at their `$ref` key, wherever
//! they are; a percent-encoded `$ref` to an existing path is fine.

use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};

use super::support::*;

const LIMIT_TYPE: &str = "            type: integer\n";

/// `PETS_V1` with the schema of `limit` (line 21) replaced by `$ref: <reference>`.
fn limit_ref(reference: &str) -> String {
    PETS_V1.replacen(LIMIT_TYPE, &format!("            $ref: '{reference}'\n"), 1)
}

fn of<'a>(lint: &'a SpecLint, rule: &str) -> Vec<&'a SpecProblem> {
    lint.problems.iter().filter(|p| p.rule == rule).collect()
}

const LIMIT_SCHEMA: [&str; 6] = ["paths", "/pets", "get", "parameters", "0", "schema"];

#[test]
fn ac09_a_missing_target_is_ref_unresolved_at_the_ref_key() {
    let lint = sendrook_spec::lint(&limit_ref("#/components/schemas/Nope"));
    let got = of(&lint, "ref-unresolved");
    assert_eq!(got.len(), 1, "{lint:#?}");
    let p = got[0];
    assert_eq!(
        (p.code.as_str(), p.severity, p.line),
        ("spec.ref_missing", SpecSeverity::Error, 21)
    );
    assert_eq!(p.path, LIMIT_SCHEMA);
    assert_eq!(p.args, args(&[("ref", "#/components/schemas/Nope")]));
}

#[test]
fn ac09_b_loop_is_one_ref_cycle_per_ref_node() {
    let text = format!(
        "{PETS_V1}components:\n  schemas:\n    A:\n      $ref: '#/components/schemas/B'\n    B:\n      $ref: '#/components/schemas/A'\n"
    );
    let lint = sendrook_spec::lint(&text);
    let got = of(&lint, "ref-cycle");
    let seen: Vec<(u32, &str, SpecSeverity, Option<&str>)> = got
        .iter()
        .map(|p| {
            (
                p.line,
                p.code.as_str(),
                p.severity,
                p.args.get("ref").map(String::as_str),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                56,
                "spec.ref_cycle",
                SpecSeverity::Error,
                Some("#/components/schemas/B")
            ),
            (
                58,
                "spec.ref_cycle",
                SpecSeverity::Error,
                Some("#/components/schemas/A")
            ),
        ],
        "{lint:#?}"
    );
}

#[test]
fn ac09_c_external_ref_is_a_warning_and_not_read() {
    let lint = sendrook_spec::lint(&limit_ref("./common.yaml#/X"));
    let got = of(&lint, "ref-external");
    assert_eq!(got.len(), 1, "{lint:#?}");
    let p = got[0];
    assert_eq!(
        (p.code.as_str(), p.severity, p.line),
        ("spec.ref_external", SpecSeverity::Warning, 21)
    );
    assert_eq!(p.args, args(&[("ref", "./common.yaml#/X")]));
    assert!(of(&lint, "ref-unresolved").is_empty());
}

#[test]
fn ac09_d_broken_ref_in_an_unused_component_is_reported() {
    let text = format!(
        "{PETS_V1}components:\n  schemas:\n    Unused:\n      properties:\n        x:\n          $ref: '#/components/schemas/Nope'\n"
    );
    let lint = sendrook_spec::lint(&text);
    let got = of(&lint, "ref-unresolved");
    assert_eq!(got.len(), 1, "{lint:#?}");
    assert_eq!(got[0].line, 58);
    assert_eq!(
        got[0].path,
        ["components", "schemas", "Unused", "properties", "x"]
    );
}

#[test]
fn ac09_e_percent_encoded_ref_to_an_existing_path_is_fine() {
    let text = format!("{PETS_V1}  /pets2:\n    $ref: '#/paths/~1pets~1%7Bid%7D'\n");
    let lint = sendrook_spec::lint(&text);
    let refs: Vec<_> = lint
        .problems
        .iter()
        .filter(|p| p.rule.starts_with("ref-"))
        .collect();
    assert!(refs.is_empty(), "{refs:#?}");
}
