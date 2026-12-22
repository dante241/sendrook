# M12A plan review 1 — lens `coverage` (Khớp nguồn · Phủ UC/AC · Thiếu task)

Inputs: M12A-CONTEXT.md, M12A-01-PLAN.md, M12A-GATE.steps, REQUIREMENTS.md (UC57 + "Đọc bắt buộc" M12A/M12B), ROADMAP.md (M12A row, contracts M12A→M12B, M12A→M12C), M12-ai/research/{discuss,scout-ai,scout-ui}.md. Code checked at HEAD for pins.
User rows honoured (D13, D34, D67): no finding asks for a toolbar button, OAuth login, or cloud kinds.

**Verdict: NEEDS-FIX** (3 × P1, 5 × P2, 4 × P3).

## Checks that pass

- UC57 → AC-01…AC-35 (only UC in scope). Each AC is listed in ≥1 code task `[AC:]` and in TZ. Clause-level mapping:
  T1 01/02/04 · T2 05.a 06.a 07.a 13.a 19.b–c · T3 15, 16.a/d, 17.d, 18.a–d · T4 09–11, 19.a/d · T5 03, 05.b–f, 06.b–d, 07.b–c, 08, 12, 13.b–d, 14, 20 · T6 16.b/c/e, 17.a–c/e, 18.e, 31.a · T7 21 · T8/T9 22 · T9 23–26 · T10 27, 35 · T8–T10 28 · T11/T12 29, 30 · T14 33, 34 · TZ 32.c–d, `[manual]` 29.d / 31.b. T0a/T0b cover every AC clause at acceptance level.
- UC57 literal: request/assertion/test generation (AC-16/17/18, from description AC-11.c + AC-31), error explanation (AC-11.a, AC-22.d), user key or Ollama (AC-04–07), off by default (AC-01.b, AC-03.a, AC-23.a, AC-27.b), send only on click (AC-08.a, AC-24.a/d), preview before send (AC-08.b, AC-24.b–c). Cloud kinds / OAuth are in **Chuyển phase** (M12C / D13).
- AR-131 "không tự gửi request do AI sinh ra" → AC-16.c, AC-26.c, AC-31.a. AR-80 keychain, YAML never holds the value → AC-04.a–b. AR-83 masking → AC-09, AC-20.a. AR-03 → GATE `accept-layering` (AC-32.b).
- ROADMAP M12A goal + demo → AC-31.a (+ AC-31.b manual). M12A→M12B: FloatPanel, `assistant-footer`, `toggle-assistant` + store, Settings `assistant`/`purple`, screens + `phase "M12B"` mask, `assistant.ftl` → T8/T9/T10/T11. M12A→M12C: `AiProvider`, `extra`, `SecretScope::Ai`, `wire::{body,headers,check_header_name}`, `ai_*` + `ai.*`, Settings kind PopUp → T1/T2/T5/T14/T10.
- T13 (docs, no AC) is not superfluous: it carries the AR-80 text change (NEEDS-CONFIRM 5).

## Findings

### F1 (P1) — Preview UI never shows endpoint, model or headers; Goal says "header định tuyến hiện rõ"
- CONTEXT Goal (line 23): "thấy đúng nội dung sẽ gửi (đã che secret, header định tuyến hiện rõ)". discuss D-f: "The key header is shown as `***`". AR-131: "hiện trước **chính xác** nội dung sẽ gửi".
- AC-24.b–c (CONTEXT 183–184) only check `assistant-preview-context` (= `context_text`) and `assistant-preview-json` (= `body_text`). No testid, clause or Fluent key renders `preview.endpoint`, `preview.model` or `preview.headers` (`X-Tenant: t1`, `x-api-key: ***`). **› UI** / **› Fluent** (lines 268–269) list none. AC-05.e checks the engine field only.
- So the destination URL and the routing headers that go on the wire are never shown to the user. T9 would ship without it and every test passes.
- Fix: add AC-24.f (e.g. `assistant-preview-endpoint` = `endpoint`, `assistant-preview-headers` rows = `headers` in order, with `***` for the key and `X-Tenant: team-a` as-is in the gateway fixture). Add the testids and keys to › UI / › Fluent, and add the clause to T9 and T0b `review.test.ts`.

