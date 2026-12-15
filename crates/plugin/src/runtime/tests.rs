//! `Runtime::call` against inline ABI v1 modules with a fake `Host` (AC-12..AC-15, crate side).
//! Timing tests call the module once first so compilation is not measured (D31).

use std::thread;
use std::time::{Duration, Instant};

use super::{Host, Runtime};
use crate::{Export, Limits, PluginError};

/// Records what the plugin asked; `http` sleeps `http_delay` before answering.
#[derive(Default)]
struct FakeHost {
    logs: Vec<String>,
    var_get: Vec<String>,
    var_set: Vec<String>,
    http: Vec<String>,
    http_delay: Duration,
}

const VAR_GET_ANSWER: &str = r#"{"ok":"secret-1"}"#;
const VAR_SET_ANSWER: &str = r#"{"ok":null}"#;
const HTTP_ANSWER: &str = r#"{"ok":{"status":200,"truncated":false,"headers":[],"body":"slow"}}"#;

impl Host for FakeHost {
    fn log(&mut self, line: &str) {
        self.logs.push(line.to_owned());
    }
    fn var_get(&mut self, input: &[u8]) -> Vec<u8> {
        self.var_get
            .push(String::from_utf8_lossy(input).into_owned());
        VAR_GET_ANSWER.as_bytes().to_vec()
    }
    fn var_set(&mut self, input: &[u8]) -> Vec<u8> {
        self.var_set
            .push(String::from_utf8_lossy(input).into_owned());
        VAR_SET_ANSWER.as_bytes().to_vec()
    }
    fn http(&mut self, input: &[u8]) -> Vec<u8> {
        self.http.push(String::from_utf8_lossy(input).into_owned());
        thread::sleep(self.http_delay);
        HTTP_ANSWER.as_bytes().to_vec()
    }
}

const AUTH_INPUT: &str = r#"{"auth_type":"token","fields":{"user":"u"},"method":"GET","url":"https://example.test/","headers":[]}"#;

fn never() -> bool {
    false
}

fn always() -> bool {
    true
}

fn limits(timeout_ms: u64) -> Limits {
    Limits {
        timeout_ms,
        ..Limits::default()
    }
}

/// `text` as WAT string content.
fn escape(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', r#"\""#)
}

/// A NUL-terminated data segment holding `text` at `addr`.
fn data(addr: u32, text: &str) -> String {
    format!("(data (i32.const {addr}) \"{}\\00\")\n", escape(text))
}

/// An ABI v1 module with `pages` initial pages, the four `sendrook` imports, the
/// `memory`/`sr_alloc` exports and helpers `$pack`, `$strlen`, `$str` (packed
/// NUL-terminated string) and `$log_answer` (logs a packed import answer); `body`
/// adds data segments and the exports under test.
fn module(pages: u32, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "sendrook" "log" (func $log (param i32 i32)))
  (import "sendrook" "var_get" (func $var_get (param i32 i32) (result i64)))
  (import "sendrook" "var_set" (func $var_set (param i32 i32) (result i64)))
  (import "sendrook" "http" (func $http (param i32 i32) (result i64)))
  (memory (export "memory") {pages})
  (global $heap (mut i32) (i32.const 32768))
  (func (export "sr_alloc") (param $len i32) (result i32)
    (local $ptr i32) (local $end i32) (local $have i32)
    (local.set $ptr (global.get $heap))
    (local.set $end (i32.add (local.get $ptr) (local.get $len)))
    (local.set $have (i32.mul (memory.size) (i32.const 65536)))
    (if (i32.gt_u (local.get $end) (local.get $have))
      (then
        (drop (memory.grow
          (i32.shr_u
            (i32.add (i32.sub (local.get $end) (local.get $have)) (i32.const 65535))
            (i32.const 16))))))
    (global.set $heap (local.get $end))
    (local.get $ptr))
  (func $pack (param $ptr i32) (param $len i32) (result i64)
    (i64.or
      (i64.shl (i64.extend_i32_u (local.get $ptr)) (i64.const 32))
      (i64.extend_i32_u (local.get $len))))
  (func $strlen (param $p i32) (result i32)
    (local $n i32)
    (block $done
      (loop $next
        (br_if $done (i32.eqz (i32.load8_u (i32.add (local.get $p) (local.get $n)))))
        (local.set $n (i32.add (local.get $n) (i32.const 1)))
        (br $next)))
    (local.get $n))
  (func $str (param $p i32) (result i64)
    (call $pack (local.get $p) (call $strlen (local.get $p))))
  (func $log_answer (param $v i64)
    (call $log
      (i32.wrap_i64 (i64.shr_u (local.get $v) (i64.const 32)))
      (i32.wrap_i64 (local.get $v))))
  {body})"#
    ))
    .unwrap()
}

