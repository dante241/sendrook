//! The wasmtime sandbox that runs plugin exports.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Once, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use wasmtime::{
    Caller, Config, Engine, Extern, Linker, Memory, Module, ResourceLimiter, Store, StoreLimits,
    StoreLimitsBuilder, Trap, UpdateDeadline,
};

use crate::{Export, Limits, PluginError, wasm_features};

/// What a running plugin may ask of the host; each answer is a JSON document.
/// Time spent in `var_get`, `var_set` and `http` does not count toward the timeout.
pub trait Host {
    fn log(&mut self, line: &str);
    fn var_get(&mut self, input: &[u8]) -> Vec<u8>;
    fn var_set(&mut self, input: &[u8]) -> Vec<u8>;
    fn http(&mut self, input: &[u8]) -> Vec<u8>;
}

/// How often the epoch advances; a cancel or timeout shows within about two ticks.
const TICK: Duration = Duration::from_millis(10);
const MAX_WASM_STACK: usize = 512 * 1024;
const TABLE_ELEMENTS: usize = 10_000;

/// One wasmtime engine with its compiled modules.
pub struct Runtime {
    engine: Arc<Engine>,
    linker: Linker<State>,
    modules: Mutex<HashMap<String, Module>>,
    ticker: Once,
}

/// Why a call was stopped from the host side; read before the trap itself.
enum Stop {
    Cancelled,
    Timeout,
    Abi(String),
}

/// Store data of one call.
struct State {
    limiter: Limiter,
    /// The caller's host, lifetime erased (see SAFETY in `Runtime::call`).
    host: *mut (dyn Host + 'static),
    /// Wall time spent inside `var_get`/`var_set`/`http`.
    host_time: Duration,
    stop: Option<Stop>,
}

/// `StoreLimits` that remembers a refused memory growth.
struct Limiter {
    limits: StoreLimits,
    memory_exceeded: bool,
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let allowed = self.limits.memory_growing(current, desired, maximum);
        if !matches!(allowed, Ok(true)) {
            self.memory_exceeded = true;
        }
        allowed
    }

    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.limits.memory_grow_failed(error)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.limits.table_growing(current, desired, maximum)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.limits.table_grow_failed(error)
    }

    fn instances(&self) -> usize {
        self.limits.instances()
    }

    fn tables(&self) -> usize {
        self.limits.tables()
    }

    fn memories(&self) -> usize {
        self.limits.memories()
    }
}

impl Runtime {
    pub fn new() -> Result<Runtime, PluginError> {
        let mut config = Config::new();
        config.wasm_features(wasmtime::WasmFeatures::all(), false);
        for (name, _) in wasm_features().iter_names() {
            if let Some(flag) = wasmtime::WasmFeatures::from_name(name) {
                config.wasm_features(flag, true);
            }
        }
        // `GC_TYPES` is wasmparser's pseudo-feature for typed references; this build has no
        // `gc`, and plain reference types (funcref/externref) work without it.
        config.wasm_features(wasmtime::WasmFeatures::GC_TYPES, false);
        config.epoch_interruption(true);
        config.max_wasm_stack(MAX_WASM_STACK);
        let engine = Engine::new(&config).map_err(|e| PluginError::InvalidModule {
            reason: e.to_string(),
        })?;
        let linker = host_linker(&engine).map_err(|e| PluginError::InvalidModule {
            reason: e.to_string(),
        })?;
        Ok(Runtime {
            engine: Arc::new(engine),
            linker,
            modules: Mutex::new(HashMap::new()),
            ticker: Once::new(),
        })
    }

