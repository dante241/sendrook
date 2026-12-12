//! One job: a fresh QuickJS runtime and context, each script wrapped in its own function, stopped
//! by an interrupt handler at the deadline or on cancel.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{Context, Ctx, Exception, FromJs, Runtime, Value};

use crate::console::{self, Console};
use crate::{Host, Limits, ScriptError, ScriptJob, ScriptOutcome};

/// File name of every script in stack traces, so lines can be read back.
const FILE: &str = "sendrook-script";

/// Runs every script of `job` in a fresh runtime and context; the first failure stops the job.
pub fn run(
    job: &ScriptJob,
    _host: &mut dyn Host,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> ScriptOutcome {
    let console = Rc::new(RefCell::new(Console::new(Instant::now())));
    let error = run_scripts(job, limits, cancelled, &console).err();
    let (logs, warning) = console.borrow_mut().finish();
    ScriptOutcome {
        logs,
        error,
        warnings: warning.into_iter().collect(),
        ..ScriptOutcome::default()
    }
}

/// What a script threw.
struct Thrown {
    message: String,
    line: Option<u32>,
    out_of_memory: bool,
}

impl Thrown {
    fn from_error(error: rquickjs::Error) -> Self {
        Self {
            out_of_memory: matches!(error, rquickjs::Error::Allocation),
            message: error.to_string(),
            line: None,
        }
    }
}

fn run_scripts(
    job: &ScriptJob,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    console: &Rc<RefCell<Console>>,
) -> Result<(), ScriptError> {
    let first_owner = job.scripts.first().map_or("", |s| s.owner.as_str());
    let setup_failed = |e: rquickjs::Error| ScriptError {
        code: "script.error",
        owner: first_owner.to_owned(),
        line: None,
        message: e.to_string(),
    };
    let runtime = Runtime::new().map_err(setup_failed)?;
    runtime.set_memory_limit(limits.memory_bytes);
    let stop: Rc<Cell<Option<&'static str>>> = Rc::new(Cell::new(None));
    let deadline = Instant::now() + Duration::from_millis(limits.timeout_ms);
    // SAFETY: the handler lives in `runtime`, which is local to this call and dropped before it
    // returns, so `cancelled` outlives every call of the handler.
    let cancelled =
        unsafe { std::mem::transmute::<&dyn Fn() -> bool, &'static dyn Fn() -> bool>(cancelled) };
    let reason = Rc::clone(&stop);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let code = if cancelled() {
            "script.cancelled"
        } else if Instant::now() >= deadline {
            "script.timeout"
        } else {
            return false;
        };
        reason.set(Some(code));
        true
    })));
    let context = Context::full(&runtime).map_err(setup_failed)?;
    context
        .with(|ctx| console::install(&ctx, console))
        .map_err(setup_failed)?;

    for script in &job.scripts {
        console.borrow_mut().set_owner(&script.owner);
        let thrown = context
            .with(|ctx| eval(&ctx, &script.code))
            .err()
            .or_else(|| drain_jobs(&runtime).err());
        if let Some(thrown) = thrown {
            return Err(stopped(&script.owner, limits, stop.get(), thrown));
        }
    }
    Ok(())
}

/// Runs `code` as the body of its own function.
fn eval(ctx: &Ctx<'_>, code: &str) -> Result<(), Thrown> {
    let mut options = EvalOptions::default();
    options.strict = false;
    options.filename = Some(FILE.to_owned());
    match ctx.eval_with_options::<(), _>(format!("(function () {{{code}\n}})();"), options) {
        Ok(()) => Ok(()),
        Err(rquickjs::Error::Exception) => Err(describe(ctx, ctx.catch())),
        Err(e) => Err(Thrown::from_error(e)),
    }
}

/// Runs queued promise jobs until none is left.
fn drain_jobs(runtime: &Runtime) -> Result<(), Thrown> {
    loop {
        match runtime.execute_pending_job() {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(e) => return Err(e.0.with(|ctx| describe(&ctx, ctx.catch()))),
        }
    }
}

/// `String(value)` and the script line of a thrown value.
fn describe<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> Thrown {
    let exception = Exception::from_js(ctx, value.clone()).ok();
    let out_of_memory = exception
        .as_ref()
        .and_then(Exception::message)
        .is_some_and(|m| m == "out of memory");
    let line = exception
        .as_ref()
        .and_then(Exception::stack)
        .and_then(|stack| script_line(&stack));
    let message = if out_of_memory {
        "out of memory".to_owned()
    } else {
        ctx.globals()
            .get::<_, rquickjs::Function>("String")
            .and_then(|string| string.call::<_, String>((value,)))
            .unwrap_or_else(|_| {
                ctx.catch();
                "uncaught exception".to_owned()
            })
    };
    Thrown {
        message,
        line,
        out_of_memory,
    }
}

/// The line of the innermost script frame of `stack` (`... (sendrook-script:2:7)`).
fn script_line(stack: &str) -> Option<u32> {
    let marker = format!("{FILE}:");
    let start = stack.find(&marker)? + marker.len();
    let digits: String = stack[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn stopped(
    owner: &str,
    limits: &Limits,
    stop: Option<&'static str>,
    thrown: Thrown,
) -> ScriptError {
    let (code, line, message) = match stop {
        Some("script.cancelled") => ("script.cancelled", None, "Script cancelled".to_owned()),
        Some(_) => (
            "script.timeout",
            None,
            format!("Script ran longer than {} ms", limits.timeout_ms),
        ),
        None if thrown.out_of_memory => (
            "script.memory",
            None,
            format!(
                "Script used more than {} MiB",
                limits.memory_bytes / (1024 * 1024)
            ),
        ),
        None => ("script.error", thrown.line, thrown.message),
    };
    ScriptError {
        code,
        owner: owner.to_owned(),
        line,
        message,
    }
}
