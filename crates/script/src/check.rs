//! Syntax check of a test script without running it.

use std::time::{Duration, Instant};

use rquickjs::{Context, Ctx, Exception, FromJs, Runtime, Value, qjs};

use crate::{Limits, ScriptError};

/// Longest script [`check`] accepts, in bytes.
pub const CHECK_LIMIT: usize = 65_536;

const OWNER: &str = "check";

/// File name compile errors carry in their stack (`at <input>:4:1`).
const FILE: &std::ffi::CStr = c"<input>";

/// Longest a check may keep the runtime busy; compiling never calls the interrupt
/// handler, so this only stops code that would somehow run.
const DEADLINE: Duration = Duration::from_secs(1);

/// Compiles `code` as a function body in a fresh context, the same wrapper the script
/// runtime runs, without evaluating anything; a syntax error or a script over
/// [`CHECK_LIMIT`] is a `script.error` of owner `check`.
pub fn check(code: &str) -> Result<(), ScriptError> {
    if code.len() > CHECK_LIMIT {
        return Err(error(None, "too large".to_owned()));
    }
    let setup_failed = |e: rquickjs::Error| error(None, e.to_string());
    let runtime = Runtime::new().map_err(setup_failed)?;
    runtime.set_memory_limit(Limits::default().memory_bytes);
    let started = Instant::now();
    runtime.set_interrupt_handler(Some(Box::new(move || started.elapsed() >= DEADLINE)));
    let context = Context::full(&runtime).map_err(setup_failed)?;
    // The body starts on line 1 of the wrapper, so error lines are lines of `code`.
    let source = std::ffi::CString::new(format!("(function () {{{code}\n}})();"))
        .map_err(|_| error(None, "the script holds a NUL character".to_owned()))?;
    context.with(|ctx| {
        if !compile_only(&ctx, &source) {
            return Ok(());
        }
        let exception = Exception::from_js(&ctx, ctx.catch()).ok();
        let line = exception
            .as_ref()
            .and_then(Exception::stack)
            .and_then(|stack| body_line(&stack, code));
        let message = exception
            .and_then(|e| e.message())
            .unwrap_or_else(|| "syntax error".to_owned());
        Err(error(line, message))
    })
}

/// Compiles `source` as global code and drops the compiled function unrun; `true`
/// when compiling threw (the exception is pending on `ctx`).
fn compile_only(ctx: &Ctx<'_>, source: &std::ffi::CStr) -> bool {
    let flags = (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32;
    let len = source.count_bytes();
    // SAFETY: `ctx` is a live context, `source` and `FILE` are NUL-terminated and outlive
    // the call, and the returned value is owned and freed once by `Value`'s drop.
    let compiled = unsafe {
        let raw = qjs::JS_Eval(
            ctx.as_raw().as_ptr(),
            source.as_ptr(),
            len as _,
            FILE.as_ptr(),
            flags,
        );
        Value::from_raw(ctx.clone(), raw)
    };
    compiled.is_exception()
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
    let line = digits.parse::<u32>().ok()?;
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
