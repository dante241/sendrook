//! Syntax check of a test script without running it.

use rquickjs::{Context, Exception, FromJs, Function, Runtime};

use crate::{Limits, ScriptError};

/// Longest script [`check`] accepts, in bytes.
pub const CHECK_LIMIT: usize = 65_536;

const OWNER: &str = "check";

/// Lines the `Function` constructor puts before the body (`(function anonymous(` and `) {`).
const HEADER_LINES: u32 = 2;

/// Compiles `code` as a function body in a fresh context without calling it; a
/// syntax error or a script over [`CHECK_LIMIT`] is a `script.error` of owner `check`.
pub fn check(code: &str) -> Result<(), ScriptError> {
    if code.len() > CHECK_LIMIT {
        return Err(error(None, "too large".to_owned()));
    }
    let setup_failed = |e: rquickjs::Error| error(None, e.to_string());
    let runtime = Runtime::new().map_err(setup_failed)?;
    runtime.set_memory_limit(Limits::default().memory_bytes);
    let context = Context::full(&runtime).map_err(setup_failed)?;
    context.with(|ctx| {
        let constructor: Function = ctx.globals().get("Function").map_err(setup_failed)?;
        // `Function(code)` only compiles; the returned function is never called.
        match constructor.call::<_, Function>((code,)) {
            Ok(_) => Ok(()),
            Err(rquickjs::Error::Exception) => {
                let exception = Exception::from_js(&ctx, ctx.catch()).ok();
                let line = exception
                    .as_ref()
                    .and_then(Exception::stack)
                    .and_then(|stack| body_line(&stack, code));
                let message = exception
                    .and_then(|e| e.message())
                    .unwrap_or_else(|| "syntax error".to_owned());
                Err(error(line, message))
            }
            Err(e) => Err(setup_failed(e)),
        }
    })
}

/// The line of `code` a compile error's stack (`at <input>:4:1`) points at; an error
/// past the end of the body (an unclosed call) belongs to its last line.
fn body_line(stack: &str, code: &str) -> Option<u32> {
    let marker = "<input>:";
    let start = stack.find(marker)? + marker.len();
    let digits: String = stack[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let line = digits.parse::<u32>().ok()?.saturating_sub(HEADER_LINES);
    let last = u32::try_from(code.lines().count())
        .unwrap_or(u32::MAX)
        .max(1);
    Some(line.clamp(1, last))
}

fn error(line: Option<u32>, message: String) -> ScriptError {
    ScriptError {
        code: "script.error",
        owner: OWNER.to_owned(),
        line,
        message,
    }
}

#[cfg(test)]
mod tests;