### F2 (P1) — AC-03.c–e checks have no owner in the contract; T5 puts them in `ai_send`
- AC-03 (CONTEXT 44, clauses 87–91) is measured on **hỏi** (= `ai_prepare`). The checks are gateway `endpoint_missing`, `endpoint_insecure` for gateway/Anthropic/OpenAI, and `header_invalid`. D36 (line 373) also says `custom_headers` is checked at `ai_prepare`.
- The **› Engine — ai** `ai_prepare` check order (line 253) is `disabled → model_missing → question_empty → endpoint_invalid → endpoint_insecure (Anthropic/OpenAI …)`. It has no `endpoint_missing`, no `header_invalid`, and no gateway in `endpoint_insecure`. That is weaker than AC-03.d: a gateway key could go over plain http.
- T4 (PLAN 29–30) writes `ai_prepare` "thứ tự kiểm › Engine — ai", so it implements the weaker list. T5 (PLAN 32) puts "`endpoint_insecure`, `header_invalid`" under `ai_send`. No task names `endpoint_missing` at all.
- Fix: rewrite the line 253 order to cover all of them, e.g. `disabled → model_missing → question_empty → endpoint_missing (gateway) → endpoint_invalid → endpoint_insecure (gateway/Anthropic/OpenAI) → header_invalid (gateway)`. Move those checks from T5's `ai_send` text into T4 (or say T5 edits `ai_prepare`). T5 keeps the AC-03 runner tests.

### F3 (P1) — Changing an existing command/section list breaks pins that no task owns
- T8 adds `toggle-assistant` to `COMMAND_IDS` and to the View menu. Three tests compare those lists for exact equality:
  - `app/ui/src/lib/commands.test.ts:41/329/335` (`EXPECTED_IDS`)
  - `app/ui/tests/acceptance/m2/palette.test.ts:~267-299` (`planned`, `toEqual`)
  - `app/src-tauri/tests/menu.rs:30` (`COMMAND_IDS`) + `:~325` (View menu `want` shape)
- T10 adds `'assistant'` to `SECTION_IDS`. Two tests pin the 7-section list:
  - `app/ui/tests/acceptance/m4r/settings.test.ts:19/41` (`ac24_b`)
  - `app/ui/src/lib/components/settings/settings-window.test.ts:11/96/121/148`
- None of these files is in T8/T10 `[file:]`, in the **Sở hữu file** line, or in "Pin phase cũ bị M12A thay" (PLAN 78). T8/T10 `[verify:]` doesn't run them, so both tasks go green and the break shows up first at TZ `ui-test`/`ui-acceptance`/`test-workspace` with no owner.
- Fix: add the five files to T8 / T10 `[file:]` + `[verify:]` (`vitest run src/lib/commands.test.ts src/lib/components/settings/settings-window.test.ts`, `test:acceptance tests/acceptance/m2/palette.test.ts tests/acceptance/m4r/settings.test.ts`, `cargo test -p sendrook-app --test menu`). List them under "Pin phase cũ", with the AC-22.b / AC-27.a clause that replaces each one.

### F4 (P2) — AC-09.a (body side), AC-09.e and AC-19.a need `ai_send`, but their runner owner T4 runs before `ai_send` exists
- AC-09.a (CONTEXT 118) says "body **P nhận** không chứa …". AC-09.e (122) says `sk-ant-1` is only in the `x-api-key` header that P receives, which needs Anthropic + a key + a real send. AC-19.a (163) needs a first send that returns "Hello".
- T4 (PLAN 29) depends only on T1/T2. Its runner uses Ollama without a key, while `ai_send` is still `todo!()` (T5). T5's runner list (PLAN 32) leaves these clauses out.
- Result: either T4's red/verify cannot go green, or the clauses get dropped from dev runners and only the acceptance suite checks them.
- Fix: T4 keeps AC-09.a (`context_text` half), 09.b–d, 19.d. Move AC-09.a (body P received), AC-09.e and AC-19.a to T5's `ai_send.rs` list and to T5 `[AC:]` (AC-09, AC-19).

### F5 (P2) — Changing headers does not expire the preview (D5 says it should); AC-08.d doesn't test it
- D5 (CONTEXT 342) / discuss D-e: "đổi provider/model/base/**header** làm preview cũ hết hạn".
- The `ai_send` contract (254) only compares "provider·model·base", and AC-08.d (116) only tests a `models` change.
- Effect: edit `custom_headers` or `auth_scheme` between Review and Send, and the wire headers no longer match the preview. That breaks AR-131's "hiện trước chính xác".
- Fix: add `auth_scheme` + `custom_headers` to the stale snapshot in the contract. Extend AC-08.d with: gateway, change `custom_headers` `X-Tenant` → `t2` (or the scheme) after prepare → `ai.preview_expired`, P receives 0. Cover it in T5.