/// A module whose `export` returns `output` verbatim.
fn const_module(export: &str, output: &str) -> Vec<u8> {
    module(
        1,
        &format!(
            "{}(func (export \"{export}\") (param i32 i32) (result i64) (call $str (i32.const 1024)))",
            data(1024, output)
        ),
    )
}

/// `auth_const`: logs its input verbatim, returns a constant header and query.
const AUTH_CONST_OUTPUT: &str = r#"{"headers":[["X-Const","c-1"]],"query":[["sig","s-1"]]}"#;
fn auth_const() -> Vec<u8> {
    module(
        1,
        &format!(
            "{}(func (export \"sr_auth\") (param $ptr i32) (param $len i32) (result i64)
               (call $log (local.get $ptr) (local.get $len))
               (call $str (i32.const 1024)))",
            data(1024, AUTH_CONST_OUTPUT)
        ),
    )
}

/// `loop`: spins forever.
fn loop_module() -> Vec<u8> {
    module(
        1,
        r#"(func (export "sr_auth") (param i32 i32) (result i64)
             (loop $spin (br $spin))
             (i64.const 0))"#,
    )
}

/// `grow`: starts with `pages` pages, grows by 2000 pages (128 MiB), then answers.
fn grow_module(pages: u32) -> Vec<u8> {
    module(
        pages,
        &format!(
            "{}(func (export \"sr_auth\") (param i32 i32) (result i64)
               (drop (memory.grow (i32.const 2000)))
               (call $str (i32.const 1024)))",
            data(1024, r#"{"headers":[]}"#)
        ),
    )
}

type Outcome = Result<Vec<u8>, PluginError>;

#[expect(clippy::too_many_arguments)]
fn call_with(
    runtime: &Runtime,
    sha: &str,
    wasm: &[u8],
    export: Export,
    input: &str,
    host: &mut FakeHost,
    limits: &Limits,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Outcome {
    runtime.call(sha, wasm, export, input.as_bytes(), host, limits, cancelled)
}

/// Runs `export` of `wasm` once on a new runtime, fresh host, default limits.
fn run(wasm: &[u8], export: Export, input: &str) -> (Outcome, FakeHost) {
    let runtime = Runtime::new().unwrap();
    let mut host = FakeHost::default();
    let out = call_with(
        &runtime,
        "sha-under-test",
        wasm,
        export,
        input,
        &mut host,
        &Limits::default(),
        &never,
    );
    (out, host)
}

fn assert_code(out: &Outcome, code: &str, what: &str) {
    match out {
        Err(e) => assert_eq!(e.code(), code, "{what}: {e:?}"),
        Ok(bytes) => panic!(
            "{what}: expected {code}, got Ok({})",
            String::from_utf8_lossy(bytes)
        ),
    }
}

#[test]
fn ac12_a_auth_const_returns_its_output_bytes_and_logs_the_input() {
    let (out, host) = run(&auth_const(), Export::Auth, AUTH_INPUT);
    assert_eq!(out.unwrap(), AUTH_CONST_OUTPUT.as_bytes());
    assert_eq!(host.logs, [AUTH_INPUT]);
}

#[test]
fn ac12_a_var_imports_pass_the_request_and_return_the_host_answer() {
    let set = r#"{"key":"demo.token","value":"t-1"}"#;
    let get = r#"{"key":"api_secret"}"#;
    let output = r#"{"headers":[["X-Vars","done"]]}"#;
    let wasm = module(
        1,
        &format!(
            "{}{}{}(func (export \"sr_auth\") (param i32 i32) (result i64)
               (call $log_answer (call $var_set (i32.const 1024) (call $strlen (i32.const 1024))))
               (call $log_answer (call $var_get (i32.const 4096) (call $strlen (i32.const 4096))))
               (call $str (i32.const 8192)))",
            data(1024, set),
            data(4096, get),
            data(8192, output)
        ),
    );
    let (out, host) = run(&wasm, Export::Auth, AUTH_INPUT);
    assert_eq!(out.unwrap(), output.as_bytes());
    assert_eq!(host.var_set, [set]);
    assert_eq!(host.var_get, [get]);
    assert_eq!(host.logs, [VAR_SET_ANSWER, VAR_GET_ANSWER]);
}

