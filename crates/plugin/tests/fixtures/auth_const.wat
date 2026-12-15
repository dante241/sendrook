;; Fixture `auth_const`: logs its input verbatim, adds a constant header and query.
(module
  (import "sendrook" "log" (func $log (param i32 i32)))
  (@custom "sendrook-plugin" "{\"schema\":\"sendrook.plugin/1\",\"abi\":1,\"id\":\"auth-const\",\"name\":\"Const Auth\",\"version\":\"1.0.0\",\"description\":\"Adds a constant header.\",\"provides\":{\"auth\":[{\"type\":\"token\",\"label\":\"Const Token\",\"fields\":[{\"key\":\"user\",\"label\":\"User\"},{\"key\":\"key\",\"label\":\"Key\",\"secret\":true}]}]},\"permissions\":{}}")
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
  (data (i32.const 1024) "{\"headers\":[[\"X-Const\",\"c-1\"]],\"query\":[[\"sig\",\"s-1\"]]}\00")
  (func (export "sr_auth") (param $ptr i32) (param $len i32) (result i64)
    (call $log (local.get $ptr) (local.get $len))
    (call $str (i32.const 1024)))
)
