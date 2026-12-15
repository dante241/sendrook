;; Sample Sendrook plugin `token-auth` (ABI v1).
;; Auth type `token`: GETs `fields.token_url` through the host and sends the
;; response body as `Authorization: Bearer <body>`.
;; Rebuild the committed module after editing: token-auth.wasm = wat::parse_file(token-auth.wat).
(module
  (import "sendrook" "http" (func $http (param i32 i32) (result i64)))
  (@custom "sendrook-plugin" "{\"schema\":\"sendrook.plugin/1\",\"abi\":1,\"id\":\"token-auth\",\"name\":\"Token Auth\",\"version\":\"1.0.0\",\"description\":\"Fetches a token from a URL and sends it as a Bearer token.\",\"provides\":{\"auth\":[{\"type\":\"token\",\"label\":\"Token from URL\",\"fields\":[{\"key\":\"token_url\",\"label\":\"Token URL\"}]}]},\"permissions\":{\"network\":{\"hosts\":[\"localhost\",\"127.0.0.1\"],\"reason\":\"Fetches the token\"}}}")
  (memory (export "memory") 1)
  ;; Constant strings, NUL-terminated, below the heap.
  (data (i32.const 1024) "\"token_url\":\"\00")
  (data (i32.const 1088) "{\"method\":\"GET\",\"url\":\"\00")
  (data (i32.const 1152) "\",\"headers\":[]}\00")
  (data (i32.const 1216) "\"ok\":{\"status\":2\00")
  (data (i32.const 1280) "\"body\":\"\00")
  (data (i32.const 1344) "{\"headers\":[[\"Authorization\",\"Bearer \00")
  (data (i32.const 1408) "\"]]}\00")
  (data (i32.const 1472) "{\"error\":{\"message\":\"token request failed\"}}\00")
  (global $heap (mut i32) (i32.const 4096))

  ;; Bump allocator: never frees, grows the memory when the heap runs past it.
  (func $alloc (export "sr_alloc") (param $len i32) (result i32)
    (local $ptr i32) (local $end i32) (local $have i32)
    (local.set $ptr (global.get $heap))
    (local.set $end (i32.add (local.get $ptr) (local.get $len)))
    (local.set $have (i32.mul (memory.size) (i32.const 65536)))
    (if (i32.gt_u (local.get $end) (local.get $have))
      (then
        (if (i32.eq
              (memory.grow
                (i32.shr_u
                  (i32.add (i32.sub (local.get $end) (local.get $have)) (i32.const 65535))
                  (i32.const 16)))
              (i32.const -1))
          (then (unreachable)))))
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

  ;; Copies the NUL-terminated string at $src to $dst; returns the end of the copy.
  (func $emit (param $dst i32) (param $src i32) (result i32)
    (local $n i32)
    (local.set $n (call $strlen (local.get $src)))
    (memory.copy (local.get $dst) (local.get $src) (local.get $n))
    (i32.add (local.get $dst) (local.get $n)))

  ;; Address just after the first match of the NUL-terminated $pat in
  ;; [$p, $end), or -1. JSON escapes every `"` inside a string, so a pattern
  ;; that starts with `"` only matches real keys.
  (func $find (param $p i32) (param $end i32) (param $pat i32) (result i32)
    (local $plen i32) (local $j i32)
    (local.set $plen (call $strlen (local.get $pat)))
    (block $none
      (loop $at
        (br_if $none (i32.gt_u (i32.add (local.get $p) (local.get $plen)) (local.get $end)))
        (local.set $j (i32.const 0))
        (block $miss
          (loop $cmp
            (if (i32.eq (local.get $j) (local.get $plen))
              (then (return (i32.add (local.get $p) (local.get $plen)))))
            (br_if $miss
              (i32.ne
                (i32.load8_u (i32.add (local.get $p) (local.get $j)))
                (i32.load8_u (i32.add (local.get $pat) (local.get $j)))))
            (local.set $j (i32.add (local.get $j) (i32.const 1)))
            (br $cmp)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $at)))
    (i32.const -1))

  ;; Address of the `"` closing the JSON string whose text starts at $p, or -1
  ;; when it does not close before $end. Escapes are skipped, not decoded.
  (func $close (param $p i32) (param $end i32) (result i32)
    (local $c i32)
    (block $none
      (loop $next
        (br_if $none (i32.ge_u (local.get $p) (local.get $end)))
        (local.set $c (i32.load8_u (local.get $p)))
        (if (i32.eq (local.get $c) (i32.const 34))
          (then (return (local.get $p))))
        (local.set $p
          (i32.add (local.get $p)
            (select (i32.const 2) (i32.const 1) (i32.eq (local.get $c) (i32.const 92)))))
        (br $next)))
    (i32.const -1))

  ;; Input: {"auth_type", "fields": {"token_url": …}, …}.
  ;; Output: {"headers": [["Authorization", "Bearer <body>"]]}, or the error
  ;; object when the URL is missing or the request fails.
  (func (export "sr_auth") (param $ptr i32) (param $len i32) (result i64)
    (local $end i32) (local $url i32) (local $url_end i32) (local $req i32) (local $w i32)
    (local $answer i64) (local $a i32) (local $a_end i32) (local $body i32) (local $body_end i32)
    (local $out i32)
    (local.set $end (i32.add (local.get $ptr) (local.get $len)))
    (block $fail
      (local.set $url (call $find (local.get $ptr) (local.get $end) (i32.const 1024)))
      (br_if $fail (i32.lt_s (local.get $url) (i32.const 0)))
      (local.set $url_end (call $close (local.get $url) (local.get $end)))
      (br_if $fail (i32.lt_s (local.get $url_end) (i32.const 0)))
      (br_if $fail (i32.eq (local.get $url) (local.get $url_end)))

      ;; {"method":"GET","url":"<url>","headers":[]}
      (local.set $req
        (call $alloc (i32.add (i32.sub (local.get $url_end) (local.get $url)) (i32.const 64))))
      (local.set $w (call $emit (local.get $req) (i32.const 1088)))
      (memory.copy (local.get $w) (local.get $url) (i32.sub (local.get $url_end) (local.get $url)))
      (local.set $w (i32.add (local.get $w) (i32.sub (local.get $url_end) (local.get $url))))
      (local.set $w (call $emit (local.get $w) (i32.const 1152)))
      (local.set $answer
        (call $http (local.get $req) (i32.sub (local.get $w) (local.get $req))))

      ;; {"ok":{"status":2xx,…,"body":"<body>"}}
      (local.set $a (i32.wrap_i64 (i64.shr_u (local.get $answer) (i64.const 32))))
      (local.set $a_end (i32.add (local.get $a) (i32.wrap_i64 (local.get $answer))))
      (br_if $fail
        (i32.lt_s (call $find (local.get $a) (local.get $a_end) (i32.const 1216)) (i32.const 0)))
      (local.set $body (call $find (local.get $a) (local.get $a_end) (i32.const 1280)))
      (br_if $fail (i32.lt_s (local.get $body) (i32.const 0)))
      (local.set $body_end (call $close (local.get $body) (local.get $a_end)))
      (br_if $fail (i32.lt_s (local.get $body_end) (i32.const 0)))

      ;; The body is still JSON-escaped, so it is copied as is.
      (local.set $out
        (call $alloc (i32.add (i32.sub (local.get $body_end) (local.get $body)) (i32.const 64))))
      (local.set $w (call $emit (local.get $out) (i32.const 1344)))
      (memory.copy (local.get $w) (local.get $body) (i32.sub (local.get $body_end) (local.get $body)))
      (local.set $w (i32.add (local.get $w) (i32.sub (local.get $body_end) (local.get $body))))
      (local.set $w (call $emit (local.get $w) (i32.const 1408)))
      (return (call $pack (local.get $out) (i32.sub (local.get $w) (local.get $out)))))
    (call $pack (i32.const 1472) (call $strlen (i32.const 1472))))
)
