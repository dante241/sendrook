# M12A plan review 2 — lens `coverage-contracts` (round-1 coverage F1–F12 + contracts F1–F12)

Inputs: M12A-CONTEXT.md, M12A-01-PLAN.md, M12A-GATE.steps, research/plan-review-1-{coverage,contracts}.md.
Grounded at HEAD with `codegraph query` + reads: `secret_key` (`crates/engine/src/secrets.rs:364`, `pub`, re-exported `lib.rs:86-89`),
`UnavailableStore` (`secrets.rs:93-111`, `get` → `Err(SecretError::Unavailable)`), `Engine::secret_reveal` (`secrets.rs:472`, propagates store errors),
`Engine::cookie_set` (`cookies.rs:293`), `window_open_settings(section: Option<String>)` (no section allow-list), `compare_values` `Contains` on arrays (`assertions.rs:275`),
`.tile.purple` + `sparkles` icon present, app dev-dep `sendrook-engine` with `fixture`, `docs/design/sendrook-ui/source/Assistant.dc.html:41-49` (preview block).
User rows honoured (D13, D34, D67).

**Verdict: NEEDS-FIX** — every round-1 P0–P2 in these two lenses is fixed, but the fixes introduced 4 × P1 (N1–N4), 1 × P2, 5 × P3.

## Round-1 findings — status

| Round-1 | Status | Evidence |
|---|---|---|
| cov F1 (P1) preview endpoint/model/headers | Fixed (but see N1) | AC-24.f; testids `assistant-preview-endpoint/-model/-headers > -header`; Fluent `assistant-preview-endpoint/-model/-headers`; T9 text |
| cov F2 / con F2 (P1) prepare order, gateway, `needs_key` | Fixed | CONTEXT:273 full order `disabled → … → header_invalid`, `endpoint_insecure` on `needs_key()`; `ai_send` reads key when `needs_key()`; T4 owns order, T5 only tests |
| cov F3 / con F5 (P1) command/section pins | Fixed (but see N2) | T8 `[file:]` + verify has `commands.test.ts`, `palette.test.ts`, `CheatSheet.svelte`, `tests/menu.rs`; T10 has `settings-window.test.ts`, `m4r/settings.test.ts`; "Pin phase cũ" lists them; grep for `toggle-inspector` finds no other pin |
| cov F4 / con F4 (P1/P2) clauses needing `ai_send` in T4/T1 | Fixed | AC-04.d split (T1/T5), AC-09.a split, AC-09.e + AC-19.a → T5, AC-01.c `secret_key` → runner `ai_keys` (fn is `pub`) |
| cov F5 (P2) header change expires preview | Fixed | snapshot `{provider, model, base_url, auth_scheme, custom_headers}` in `ai_prepare`/`ai_send`; AC-08.d; T5 |
| cov F6 (P2) AC-20.b scope | Fixed | AC-20.b adds `sk-gw-1`, `s3cret`, `Hello`, `Bearer ` + gateway send; AC-33.e / AC-34.e log checks |
| cov F7 (P2) models/test-connection network rules | Fixed | AC-33.e, AC-34.e (insecure, header, redirect, log); T14 |
| cov F8 (P2) coverage row | Fixed | PLAN "Kiểm tra phủ" row matches task `[AC:]` |
| cov F9–F12 (P3) | Fixed | D40 + AC-22.d; `mask_leaks` + AC-09.f; AC-04.f (see N5); AC-35.f |
| con F1 (P1) `AiAsk` key case | Fixed | D42; AiAsk note "không rename_all"; AC-24.a snake_case inner keys; T0b contract line |
| con F3 (P1) fixture routes | Fixed | `/big`, `/small`, `/png`, `/fail`, `Recorder`, `closed_port`, `cookie_set` (exists) |
| con F6 (P2) fixture signatures, 3 rows | Fixed | async `start`/`start_tls`, sync `requests`, `models_body`, `NdjsonSplitter::default/finish`, 3-row fence + serde quoted; `contains` semantics match `assertions.rs:275` |
| con F7 (P2) tracing capture | Fixed | D43 `fixture::trace`, `plugins_host.rs` migrates (see P3-d) |
| con F8 (P2) public paths | Fixed | CONTEXT "Đường công khai" |
| con F9 (P2) IPC `ai_send` semantics | Fixed | › IPC: await, `Err` before wire → IPC error, resolve after terminal event; T0b helper + T15 |
| con F10 (P2) wire per kind | Fixed (but see N4) | wire table CONTEXT:263-271 |
| con F11 (P2) testids | Fixed | `assistant-artifact` `data-kind`, row `data-passed`, model/header row testids, remove/add Fluent keys |
| con F12 (P3) D45 quote | Fixed | D45 full, D45a, D45c, D64 in Nguồn AC-29 + Luật trích |

## New findings introduced by the fixes

### N1 (P1) — AC-24.f rows make the `assistant` fidelity pair unpassable
- The mockup preview (`Assistant.dc.html:41-49`) holds only the 5 context lines and the caption. It has no Endpoint, Model or header rows.
- AC-24.f / T9 put `assistant-preview-endpoint`, `-model` and ≥4 `assistant-preview-header` rows (content-type, accept, anthropic-version, x-api-key) inside the open Disclosure. The Fixture GUI (CONTEXT:41) renders that Disclosure open.
- Those rows add about 6 lines inside the `assistant preview` region and push the context down. That alone exceeds the 2 % pixel budget of M4R D45 (AC-29.a).
- `assistant-pairs` (GATE) forbids any mask except `native`/`M12B`, so T11/T12 cannot pass `fidelity`, and there is no lawful escape.
- Fix (pick one):
  - (a) Render endpoint/model/headers in a section that is collapsed by default, e.g. inside the `assistant-preview-json-toggle` area or a nested `Disclosure` that starts closed. AC-24.f then opens it first. The fixture leaves it closed.
  - (b) Record a decision (`user`, since it breaks D45 parity) that grants a mask or region change.