    /// Runs `export` of the module `wasm` (cached by `sha256`) with `input`.
    #[expect(clippy::too_many_arguments)]
    pub fn call(
        &self,
        sha256: &str,
        wasm: &[u8],
        export: Export,
        input: &[u8],
        host: &mut dyn Host,
        limits: &Limits,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<u8>, PluginError> {
        self.start_ticker();
        let module = self.module(sha256, wasm)?;
        // SAFETY: `host` and `cancelled` are only reached through the store below (its data and
        // its epoch callback), which is local to this call and dropped before it returns, so both
        // outlive every use.
        let host = unsafe {
            std::mem::transmute::<*mut (dyn Host + '_), *mut (dyn Host + 'static)>(host as *mut _)
        };
        let cancelled = unsafe {
            std::mem::transmute::<&(dyn Fn() -> bool + Sync), &'static (dyn Fn() -> bool + Sync)>(
                cancelled,
            )
        };
        let memory_bytes = usize::try_from(limits.memory_bytes).unwrap_or(usize::MAX);
        let state = State {
            limiter: Limiter {
                limits: StoreLimitsBuilder::new()
                    .memory_size(memory_bytes)
                    .memories(1)
                    .tables(1)
                    .instances(1)
                    .table_elements(TABLE_ELEMENTS)
                    .trap_on_grow_failure(true)
                    .build(),
                memory_exceeded: false,
            },
            host,
            host_time: Duration::ZERO,
            stop: None,
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limiter);
        let started = Instant::now();
        let timeout = Duration::from_millis(limits.timeout_ms);
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(move |mut hook| {
            let state = hook.data_mut();
            if cancelled() {
                state.stop = Some(Stop::Cancelled);
                return Ok(UpdateDeadline::Interrupt);
            }
            if started.elapsed().saturating_sub(state.host_time) >= timeout {
                state.stop = Some(Stop::Timeout);
                return Ok(UpdateDeadline::Interrupt);
            }
            Ok(UpdateDeadline::Continue(1))
        });
        let run = run_export(&self.linker, &mut store, &module, export, input);
        let state = store.data();
        let output = match run {
            Ok(output) => output,
            Err(error) => {
                return Err(match &state.stop {
                    Some(Stop::Cancelled) => PluginError::Cancelled,
                    Some(Stop::Timeout) => PluginError::Timeout {
                        ms: limits.timeout_ms,
                    },
                    _ if state.limiter.memory_exceeded => PluginError::Memory {
                        max: limits.memory_bytes,
                    },
                    Some(Stop::Abi(reason)) => PluginError::Abi {
                        reason: reason.clone(),
                    },
                    None => classify(error),
                });
            }
        };
        drop(store);
        check_output(export, &output)?;
        Ok(output)
    }

    /// Starts the epoch ticker once; it stops when the engine is dropped.
    fn start_ticker(&self) {
        self.ticker.call_once(|| {
            let engine: Weak<Engine> = Arc::downgrade(&self.engine);
            thread::spawn(move || {
                while let Some(engine) = engine.upgrade() {
                    engine.increment_epoch();
                    drop(engine);
                    thread::sleep(TICK);
                }
            });
        });
    }

    /// The compiled module for `sha256`, compiling `wasm` on first use.
    fn module(&self, sha256: &str, wasm: &[u8]) -> Result<Module, PluginError> {
        let mut modules = self.modules.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(module) = modules.get(sha256) {
            return Ok(module.clone());
        }
        let module = Module::new(&self.engine, wasm).map_err(|e| PluginError::InvalidModule {
            reason: e.to_string(),
        })?;
        modules.insert(sha256.to_owned(), module.clone());
        Ok(module)
    }
}

/// Error of a failed call that no flag explains.
enum Failure {
    /// Already a plugin error (missing export).
    Plugin(PluginError),
    Wasm(wasmtime::Error),
}

impl From<wasmtime::Error> for Failure {
    fn from(error: wasmtime::Error) -> Self {
        Self::Wasm(error)
    }
}

fn classify(failure: Failure) -> PluginError {
    match failure {
        Failure::Plugin(error) => error,
        Failure::Wasm(error) => PluginError::Trap {
            reason: match error.downcast_ref::<Trap>() {
                Some(trap) => trap.to_string(),
                None => error.to_string(),
            },
        },
    }
}