#[test]
fn ac12_a_function_and_import_exports_return_their_output() {
    let cases = [
        ("sr_function", Export::Function, r#"{"value":"Ada"}"#),
        ("sr_import_detect", Export::ImportDetect, r#"{"score":80}"#),
    ];
    for (name, export, output) in cases {
        let (out, _) = run(&const_module(name, output), export, "{}");
        assert_eq!(out.unwrap(), output.as_bytes(), "{name}");
    }
}

#[test]
fn ac12_a_every_call_runs_a_fresh_instance() {
    // The global counts calls on one instance; a reused instance answers an error.
    let wasm = module(
        1,
        &format!(
            "{}{}(global $calls (mut i32) (i32.const 0))
             (func (export \"sr_auth\") (param i32 i32) (result i64)
               (global.set $calls (i32.add (global.get $calls) (i32.const 1)))
               (if (result i64) (i32.gt_u (global.get $calls) (i32.const 1))
                 (then (call $str (i32.const 2048)))
                 (else (call $str (i32.const 1024)))))",
            data(1024, r#"{"headers":[]}"#),
            data(2048, r#"{"error":{"message":"reused"}}"#)
        ),
    );
    let runtime = Runtime::new().unwrap();
    for _ in 0..2 {
        let mut host = FakeHost::default();
        let out = call_with(
            &runtime,
            "fresh",
            &wasm,
            Export::Auth,
            AUTH_INPUT,
            &mut host,
            &Limits::default(),
            &never,
        );
        assert_eq!(out.unwrap(), br#"{"headers":[]}"#);
    }
}

#[test]
fn ac12_a_modules_are_cached_by_sha256() {
    let runtime = Runtime::new().unwrap();
    let mut host = FakeHost::default();
    let first = call_with(
        &runtime,
        "same-sha",
        &auth_const(),
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &Limits::default(),
        &never,
    );
    assert_eq!(first.unwrap(), AUTH_CONST_OUTPUT.as_bytes());
    // Same sha, other bytes: the cached module runs.
    let other = const_module("sr_auth", r#"{"headers":[["X-Other","o"]]}"#);
    let second = call_with(
        &runtime,
        "same-sha",
        &other,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &Limits::default(),
        &never,
    );
    assert_eq!(second.unwrap(), AUTH_CONST_OUTPUT.as_bytes());
}

#[test]
fn ac12_b_fail_returns_failed_with_the_plugin_message() {
    let wasm = const_module("sr_auth", r#"{"error":{"message":"bad creds"}}"#);
    let (out, _) = run(&wasm, Export::Auth, AUTH_INPUT);
    assert!(
        matches!(&out, Err(PluginError::Failed { message }) if message == "bad creds"),
        "{out:?}"
    );
    assert_code(&out, "plugin.failed", "fail");
}

#[test]
fn ac12_b_trap_returns_trap() {
    let wasm = module(
        1,
        r#"(func (export "sr_auth") (param i32 i32) (result i64) (unreachable))"#,
    );
    let (out, _) = run(&wasm, Export::Auth, AUTH_INPUT);
    assert!(matches!(out, Err(PluginError::Trap { .. })), "{out:?}");
    assert_code(&out, "plugin.trap", "trap");
}

#[test]
fn ac12_b_bad_ptr_returns_abi() {
    // ptr 0x7fff0000, len 64: far outside the one-page memory.
    let wasm = module(
        1,
        r#"(func (export "sr_auth") (param i32 i32) (result i64) (i64.const 0x7fff000000000040))"#,
    );
    let (out, _) = run(&wasm, Export::Auth, AUTH_INPUT);
    assert!(matches!(out, Err(PluginError::Abi { .. })), "{out:?}");
    assert_code(&out, "plugin.abi", "bad_ptr");
}

#[test]
fn ac12_d_output_that_is_not_json_returns_abi() {
    let (out, _) = run(
        &const_module("sr_auth", "not json"),
        Export::Auth,
        AUTH_INPUT,
    );
    assert!(matches!(out, Err(PluginError::Abi { .. })), "{out:?}");
    assert_code(&out, "plugin.abi", "bad_json");
}

#[test]
fn ac12_d_empty_or_non_object_output_returns_abi() {
    for output in ["", "[1]", "\"x\""] {
        let (out, _) = run(&const_module("sr_auth", output), Export::Auth, AUTH_INPUT);
        assert_code(&out, "plugin.abi", output);
    }
}

#[test]
fn ac12_d_known_keys_of_the_wrong_type_return_abi() {
    let cases = [
        ("sr_auth", Export::Auth, r#"{"headers":[["X",1]]}"#),
        ("sr_auth", Export::Auth, r#"{"error":{}}"#),
        ("sr_function", Export::Function, r#"{"value":1}"#),
        ("sr_import_detect", Export::ImportDetect, r#"{"score":101}"#),
        ("sr_import_detect", Export::ImportDetect, r#"{"score":-1}"#),
        ("sr_import_detect", Export::ImportDetect, r#"{"score":5.5}"#),
    ];
    for (name, export, output) in cases {
        let (out, _) = run(&const_module(name, output), export, "{}");
        assert_code(&out, "plugin.abi", output);
    }
}

#[test]
fn ac13_a_loop_times_out_at_the_limit() {
    let wasm = loop_module();
    let runtime = Runtime::new().unwrap();
    let mut host = FakeHost::default();
    // Warm-up: compiles and caches the module (D31).
    let warm = call_with(
        &runtime,
        "loop",
        &wasm,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &limits(200),
        &always,
    );
    assert!(matches!(warm, Err(PluginError::Cancelled)), "{warm:?}");
    let start = Instant::now();
    let out = call_with(
        &runtime,
        "loop",
        &wasm,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &limits(200),
        &never,
    );
    let took = start.elapsed();
    assert!(
        matches!(out, Err(PluginError::Timeout { ms: 200 })),
        "{out:?}"
    );
    assert_code(&out, "plugin.timeout", "loop");
    assert!(
        took >= Duration::from_millis(200) && took <= Duration::from_secs(2),
        "took {took:?}"
    );
}

#[test]
fn ac13_b_time_spent_in_host_http_does_not_count() {
    let request = r#"{"method":"GET","url":"http://127.0.0.1:9/slow","headers":[]}"#;
    let output = r#"{"headers":[["X-Http","done"]]}"#;
    let wasm = module(
        1,
        &format!(
            "{}{}(func (export \"sr_auth\") (param i32 i32) (result i64)
               (call $log_answer (call $http (i32.const 1024) (call $strlen (i32.const 1024))))
               (call $str (i32.const 8192)))",
            data(1024, request),
            data(8192, output)
        ),
    );
    let runtime = Runtime::new().unwrap();
    let mut host = FakeHost {
        http_delay: Duration::from_millis(400),
        ..FakeHost::default()
    };
    let out = call_with(
        &runtime,
        "auth-http",
        &wasm,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &limits(200),
        &never,
    );
    assert_eq!(out.unwrap(), output.as_bytes());
    assert_eq!(host.http, [request]);
    assert_eq!(host.logs, [HTTP_ANSWER]);
}

#[test]
fn ac13_c_default_limits_are_5_s_and_64_mib() {
    let limits = Limits::default();
    assert_eq!(limits.timeout_ms, 5000);
    assert_eq!(limits.memory_bytes, 67_108_864);
}

#[test]
fn ac14_a_growing_past_the_limit_returns_memory() {
    let (out, _) = run(&grow_module(1), Export::Auth, AUTH_INPUT);
    assert!(
        matches!(out, Err(PluginError::Memory { max: 67_108_864 })),
        "{out:?}"
    );
    assert_code(&out, "plugin.memory", "grow");
}

#[test]
fn ac14_a_the_limit_follows_memory_bytes() {
    let runtime = Runtime::new().unwrap();
    let mut host = FakeHost::default();
    let small = Limits {
        memory_bytes: 1_048_576,
        ..Limits::default()
    };
    let out = call_with(
        &runtime,
        "grow",
        &grow_module(1),
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &small,
        &never,
    );
    assert!(
        matches!(out, Err(PluginError::Memory { max: 1_048_576 })),
        "{out:?}"
    );
}

#[test]
fn ac14_b_an_initial_memory_past_the_limit_returns_memory() {
    let (out, _) = run(&grow_module(2000), Export::Auth, AUTH_INPUT);
    assert!(
        matches!(out, Err(PluginError::Memory { max: 67_108_864 })),
        "{out:?}"
    );
}

#[test]
fn ac15_b_cancelling_stops_a_running_plugin() {
    let runtime = Runtime::new().unwrap();
    let wasm = loop_module();
    let mut host = FakeHost::default();
    // Warm-up: compiles and caches the module (D31).
    let warm = call_with(
        &runtime,
        "loop",
        &wasm,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &limits(5000),
        &always,
    );
    assert!(matches!(warm, Err(PluginError::Cancelled)), "{warm:?}");
    let start = Instant::now();
    let cancel_after_50ms = move || start.elapsed() >= Duration::from_millis(50);
    let out = call_with(
        &runtime,
        "loop",
        &wasm,
        Export::Auth,
        AUTH_INPUT,
        &mut host,
        &limits(5000),
        &cancel_after_50ms,
    );
    let took = start.elapsed();
    assert!(matches!(out, Err(PluginError::Cancelled)), "{out:?}");
    assert_code(&out, "plugin.cancelled", "loop");
    assert!(took <= Duration::from_secs(1), "took {took:?}");
}