- Either way, state it in › UI and Fixture GUI.

### N2 (P1) — T8 `[verify:]` ignores every UI failure
- T8 verify is `pnpm … check && vitest … && pnpm … test:acceptance … && export CARGO_TARGET_DIR=… CARGO_BUILD_BUILD_DIR=…; cargo test -p sendrook-app --test menu && …`.
- The `;` ends the first `&&` list. The exit status comes only from the cargo/i18n list.
- So a red `pnpm check`, `commands.test.ts`, `palette.test.ts` or `m4r/shell.test.ts` still lets T8 pass `engine_verify`. These are exactly the pins round-1 F3 asked T8 to own, and the break would again surface first at TZ.
- Every other task either starts with `export` or isolates `cargo` in a `( … )` subshell.
- Fix: move `export …;` to the front of T8's verify (as T1–T7 do), or wrap the cargo part in `( export …; cargo test … && cargo clippy … )`.

### N3 (P1) — `ai_models` reuses the `model_missing` check, so discovery fails with an empty list
- CONTEXT:273 says "`ai_models`/`ai_test_connection` dùng cùng hàm kiểm (bỏ `disabled`, `question_empty`)". T14 says "hàm kiểm chung của `ai_prepare`". So `model_missing` stays in `ai_models`.
- An empty `models` list is the default (D5, NEEDS-CONFIRM 3: "user thêm tên model (hoặc chọn từ danh sách dò được)"). With an empty list, "Fetch from Provider" always returns `ai.models_unavailable {cause:"ai.model_missing"}` and sends no request. The D34 (`user`) discovery flow can never seed the list.
- No clause catches it: every AC-33 case uses `models ["m-1"]`, and AC-35.b is UI-faked.
- Fix: `ai_models` check = `endpoint_missing → endpoint_invalid → endpoint_insecure → header_invalid` (no `model_missing`). Add AC-33.f: gateway with `models []` → P receives `GET /v1/models`, `discovered ["m-a","m-b"]`, `warnings []`. `ai_test_connection` keeps `model_missing` (AC-34.d).

### N4 (P1) — header order in AC-05.a contradicts the new wire table
- AC-05.a (CONTEXT:104) pins `wire::headers(Gateway, Some("k"), Bearer, {X-Tenant:t1})` **=** `authorization`, `anthropic-version`, `content-type`, `accept`, `X-Tenant`.
- The wire table (CONTEXT:263-267, "thứ tự … cố định") gives `content-type`, `accept`, `anthropic-version`, `authorization`, then `custom_headers`.
- T2's red test, T0a `wire.rs` (black-box, clause-driven) and the implementation can each pin a different order, so `accept-engine` fails at TZ. `AiPreview.headers` order is also user-visible (AC-24.f "theo đúng thứ tự").
- Fix: make AC-05.a list exactly the table order (or the reverse). Say in the table that `preview.headers` uses the same order.

### N5 (P2) — AC-04.f (`none` store) has no contract and its `ai_key_state` half has no owner
- AC-04.f expects `ai_key_state` false and `ai_send` → `ai.key_missing` with `UnavailableStore`. That store's `get` returns `Err(SecretError::Unavailable)`.
- The contract for `ai_key_state` (CONTEXT:275) and for the `ai_send` key read ("vắng hoặc `""`") never maps a store error. The model to copy, `secret_reveal` (`secrets.rs:472`), propagates it with `??`.
- `Engine::ai_key_state` lives in `secrets.rs`, which only T1 owns. T1's `ai_keys` tests don't cover AC-04.f, while T5 tests it. So T5 can go red on code it may not edit.
- T0a is black-box and does not know the type name `UnavailableStore`.
- Fix:
  - In › Engine, add: store error (`SecretError::Unavailable`/locked) → `ai_key_state` `Ok(false)`, and in `ai_send` → `ai.key_missing`.
  - Move the `ai_key_state` half of AC-04.f to T1 `ai_keys` (keep the `ai_send` half in T5).
  - Name `sendrook_engine::UnavailableStore` in Fixture chung.

### P3
- a. AC-08.d (CONTEXT:120) repeats the gateway `custom_headers` sentence twice. Delete one.
- b. D17 (CONTEXT:377) still says the preview expires on "provider/model/base". The contract snapshot now also includes `auth_scheme` and `custom_headers` (D5). Update D17, which T4 cites.
- c. › UI (CONTEXT:288) still says "`ResponseViewer.svelte` trạng thái `failed` thêm `resp-explain`". D40/AC-22.d/T9 say failed, status ≥ 400 or test fail. Align the text.
- d. T1 rewrites `runner/plugins_host.rs` onto `fixture::trace`, but its verify runs only `ai_keys::`. Add `plugins_host::` so the migrated tests (`trace_mark` users) are checked in T1, not first at TZ `test-workspace`.
- e. PLAN line 6 still says "Decisions D1–D38". D39–D44 exist and tasks cite them; change it to D1–D44.
- f. AC-24.f mentions "preview gateway của fixture `X-Tenant: team-a`", but the Fixture GUI only defines a gateway in `settings-assistant`, not a gateway `ai_prepare` preview. Either define it (endpoint, headers list) or say T0b's helper supplies it.
