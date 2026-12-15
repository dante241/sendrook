;; Fixture `auth_http`: sends __COUNT__ GET requests to __URL__ through the host, logging each answer.
(module
  (import "sendrook" "log" (func $log (param i32 i32)))
  (import "sendrook" "http" (func $http (param i32 i32) (result i64)))
  (@custom "sendrook-plugin" "{\"schema\":\"sendrook.plugin/1\",\"abi\":1,\"id\":\"auth-http\",\"name\":\"HTTP Probe\",\"version\":\"1.0.0\",\"provides\":{\"auth\":[{\"type\":\"http\",\"label\":\"HTTP Probe\"}]},\"permissions\":{\"network\":{\"hosts\":__HOSTS__},\"variables\":{\"prefix\":\"probe\"},\"secrets\":{\"reason\":\"Reads the API secret\"}}}")
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 32768))
  ;; Bump allocator: never frees, grows the memory when the heap runs past it.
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
  ;; (ptr << 32) | len, both unsigned.
  (func $pack (param $ptr i32) (param $len i32) (result i64)
    (i64.or
      (i64.shl (i64.extend_i32_u (local.get $ptr)) (i64.const 32))
      (i64.extend_i32_u (local.get $len))))
  ;; Length of the NUL-terminated string at $p.
  (func $strlen (param $p i32) (result i32)
    (local $n i32)
    (block $done
      (loop $next
        (br_if $done (i32.eqz (i32.load8_u (i32.add (local.get $p) (local.get $n)))))
        (local.set $n (i32.add (local.get $n) (i32.const 1)))
        (br $next)))
    (local.get $n))
  ;; The NUL-terminated string at $p as a packed (ptr, len).
  (func $str (param $p i32) (result i64)
    (call $pack (local.get $p) (call $strlen (local.get $p))))
  ;; Logs the answer a host import returned as a packed (ptr, len).
  (func $log_answer (param $v i64)
    (call $log
      (i32.wrap_i64 (i64.shr_u (local.get $v) (i64.const 32)))
      (i32.wrap_i64 (local.get $v))))
  (data (i32.const 1024) "{\"method\":\"GET\",\"url\":\"__URL__\",\"headers\":[]}\00")
  (data (i32.const 8192) "{\"headers\":[[\"X-Http\",\"done\"]]}\00")
  (func (export "sr_auth") (param $ptr i32) (param $len i32) (result i64)
    (local $i i32)
    (block $done
      (loop $next
        (br_if $done (i32.ge_u (local.get $i) (i32.const __COUNT__)))
        (call $log_answer (call $http (i32.const 1024) (call $strlen (i32.const 1024))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $next)))
    (call $str (i32.const 8192)))
)