/// Instantiates `module`, passes `input` through `sr_alloc` and reads the output of `export`.
fn run_export(
    linker: &Linker<State>,
    store: &mut Store<State>,
    module: &Module,
    export: Export,
    input: &[u8],
) -> Result<Vec<u8>, Failure> {
    let instance = linker.instantiate(&mut *store, module)?;
    let missing = |name: &str| {
        Failure::Plugin(PluginError::ExportMissing {
            export: name.to_owned(),
        })
    };
    let memory = instance
        .get_memory(&mut *store, "memory")
        .ok_or_else(|| missing("memory"))?;
    let alloc = instance
        .get_typed_func::<i32, i32>(&mut *store, "sr_alloc")
        .map_err(|_| missing("sr_alloc"))?;
    let entry = instance
        .get_typed_func::<(i32, i32), i64>(&mut *store, export.name())
        .map_err(|_| missing(export.name()))?;
    let len = abi_len(input.len()).map_err(abi)?;
    let ptr = alloc.call(&mut *store, len)?;
    write(&memory, &mut *store, ptr, input).map_err(abi)?;
    let packed = entry.call(&mut *store, (ptr, len))?;
    read(&memory, &*store, packed).map_err(abi)
}

fn abi(reason: &str) -> Failure {
    Failure::Plugin(PluginError::Abi {
        reason: reason.to_owned(),
    })
}

fn abi_len(len: usize) -> Result<i32, &'static str> {
    i32::try_from(len).map_err(|_| "data too large")
}

/// Splits a packed `(ptr << 32) | len`.
fn unpack(packed: i64) -> (usize, usize) {
    let packed = packed as u64;
    ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize)
}

fn pack(ptr: i32, len: usize) -> i64 {
    (((ptr as u32 as u64) << 32) | len as u64) as i64
}

/// The bytes at the packed `(ptr, len)` of `memory`.
fn read(
    memory: &Memory,
    store: impl wasmtime::AsContext,
    packed: i64,
) -> Result<Vec<u8>, &'static str> {
    let (ptr, len) = unpack(packed);
    let end = ptr.checked_add(len).ok_or("pointer out of bounds")?;
    memory
        .data(&store)
        .get(ptr..end)
        .map(<[u8]>::to_vec)
        .ok_or("pointer out of bounds")
}

fn write(
    memory: &Memory,
    mut store: impl wasmtime::AsContextMut,
    ptr: i32,
    bytes: &[u8],
) -> Result<(), &'static str> {
    memory
        .write(&mut store, ptr as u32 as usize, bytes)
        .map_err(|_| "allocation out of bounds")
}

/// The four `sendrook.*` imports.
fn host_linker(engine: &Engine) -> wasmtime::Result<Linker<State>> {
    let mut linker = Linker::new(engine);
    linker.func_wrap(
        "sendrook",
        "log",
        |mut caller: Caller<'_, State>, ptr: i32, len: i32| -> wasmtime::Result<()> {
            let line = guest_bytes(&mut caller, ptr, len)?;
            host(&mut caller).log(&String::from_utf8_lossy(&line));
            Ok(())
        },
    )?;
    linker.func_wrap(
        "sendrook",
        "var_get",
        |caller: Caller<'_, State>, ptr: i32, len: i32| {
            answer(caller, ptr, len, |h, i| h.var_get(i))
        },
    )?;
    linker.func_wrap(
        "sendrook",
        "var_set",
        |caller: Caller<'_, State>, ptr: i32, len: i32| {
            answer(caller, ptr, len, |h, i| h.var_set(i))
        },
    )?;
    linker.func_wrap(
        "sendrook",
        "http",
        |caller: Caller<'_, State>, ptr: i32, len: i32| answer(caller, ptr, len, |h, i| h.http(i)),
    )?;
    Ok(linker)
}

fn host<'a>(caller: &'a mut Caller<'_, State>) -> &'a mut dyn Host {
    // SAFETY: `State::host` points at the `&mut dyn Host` of the running `Runtime::call`, which
    // outlives its store; the store is only driven from that call, so this is the only borrow.
    unsafe { &mut *caller.data().host }
}

