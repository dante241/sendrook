//! The `pm` global: job data in; variable writes, tests, warnings and the edited request out.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use rquickjs::context::EvalOptions;
use rquickjs::{Ctx, Function, Object, Value};
use sendrook_model::{Diagnostic, KeyValue, TestResult, TestSource, Variables};

use crate::runtime::Clock;
use crate::{Host, ScriptJob, ScriptRequest, ScriptResponse, SendRequestSpec, VarScope, VarWrite};

const EXPECT: &str = include_str!("expect.js");
const PRELUDE: &str = include_str!("prelude.js");
/// Bytes of a response body a script sees.
const BODY_LIMIT: usize = 8 * 1024 * 1024;

/// What the scripts of one job recorded through `pm`.
pub(crate) struct Pm {
    started: Instant,
    owner: String,
    pub(crate) writes: Vec<VarWrite>,
    pub(crate) tests: Vec<TestResult>,
    pub(crate) warnings: Vec<Diagnostic>,
}

impl Pm {
    pub(crate) fn new(started: Instant) -> Self {
        Self {
            started,
            owner: String::new(),
            writes: Vec::new(),
            tests: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub(crate) fn set_owner(&mut self, owner: &str) {
        owner.clone_into(&mut self.owner);
    }

    fn body_truncated(&mut self, location: String) {
        self.warnings.push(
            Diagnostic::new(
                "script.body_truncated",
                format!(
                    "The script in {location} saw only the first {BODY_LIMIT} bytes of the response body"
                ),
            )
            .arg("location", location)
            .arg("limit", BODY_LIMIT.to_string()),
        );
    }
}

/// Defines `pm`; returns the function reading back the request.
///
/// `host` must stay valid while the context can run JS.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    job: &ScriptJob,
    pm: &Rc<RefCell<Pm>>,
    clock: &Rc<Clock>,
    host: *mut (dyn Host + 'static),
) -> rquickjs::Result<Function<'js>> {
    let data = Object::new(ctx.clone())?;
    data.set("phase", job.phase.event_name())?;
    let info = Object::new(ctx.clone())?;
    info.set("requestName", job.info.request_name.as_str())?;
    info.set("requestId", job.info.request_id.as_str())?;
    data.set("info", info)?;
    let vars = Object::new(ctx.clone())?;
    for (name, map) in [
        ("global", &job.vars.global),
        ("collection", &job.vars.collection),
        ("environment", &job.vars.environment),
        ("resolved", &job.vars.resolved),
        ("local", &job.vars.local),
    ] {
        vars.set(name, map_object(ctx, map)?)?;
    }
    data.set("vars", vars)?;
    data.set("request", request_object(ctx, &job.request)?)?;
    if let Some(response) = &job.response {
        let (object, cut) = response_object(ctx, response)?;
        if cut {
            let owner = job.scripts.first().map(|s| s.owner.clone());
            pm.borrow_mut().body_truncated(owner.unwrap_or_default());
        }
        data.set("response", object)?;
    }

    let native = Object::new(ctx.clone())?;
    let state = Rc::clone(pm);
    native.set(
        "now",
        Function::new(ctx.clone(), move || {
            state.borrow().started.elapsed().as_secs_f64() * 1e6
        })?,
    )?;
    let state = Rc::clone(pm);
    native.set(
        "write",
        Function::new(
            ctx.clone(),
            move |scope: String, key: String, value: Option<String>| {
                let scope = match scope.as_str() {
                    "environment" => VarScope::Environment,
                    "collection" => VarScope::Collection,
                    "global" => VarScope::Global,
                    _ => VarScope::Local,
                };
                state
                    .borrow_mut()
                    .writes
                    .push(VarWrite { scope, key, value });
            },
        )?,
    )?;
    let state = Rc::clone(pm);
    native.set(
        "test",
        Function::new(
            ctx.clone(),
            move |name: String, passed: bool, error: Option<String>, elapsed_us: f64| {
                let mut state = state.borrow_mut();
                let owner = state.owner.clone();
                state.tests.push(TestResult {
                    name,
                    passed,
                    error,
                    source: TestSource::Script,
                    owner,
                    // Float to integer `as` saturates; at least 1 µs so a run test shows time.
                    elapsed_us: elapsed_us.max(1.0) as u64,
                });
            },
        )?,
    )?;
    let state = Rc::clone(pm);
    let clock = Rc::clone(clock);
    native.set(
        "send",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>,
                  url: String,
                  method: String,
                  headers: Vec<Vec<String>>,
                  body: Option<String>|
                  -> rquickjs::Result<Object<'js>> {
                let spec = SendRequestSpec {
                    url,
                    method,
                    headers: headers
                        .into_iter()
                        .filter_map(|pair| {
                            let mut pair = pair.into_iter();
                            Some(KeyValue::new(pair.next()?, pair.next().unwrap_or_default()))
                        })
                        .collect(),
                    body_raw: body,
                };
                clock.pause();
                // SAFETY: `install`'s caller keeps `host` valid while JS runs, and nothing else
                // borrows it during this call.
                let reply = unsafe { (*host).send_request(spec) };
                clock.resume();
                let out = Object::new(ctx.clone())?;
                match reply {
                    Ok(response) => {
                        let (object, cut) = response_object(&ctx, &response)?;
                        if cut {
                            let mut state = state.borrow_mut();
                            let owner = state.owner.clone();
                            state.body_truncated(owner);
                        }
                        out.set("response", object)?;
                    }
                    Err(e) => {
                        let error = Object::new(ctx.clone())?;
                        error.set("code", e.code)?;
                        error.set("message", e.message)?;
                        out.set("error", error)?;
                    }
                }
                Ok(out)
            },
        )?,
    )?;

    let expect: Function = ctx.eval_with_options(EXPECT, options("sendrook-expect"))?;
    let expect: Value = expect.call(())?;
    let prelude: Function = ctx.eval_with_options(PRELUDE, options("sendrook-prelude"))?;
    prelude.call((native, data, expect))
}

