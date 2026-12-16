//! Unit tests of the script syntax check.

use std::time::{Duration, Instant};

use super::{CHECK_LIMIT, check};

#[test]
fn ac18_a_valid_script_is_ok() {
    assert_eq!(
        check("pm.test('ok', () => pm.expect(1).to.eql(1));"),
        Ok(())
    );
}

#[test]
fn ac18_a_syntax_error_is_script_error_on_line_one() {
    let err = check("pm.test(").expect_err("syntax error");
    assert_eq!(err.code, "script.error");
    assert_eq!(err.owner, "check");
    assert_eq!(err.line, Some(1));
}

#[test]
fn ac18_b_throw_is_not_run() {
    assert_eq!(check("throw new Error('x')"), Ok(()));
}

#[test]
fn ac18_b_endless_loop_is_not_run() {
    let started = Instant::now();
    assert_eq!(check("while(true){}"), Ok(()));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn ac18_c_script_over_limit_is_error() {
    let code = format!("//{}", "a".repeat(65_537 - 2));
    assert_eq!(code.len(), 65_537);
    let err = check(&code).expect_err("too large");
    assert_eq!(err.code, "script.error");
    assert_eq!(err.owner, "check");
    assert_eq!(err.line, None);
}

#[test]
fn ac18_c_script_at_limit_is_ok() {
    let code = format!("//{}", "a".repeat(CHECK_LIMIT - 2));
    assert_eq!(code.len(), CHECK_LIMIT);
    assert_eq!(check(&code), Ok(()));
}

#[test]
fn ac18_a_error_on_a_later_line_reports_that_line() {
    let err =
        check("const a = 1;\nconst b = 2;\nconst c = ;\nconst d = 4;").expect_err("syntax error");
    assert_eq!(err.line, Some(3), "{err:?}");
}

#[test]
fn ac18_b_code_escaping_the_function_body_is_not_run() {
    // Joined into a wrapper, this closes the function early and throws at top level.
    assert_eq!(check("}); throw new Error('ran'); (function(){"), Ok(()));
    assert_eq!(check("}); globalThis.ran = 42; (function(){"), Ok(()));
}

#[test]
fn ac18_b_endless_loop_escaping_the_function_body_is_not_run() {
    let started = Instant::now();
    assert_eq!(check("}); for(;;){} (function(){"), Ok(()));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}