/// Marks the call as an ABI failure and returns the error that unwinds the guest.
fn abi_stop(caller: &mut Caller<'_, State>, reason: &str) -> wasmtime::Error {
    caller.data_mut().stop = Some(Stop::Abi(reason.to_owned()));
    wasmtime::Error::msg(reason.to_owned())
}

fn guest_memory(caller: &mut Caller<'_, State>) -> wasmtime::Result<Memory> {
    match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => Ok(memory),
        _ => Err(abi_stop(caller, "no memory export")),
    }
}

/// The guest bytes at `[ptr, ptr + len)`.
fn guest_bytes(caller: &mut Caller<'_, State>, ptr: i32, len: i32) -> wasmtime::Result<Vec<u8>> {
    let memory = guest_memory(caller)?;
    match read(&memory, &*caller, pack(ptr, len as u32 as usize)) {
        Ok(bytes) => Ok(bytes),
        Err(reason) => Err(abi_stop(caller, reason)),
    }
}

/// Reads the request, asks the host (timed apart), then hands the answer back
/// through the guest's `sr_alloc` as a packed `(ptr, len)`.
fn answer(
    mut caller: Caller<'_, State>,
    ptr: i32,
    len: i32,
    ask: impl FnOnce(&mut dyn Host, &[u8]) -> Vec<u8>,
) -> wasmtime::Result<i64> {
    let request = guest_bytes(&mut caller, ptr, len)?;
    let asked = Instant::now();
    let reply = ask(host(&mut caller), &request);
    caller.data_mut().host_time += asked.elapsed();
    let reply_len = match abi_len(reply.len()) {
        Ok(len) => len,
        Err(reason) => return Err(abi_stop(&mut caller, reason)),
    };
    let alloc = match caller.get_export("sr_alloc").and_then(Extern::into_func) {
        Some(func) => func.typed::<i32, i32>(&caller)?,
        None => return Err(abi_stop(&mut caller, "no sr_alloc export")),
    };
    let at = alloc.call(&mut caller, reply_len)?;
    let memory = guest_memory(&mut caller)?;
    if let Err(reason) = write(&memory, &mut caller, at, &reply) {
        return Err(abi_stop(&mut caller, reason));
    }
    Ok(pack(at, reply.len()))
}

/// Checks the output against ABI v1: a JSON object, `error` with a string `message`
/// becomes `Failed`, and the known keys of `export` must have their types.
fn check_output(export: Export, output: &[u8]) -> Result<(), PluginError> {
    let bad = |reason: &str| PluginError::Abi {
        reason: reason.to_owned(),
    };
    let value: Value = serde_json::from_slice(output).map_err(|_| bad("output is not JSON"))?;
    let object = value
        .as_object()
        .ok_or_else(|| bad("output is not a JSON object"))?;
    if let Some(error) = object.get("error") {
        return match error.get("message").and_then(Value::as_str) {
            Some(message) => Err(PluginError::Failed {
                message: message.to_owned(),
            }),
            None => Err(bad("error.message is not a string")),
        };
    }
    match export {
        Export::Auth => {
            for key in ["headers", "query"] {
                if object.get(key).is_some_and(|pairs| !is_pairs(pairs)) {
                    return Err(bad(&format!("{key} is not a list of [name, value]")));
                }
            }
        }
        Export::Function => {
            if object.get("value").is_some_and(|v| !v.is_string()) {
                return Err(bad("value is not a string"));
            }
        }
        Export::ImportDetect => {
            if object
                .get("score")
                .is_some_and(|s| !s.as_u64().is_some_and(|s| s <= 100))
            {
                return Err(bad("score is not a whole number from 0 to 100"));
            }
        }
        Export::ImportParse => {}
    }
    Ok(())
}

/// `[[str, str], …]`.
fn is_pairs(value: &Value) -> bool {
    value.as_array().is_some_and(|pairs| {
        pairs.iter().all(|pair| {
            pair.as_array()
                .is_some_and(|p| p.len() == 2 && p.iter().all(Value::is_string))
        })
    })
}

#[cfg(test)]
mod tests;