/// The request after the scripts, through the function `install` returned.
pub(crate) fn read_request<'js>(
    read: &Function<'js>,
    original: &ScriptRequest,
) -> rquickjs::Result<ScriptRequest> {
    let request: Object = read.call(())?;
    let headers: Vec<Object> = request.get("headers")?;
    let headers = headers
        .into_iter()
        .map(|h| {
            let key: String = h.get("key")?;
            let value: String = h.get("value")?;
            let index: i64 = h.get("index")?;
            let original = usize::try_from(index)
                .ok()
                .and_then(|i| original.headers.get(i));
            Ok(match original {
                Some(header) => KeyValue {
                    key,
                    value,
                    ..header.clone()
                },
                None => KeyValue::new(key, value),
            })
        })
        .collect::<rquickjs::Result<_>>()?;
    Ok(ScriptRequest {
        url: request.get("url")?,
        method: request.get("method")?,
        headers,
        body_raw: request.get("body")?,
    })
}

fn options(file: &str) -> EvalOptions {
    let mut options = EvalOptions::default();
    options.filename = Some(file.to_owned());
    options
}

fn map_object<'js>(ctx: &Ctx<'js>, map: &Variables) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    for (key, value) in map {
        object.set(key.as_str(), value.as_str())?;
    }
    Ok(object)
}

fn request_object<'js>(ctx: &Ctx<'js>, request: &ScriptRequest) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    object.set("url", request.url.as_str())?;
    object.set("method", request.method.as_str())?;
    object.set("body", request.body_raw.as_deref())?;
    let headers = request
        .headers
        .iter()
        .map(|h| {
            let header = Object::new(ctx.clone())?;
            header.set("key", h.key.as_str())?;
            header.set("value", h.value.as_str())?;
            header.set("enabled", h.enabled)?;
            Ok(header)
        })
        .collect::<rquickjs::Result<Vec<_>>>()?;
    object.set("headers", headers)?;
    Ok(object)
}

/// The response as the prelude reads it, and whether its body was cut for the script.
fn response_object<'js>(
    ctx: &Ctx<'js>,
    response: &ScriptResponse,
) -> rquickjs::Result<(Object<'js>, bool)> {
    let cut = response.body.len() > BODY_LIMIT;
    let body = &response.body[..response.body.len().min(BODY_LIMIT)];
    let object = Object::new(ctx.clone())?;
    object.set("code", response.code)?;
    object.set("status", response.status.as_str())?;
    object.set("responseTime", response.response_time_ms as f64)?;
    let headers: Vec<Vec<&str>> = response
        .headers
        .iter()
        .map(|(k, v)| vec![k.as_str(), v.as_str()])
        .collect();
    object.set("headers", headers)?;
    object.set("body", String::from_utf8_lossy(body).as_ref())?;
    Ok((object, cut || response.truncated))
}