### F6 (P2) — AC-20.b covers less than AR-72
- AR-72: the log never holds a secret value, an `Authorization`/`Cookie` header, "hay body (chỉ kích thước)".
- AC-20.b (168) only checks for the absence of `sk-ant-1`, the question and `body_text`. Three things are untested:
  - the reply body (`Hello` / the deltas), which is also a body;
  - the gateway Bearer key `sk-gw-1` and the `authorization` header;
  - the `ai_models` / `ai_test_connection` paths (AC-33/34 check history/console only).
- Fix: AC-20.b adds "không chứa `Hello`, `sk-gw-1`, `s3cret`" plus one gateway send. Add AC-34.b-style "log không chứa key/`ping` body" for `ai_models` / `ai_test_connection`, owned by T14.

### F7 (P2) — `ai_models` / `ai_test_connection` have no network-safety clauses, though they send the key
- D36 (373) checks `custom_headers` at `ai_models` / `ai_test_connection`. D3 / NEEDS-CONFIRM 4 send the key only over https, except to loopback. The contract (256–257) says "cùng luật mạng như `ai_send`".
- AC-33.d (220) / AC-34.d (224) cover 500 / closed port / bad JSON / no key / 401 / `models []` only. Nothing covers:
  - `http://api.example.test` → no request, warning `cause "ai.endpoint_insecure"` / `Err ai.endpoint_insecure`;
  - `header_invalid`;
  - a 302 not followed;
  - TLS still verified.
- T14 "dùng lại hàm dựng request của T5" is not proved by any test.
- Fix: add AC-33.e and AC-34.e for insecure, header_invalid and redirect, owned by T14.

### F8 (P2) — Coverage table in PLAN (line 72) states mapping that the task fields contradict for AC-19/AC-09
- Same root cause as F4. The "Kiểm tra phủ" row claims "AC-09–AC-11, AC-19 T4", but the clauses that need a send cannot run there.
- Update the row together with F4.

### F9 (P3) — UC57 "giải thích lỗi": the UI path to failing tests / HTTP error responses is unspecified
- `resp-explain` only exists in the `failed` (transport) state: `ResponseViewer.svelte:109`, AC-22.d–e (line 65).
- D15 says `include_error` is set only by Explain. AC-11.b (128) puts failing assertions in the context only "với `include_error: true`".
- So for a 500 response or a failing assertion, the GUI has no Explain button. It is also unclear whether `Failed tests:` reaches the context at all, since the contract at line 261 does not gate it.
- Fix: either say in the contract that `Failed tests:` is independent of `include_error` (and fix AC-11.b's GIVEN), or show `resp-explain` when `tests` has a failure (+ an AC-22 clause).

### F10 (P3) — M12A→M12B helper "ai/context.rs lượt cuối leaks::PATTERNS dùng lại cho output tool MCP" is not a named contract
- ROADMAP contract line 93 + CONTEXT "Xuất cho M12B" (270) promise this helper for reuse. **› Engine — ai** `context` (261) only exposes `build(engine, ask)`, so M12B would have to refactor T4's code.
- Fix: name `pub(crate) fn mask_leaks(text: &str) -> (String, u32)` (or similar) in `context`, have T4 own it, and add one AC-09 clause (a JWT in free text → `***`, counted).

### F11 (P3) — D4 behaviour `SENDROOK_SECRET_STORE=none`/empty → `ai.key_missing` has no clause
- D4 (341) / discuss D-d. AC-04 only covers an empty value and no workspace.
- Add AC-04.f (store `none` → `ai_key_state` false, `ai_send` → `ai.key_missing`, P receives 0) to T1/T5.

### F12 (P3) — "chỉ gửi khi user bấm" not pinned for Settings
- AC-35.b (226) checks that the refresh button calls `ai_models`. No clause says that opening Settings › Assistant, switching kind, or typing a base URL calls neither `ai_models` nor `ai_test_connection`. Both send the key to the provider.
- Add AC-35.f: after opening the section and changing kind, the IPC log has no `ai_models` / `ai_test_connection` call. Owner T10.
