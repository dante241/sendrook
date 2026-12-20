//! `pm.expect`: every assertion of the table passes and fails with a chai-style message.
//!
//! Clause map:
//! - AC-08.d: each assertion has a passing case and a failing case with a chai-style message
//!   (`expected 404 to equal 200`, `expected [ 1, 2 ] to include 3`); chain words are no-ops
//! - AC-08.e: `.not` flips the result and the message (`expected 1 to not equal 1`)
//! - AC-08 (text): a failing `pm.expect` outside `pm.test` is a script error

use crate::pm_support;

use pm_support::*;

/// (test name, assertion, message when it fails or `None` when it passes)
const CASES: &[(&str, &str, Option<&str>)] = &[
    ("equal ok", "pm.expect(200).to.equal(200)", None),
    ("eq ok", "pm.expect(200).to.eq(200)", None),
    ("equals ok", "pm.expect(200).to.equals(200)", None),
    (
        "equal fail",
        "pm.expect(404).to.equal(200)",
        Some("expected 404 to equal 200"),
    ),
    ("eql ok", "pm.expect({a: [1]}).to.eql({a: [1]})", None),
    (
        "eql fail",
        "pm.expect([1]).to.eql([2])",
        Some("expected [ 1 ] to deeply equal [ 2 ]"),
    ),
    ("a ok", r#"pm.expect("x").to.be.a("string")"#, None),
    ("an ok", r#"pm.expect({}).to.be.an("object")"#, None),
    (
        "a fail",
        r#"pm.expect(1).to.be.a("string")"#,
        Some("expected 1 to be a string"),
    ),
    ("include ok", "pm.expect([1, 2]).to.include(1)", None),
    (
        "contain ok",
        r#"pm.expect("hello").to.contain("ell")"#,
        None,
    ),
    ("includes ok", "pm.expect([1, 2]).includes(2)", None),
    ("contains ok", r#"pm.expect("hello").contains("lo")"#, None),
    (
        "include fail",
        "pm.expect([1, 2]).to.include(3)",
        Some("expected [ 1, 2 ] to include 3"),
    ),
    (
        "property ok",
        r#"pm.expect({a: 1}).to.have.property("a")"#,
        None,
    ),
    (
        "property value ok",
        r#"pm.expect({a: 1}).to.have.property("a", 1)"#,
        None,
    ),
    (
        "property fail",
        r#"pm.expect([1]).to.have.property("x")"#,
        Some("expected [ 1 ] to have property 'x'"),
    ),
    ("above ok", "pm.expect(5).to.be.above(3)", None),
    ("gt ok", "pm.expect(5).to.be.gt(3)", None),
    (
        "above fail",
        "pm.expect(1).to.be.above(3)",
        Some("expected 1 to be above 3"),
    ),
    ("below ok", "pm.expect(1).to.be.below(3)", None),
    ("lt ok", "pm.expect(1).to.be.lt(3)", None),
    (
        "below fail",
        "pm.expect(5).to.be.below(3)",
        Some("expected 5 to be below 3"),
    ),
    ("least ok", "pm.expect(3).to.be.at.least(3)", None),
    ("gte ok", "pm.expect(4).to.be.gte(3)", None),
    (
        "least fail",
        "pm.expect(2).to.be.at.least(3)",
        Some("expected 2 to be at least 3"),
    ),
    ("most ok", "pm.expect(3).to.be.at.most(3)", None),
    ("lte ok", "pm.expect(2).to.be.lte(3)", None),
    (
        "most fail",
        "pm.expect(4).to.be.at.most(3)",
        Some("expected 4 to be at most 3"),
    ),
    ("length ok", "pm.expect([1, 2]).to.have.lengthOf(2)", None),
    (
        "length fail",
        "pm.expect([1, 2]).to.have.lengthOf(3)",
        Some("expected [ 1, 2 ] to have a length of 3"),
    ),
    ("match ok", r#"pm.expect("abc").to.match(/b/)"#, None),
    (
        "match fail",
        r#"pm.expect("abc").to.match(/z/)"#,
        Some("expected 'abc' to match /z/"),
    ),
    ("oneOf ok", "pm.expect(2).to.be.oneOf([1, 2])", None),
    (
        "oneOf fail",
        "pm.expect(3).to.be.oneOf([1, 2])",
        Some("expected 3 to be one of [ 1, 2 ]"),
    ),
    ("ok ok", "pm.expect(1).to.be.ok", None),
    (
        "ok fail",
        "pm.expect(0).to.be.ok",
        Some("expected 0 to be truthy"),
    ),
    ("true ok", "pm.expect(true).to.be.true", None),
    (
        "true fail",
        "pm.expect(false).to.be.true",
        Some("expected false to be true"),
    ),
    ("false ok", "pm.expect(false).to.be.false", None),
    (
        "false fail",
        "pm.expect(true).to.be.false",
        Some("expected true to be false"),
    ),
    ("null ok", "pm.expect(null).to.be.null", None),
    (
        "null fail",
        "pm.expect(1).to.be.null",
        Some("expected 1 to be null"),
    ),
    ("undefined ok", "pm.expect(undefined).to.be.undefined", None),
    (
        "undefined fail",
        "pm.expect(1).to.be.undefined",
        Some("expected 1 to be undefined"),
    ),
    (
        "empty ok",
        r#"pm.expect([]).to.be.empty; pm.expect("").to.be.empty"#,
        None,
    ),
    (
        "empty fail",
        "pm.expect([1]).to.be.empty",
        Some("expected [ 1 ] to be empty"),
    ),
    ("exist ok", "pm.expect(1).to.exist", None),
    (
        "exist fail",
        "pm.expect(null).to.exist",
        Some("expected null to exist"),
    ),
    (
        "chain words ok",
        "pm.expect(1).to.be.been.is.that.which.and.has.have.with.at.of.same.equal(1)",
        None,
    ),
    ("not equal ok", "pm.expect(1).to.not.equal(2)", None),
    (
        "not equal fail",
        "pm.expect(1).to.not.equal(1)",
        Some("expected 1 to not equal 1"),
    ),
    (
        "not first fail",
        "pm.expect(2).not.to.equal(2)",
        Some("expected 2 to not equal 2"),
    ),
    (
        "not include ok",
        "pm.expect([1, 2]).to.not.include(3)",
        None,
    ),
    (
        "not include fail",
        "pm.expect([1, 2]).to.not.include(1)",
        Some("expected [ 1, 2 ] to not include 1"),
    ),
    (
        "not ok fail",
        "pm.expect(1).to.not.be.ok",
        Some("expected 1 to not be truthy"),
    ),
];

#[test]
fn ac08_d_e_every_assertion_passes_and_fails_with_its_message() {
    let code: String = CASES
        .iter()
        .map(|(name, assertion, _)| format!("pm.test({name:?}, () => {{ {assertion}; }});\n"))
        .collect();
    let outcome = run(&post(&code, response(200, "OK", &[], b"")));
    assert_eq!(outcome.error, None);
    let mut wrong = Vec::new();
    for (name, _, message) in CASES {
        let result = test(&outcome, name);
        let expected = (message.is_none(), message.map(str::to_owned));
        if (result.passed, result.error.clone()) != expected {
            wrong.push(format!(
                "{name}: got {:?}, want {expected:?}",
                (result.passed, &result.error)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_failing_expect_outside_a_test_is_a_script_error() {
    let outcome = run(&post(
        "pm.expect(1).to.equal(2);",
        response(200, "OK", &[], b""),
    ));
    let error = outcome.error.expect("script error");
    assert_eq!(error.code, "script.error");
    assert!(
        error.message.contains("expected 1 to equal 2"),
        "{}",
        error.message
    );
}
