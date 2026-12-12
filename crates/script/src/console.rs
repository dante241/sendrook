//! `console.*` capture: one line per call, at most 500 lines of 4 KiB per job.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use rquickjs::function::Rest;
use rquickjs::{Ctx, Function, Object, Value};
use sendrook_model::{ConsoleLevel, ConsoleScriptLog, Diagnostic};

const MAX_LINES: usize = 500;
const MAX_LINE_BYTES: usize = 4096;

/// Log lines of one job and the script currently running.
pub(crate) struct Console {
    started: Instant,
    owner: String,
    logs: Vec<ConsoleScriptLog>,
    /// Owner of the script whose line went over the cap first.
    dropped_in: Option<String>,
}

impl Console {
    pub(crate) fn new(started: Instant) -> Self {
        Self {
            started,
            owner: String::new(),
            logs: Vec::new(),
            dropped_in: None,
        }
    }

    pub(crate) fn set_owner(&mut self, owner: &str) {
        owner.clone_into(&mut self.owner);
    }

    fn push(&mut self, level: ConsoleLevel, mut text: String) {
        if self.logs.len() >= MAX_LINES {
            if self.dropped_in.is_none() {
                self.dropped_in = Some(self.owner.clone());
            }
            return;
        }
        if text.len() > MAX_LINE_BYTES {
            let mut end = MAX_LINE_BYTES;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
        }
        let elapsed_us = u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.logs.push(ConsoleScriptLog {
            level,
            text,
            elapsed_us,
        });
    }

    /// The lines kept and, when some were dropped, a `script.logs_truncated` warning.
    pub(crate) fn finish(&mut self) -> (Vec<ConsoleScriptLog>, Option<Diagnostic>) {
        let warning = self.dropped_in.take().map(|location| {
            Diagnostic::new(
                "script.logs_truncated",
                format!(
                    "Console output of the script in {location} was cut after {MAX_LINES} lines"
                ),
            )
            .arg("location", location)
            .arg("limit", MAX_LINES.to_string())
        });
        (std::mem::take(&mut self.logs), warning)
    }
}

/// Defines the global `console` with `log`, `info`, `warn` and `error` writing to `console`.
pub(crate) fn install<'js>(ctx: &Ctx<'js>, console: &Rc<RefCell<Console>>) -> rquickjs::Result<()> {
    let object = Object::new(ctx.clone())?;
    for (name, level) in [
        ("log", ConsoleLevel::Log),
        ("info", ConsoleLevel::Info),
        ("warn", ConsoleLevel::Warn),
        ("error", ConsoleLevel::Error),
    ] {
        let console = Rc::clone(console);
        let write = Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> rquickjs::Result<()> {
                let text = line(&ctx, args.0)?;
                console.borrow_mut().push(level, text);
                Ok(())
            },
        )?;
        object.set(name, write)?;
    }
    ctx.globals().set("console", object)
}

/// Arguments joined by a space: strings as is, other values as JSON, `String(v)` when JSON fails.
fn line<'js>(ctx: &Ctx<'js>, args: Vec<Value<'js>>) -> rquickjs::Result<String> {
    let mut parts = Vec::with_capacity(args.len());
    for value in args {
        let part = if let Some(text) = value.as_string() {
            text.to_string()?
        } else {
            match ctx.json_stringify(value.clone()) {
                Ok(Some(json)) => json.to_string()?,
                Ok(None) => to_string(ctx, value)?,
                Err(rquickjs::Error::Exception) => {
                    ctx.catch();
                    to_string(ctx, value)?
                }
                Err(e) => return Err(e),
            }
        };
        parts.push(part);
    }
    Ok(parts.join(" "))
}

/// `String(value)`.
fn to_string<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<String> {
    let string: Function = ctx.globals().get("String")?;
    string.call((value,))
}
