# M12A ship review: security

Scope: `git diff a906df14..HEAD -- . ':!agents' ':!docs'`, security lens (AR-72, AR-80, AR-83, AR-131, D3/D4/D7/D32/D36, AC-03/04/09/12/13/18/20/21/24/25/27/33/34).
Verdict: **NEEDS-FIX** (2 × P1, 1 × P2, 3 × P3)

## P1

### P1-1 `sendrook_script::check` runs code: a reply can hang a tokio worker forever (D7, AC-18, AR-34)
- `crates/script/src/check.rs:27-28` compiles with `Function(code)`. In the vendored QuickJS (`rquickjs-sys-0.14.0/quickjs/quickjs.c:42335-42375`) the constructor joins `"(function anonymous(\n) {\n" + code + "\n})"` and **evaluates** that string as a script (`JS_EvalObject(.., JS_EVAL_TYPE_INDIRECT)`; upstream comment: `XXX: add a specific eval mode so that Function("}), ({") is rejected`).
- Probe (throwaway crate in /tmp, deleted): `Function("}); globalThis.ran = 42; (function(){")` returns Ok **and sets `ran = 42`**. So `}); for(;;){} (function(){` loops forever. The runtime has a memory limit but no interrupt handler or deadline.
- Path: a ```` ```sendrook-test ```` fence in a reply → `ai_send` → `artifacts::finish` (`crates/engine/src/ai/artifacts.rs:25`) → `output::check` → `check_test` → `check`. This runs synchronously on the async task, not on the blocking pool, after the stream is read, so neither the token nor `ai.timeout total` stops it. `Engine::ai_send` never returns, the `ai_send` IPC never resolves, Stop and window close (`AiStreams::release`) cancel a token nobody polls, and the worker thread stays at 100 % CPU. Repeat it and every runtime worker is gone.
- Who can trigger it: a prompt injection in a response body sent with "Include response body", or any gateway or provider. It breaks D7 / AC-18 "biên dịch không chạy" (compile, never run). AC-18's `while(true){}` passes only because it is the plain form.
- Fix: compile only, without evaluating. Use `JS_Eval` with `JS_EVAL_FLAG_COMPILE_ONLY` on `"(function(){\n" + code + "\n})"` and also refuse a source whose compiled function does not span the whole input. Also run the check on the blocking pool with a QuickJS interrupt handler and a short deadline as a backstop.

### P1-2 `mask_leaks` masks only the PEM header line; the private key body is sent (AR-83, AR-131, AC-09)
- `crates/engine/src/ai/context.rs:62,68-79` uses `leaks::PATTERNS` to **replace** text. Those patterns were written to **detect** leaks. `private_key` = `-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----` (`leaks.rs:38`) matches the BEGIN line only.
- `mask_json` does not catch this case either: `is_secret_key` = `sensitive::QUERY`, which has no `private_key`. Example: a service-account or cert API answering `{"private_key":"-----BEGIN PRIVATE KEY-----\nMIIEv…\n-----END PRIVATE KEY-----"}` with Include body ticked gives `{"private_key":"***\nMIIEv…\n-----END PRIVATE KEY-----"}` (checked with the same regex). The whole key leaves the machine, while `masked_count ≥ 1` and the caption says "Secrets and auth were masked".
- The same gap carries into M12B, which reuses `mask_leaks` for MCP tool output.
- Fix: in `mask_leaks`, mask a PEM block from BEGIN to the matching `-----END … PRIVATE KEY-----`, or to the end of the text when it was truncated. For example, a context-only pattern `-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----[\s\S]*?(?:-----END (?:[A-Z]+ )?PRIVATE KEY-----|\z)`. Add a test case next to the JWT one in AC-09.

## P2

### P2-1 The `Request:` section dumps `Auth` JSON; plugin-auth secret fields are not masked (AR-83, AR-131)
- `crates/engine/src/ai/context.rs:107-110` writes `serde_json::to_string(&request.auth)` after `mask_template`. `mask_template` masks only `AUTH_KEYS` through `auth_secret_mut` (`leaks.rs:352-368`), which returns `None` for `Auth::Plugin`. So `PluginAuth.fields` values typed as literals, including fields the plugin declares `secret: true` (`model/src/plugin.rs:38-45`), go to the provider unmasked. No `mask_json` or known-secret scrub runs on this section.
- The masking gap itself is old (history), but this patch adds a new off-machine sink. Fix: in `write_request`, mask the values of `Auth::Plugin` fields (at least `secret` ones; all non-`{{…}}` values is simpler), or leave plugin fields out of the context.

## P3

- **P3-1 The preview headers are not exactly the wire headers (AR-131 "exactly what is sent").** `ai.rs:167-173` builds `preview.headers` from `wire::headers`. `ai_request` keeps `disabled_auto_headers: []`, so `sendrook_http::auto_rows` (`crates/http/src/lib.rs:840-890`) also sends `Host`, `User-Agent: sendrook/<ver>`, `Accept-Encoding` and `Content-Length`, none of which the preview lists. They carry no user data, and the contract's wire table lists only the kind headers. Either list the auto rows in the preview or disable the ones that are not needed.
- **P3-2 Custom header values are not checked for CR/LF (D36, "header injection").** `wire.rs:132` copies `custom_headers` values verbatim. `crates/http/src/h1.rs:47-52` writes `name: value\r\n` raw, so a value holding `\r\n` injects headers (e.g. `Cookie:`), which the D36 name denylist was meant to forbid. The value can only come from a hand-edited `settings.json`, since the UI field is single-line. Fix: reject control characters in values in `check_endpoint` as `ai.header_invalid`.
- **P3-3 `secret_reveal` returns the AI key to the webview (AR-80 hardening).** `secrets.rs:432` lets `SecretScope::Ai` through `checked_key`, so `secret_reveal({type:"ai",…}, "api_key")` (`allow-secret-reveal` in `default.json:134`) returns the raw key to any main-window script. The UI never needs it: D4 makes the key write-only (`ai_key_state` is boolean only). This follows the existing proxy and client-cert convention, so it is hardening, not a contract break.

## Checked and OK (this lens)
- AR-72 / AC-20: the only `tracing` call is `ai.rs:253` (provider, status, bytes, ms, code). `sendrook_http` has no tracing. `ai_models` and `ai_test_connection` log nothing. IPC `error_info` is not logged.
- AR-80 / AC-04: store key `sendrook/app/ai/<provider>`. The key goes only through `secret_set` (`AssistantSettings.svelte:130`, `type=password`, `autocomplete=off`, field cleared, never in `settings_set`). `ai_key_state` is boolean only. The key is read on the blocking pool, and an unreadable store gives `ai.key_missing`.
- AC-12: `follow_redirects=false`, `max_redirects=0`, `verify_tls=true`, `client_cert=None` (`ai.rs:369-375`). `opts.cookies=None`. Loopback goes `Direct` (`ai.rs:338-341`). A key over plain `http` is refused for non-loopback (`check_endpoint`) before any key read or IO, the same in `list_models` and `ai_test_connection`. Non-2xx answers (incl. 302) are not followed.
- AC-13: provider error bodies are capped at 64 KiB, the message at 512 chars, and the key is replaced (`wire::status_error`), mid-stream errors included (`Reply::take`).
- AR-131 body: `ai_send` sends `preview.body_text` byte-for-byte. A changed provider, model, base, scheme or custom headers expires the preview (`take_preview`/`target`). The preview is single-use, with a TTL and at most 16.
- AC-21: 7 `allow-ai-*` only in `default.json` (`main`, `workspace-*`). `settings.json` has only key-state, models and test-connection; no other capability. `ai://<id>` goes through `windows::emit_to` → `EventTarget::webview_window(label)`, the calling window only. `stream_id` is checked by `check_tab`. `ai_cancel` is scoped to the caller's label. Window close calls `AiStreams::release`.
- AC-25.e / D32: the reply, segments, errors, preview context, JSON and headers render as Svelte text nodes or `<pre>`. No `{@html}` or `innerHTML` in the new components. Copy writes the engine's `copy_text` with `navigator.clipboard.writeText`.
- `fixture::{ai,trace}` sits behind the `fixture` feature, which only dev-dependencies enable. No real-looking keys in the diff.
- Note: D4 says the key "is added to the masking Secrets" at Send. It is not added; only `status_error` replaces it. That covers every place the key can appear in output today (error messages), so it is not reported as a finding.
