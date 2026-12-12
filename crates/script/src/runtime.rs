//! One job: a fresh QuickJS runtime and context, each script wrapped in its own function, stopped
//! by an interrupt handler at the deadline or on cancel.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{Context, Ctx, Exception, FromJs, Persistent, Runtime, Value};

use crate::console::{self, Console};
use crate::pm::{self, Pm};
use crate::{Host, Limits, Phase, ScriptError, ScriptJob, ScriptOutcome, ScriptRequest};

/// File name of every script in stack traces, so lines can be read back.
const FILE: &str = "sendrook-script";

/// Runs every script of `job` in a fresh runtime and context; the first failure stops the job.
pub fn run(
    job: &ScriptJob,
    host: &mut dyn Host,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> ScriptOutcome {
    let started = Instant::now();
    let console = Rc::new(RefCell::new(Console::new(started)));
    let pm = Rc::new(RefCell::new(Pm::new(started, limits.memory_bytes)));
    let (request, error) = match run_scripts(job, host, limits, cancelled, &console, &pm) {
        Ok(request) => (request, None),
        Err(error) => (None, Some(error)),
    };
    let (logs, logs_cut) = console.borrow_mut().finish();
    let mut pm = pm.borrow_mut();
    let mut warnings = std::mem::take(&mut pm.warnings);
    warnings.extend(logs_cut);
    ScriptOutcome {
        request,
        writes: std::mem::take(&mut pm.writes),
        tests: std::mem::take(&mut pm.tests),
        logs,
        error,
        warnings,
    }
}

/// Time spent running JS, the only time the deadline counts: stopped while the host sends a
/// request, which has its own timeout.
pub(crate) struct Clock {
    limit: Duration,
    spent: Cell<Duration>,
    since: Cell<Option<Instant>>,
}

impl Clock {
    fn new(limit: Duration) -> Self {
        Self {
            limit,
            spent: Cell::new(Duration::ZERO),
            since: Cell::new(None),
        }
    }

    pub(crate) fn resume(&self) {
        self.since.set(Some(Instant::now()));
    }

    pub(crate) fn pause(&self) {
        if let Some(since) = self.since.take() {
            self.spent.set(self.spent.get() + since.elapsed());
        }
    }

    fn expired(&self) -> bool {
        let running = self.since.get().map_or(Duration::ZERO, |s| s.elapsed());
        self.spent.get() + running >= self.limit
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

/// Runs the scripts; the edited request comes back in the pre-request phase.
fn run_scripts(
    job: &ScriptJob,
    host: &mut dyn Host,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    console: &Rc<RefCell<Console>>,
    pm: &Rc<RefCell<Pm>>,
) -> Result<Option<ScriptRequest>, ScriptError> {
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
    let clock = Rc::new(Clock::new(Duration::from_millis(limits.timeout_ms)));
    // SAFETY: the interrupt handler and the `pm` functions live in `runtime`, which is local to
    // this call and dropped before it returns, so `cancelled` and `host` outlive every use.
    let cancelled =
        unsafe { std::mem::transmute::<&dyn Fn() -> bool, &'static dyn Fn() -> bool>(cancelled) };
    let host = unsafe {
        std::mem::transmute::<*mut (dyn Host + '_), *mut (dyn Host + 'static)>(host as *mut _)
    };
    let reason = Rc::clone(&stop);
    let deadline = Rc::clone(&clock);
    let full = Rc::clone(&pm.borrow().full);
    let over = Rc::clone(&full);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let code = if cancelled() {
            "script.cancelled"
        } else if deadline.expired() {
            "script.timeout"
        } else {
            // A script that caught the over-cap error stops here as `script.memory`.
            return over.get();
        };
        reason.set(Some(code));
        true
    })));
    let context = Context::full(&runtime).map_err(setup_failed)?;
    let read = context
        .with(|ctx| {
            console::install(&ctx, console)?;
            let read = pm::install(&ctx, job, pm, &clock, host)?;
            Ok(Persistent::save(&ctx, read))
        })
        .map_err(setup_failed)?;

    clock.resume();
    for script in &job.scripts {
        console.borrow_mut().set_owner(&script.owner);
        pm.borrow_mut().set_owner(&script.owner);
        let thrown = context
            .with(|ctx| eval(&ctx, &script.code))
            .err()
            .or_else(|| drain_jobs(&runtime).err());
        if stop.get().is_none() && full.get() {
            return Err(ScriptError {
                code: "script.memory",
                owner: script.owner.clone(),
                line: None,
                message: format!(
                    "Script recorded more than {} tests and variable writes or more than {} MiB of them",
                    pm::RECORD_LIMIT,
                    limits.memory_bytes / (1024 * 1024)
                ),
            });
        }
        if let Some(thrown) = thrown {
            return Err(stopped(&script.owner, limits, stop.get(), thrown));
        }
    }
    if job.phase != Phase::PreRequest {
        return Ok(None);
    }
    context
        .with(|ctx| pm::read_request(&read.restore(&ctx)?, &job.request))
        .map(Some)
        .map_err(setup_failed)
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
