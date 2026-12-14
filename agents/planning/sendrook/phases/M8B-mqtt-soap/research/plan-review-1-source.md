# M8B plan review 1 — lens `nguon-phu` (khớp nguồn + phủ UC/AC + thiếu task)

Reviewed 2026-12-14 against: `REQUIREMENTS.md` UC55 (:123), UC4/UC27/UC42; `ROADMAP.md` M8B line + demo, contracts "M8A → M8B" (:79) and "M8B → M9" (:78); `../M8-protocols-extra/research/discuss.md` §3 N1–N5, §4 NEEDS-CONFIRM 1/5/6; `research/scout-{mqtt,soap,kinds-ui}.md`; M8A precedent (`M8A-01-PLAN.md` T3, commits `f63e05f2`, `ae27f8c3`); code at HEAD (`app/ui/src/lib/ui/method.ts`, `tools/fidelity/screens.json`, `crates/http/src/{connect,lib,proxy}.rs`, `locales/*/errors.ftl`).

**Verdict: NEEDS-FIX** — 1 P1 · 3 P2 · 2 P3.

## What holds up (checked, no finding)

- **Demo ROADMAP/discuss §1, step by step.** `mqtts://` through the proxy → AC-09.a + AC-09.c (`CONNECT localhost:<p>` for mqtts, session `Open`). Subscribe `sensors/#` QoS 1 → AC-07.e, AC-10.a–b (SUBACK `[1]`). Retained message → AC-10.c. Publish retained + PUBACK → AC-11.b + AC-11.d. Broker restart → re-subscribe → AC-13.e. SOAP: load WSDL → AC-20.a/AC-23.c; operation → AC-23.d–e; filled envelope + SOAPAction → AC-18, AC-23.e; Send as HTTP POST → AC-21.a, AC-23.b; readable Fault → AC-19, AC-21.g–h, AC-23.h.
- **UC55 text** ("MQTT (pub/sub, QoS, retained) … SOAP/WSDL (nạp WSDL, sinh envelope)"): every part has ACs. No AC weakens it.
- **discuss N1–N5**: N1 (codec only, no defaults, client types banned) → AC-04.a–b + gate `rumqttc-*`. N2: 3.1.1 fallback on `0x01`/`0x84` → AC-08; keep-alive rows → AC-13.a; LWT → AC-07.a/AC-13.b; `$share` → AC-10.d; received alias, never sent → AC-12.e–f; log fields → AC-10–12, AC-14. N3: `SoapSpec`, crate on `quick-xml`, imports, depth 3, Fault, auto headers 1.1/1.2 overridable → AC-17–AC-22. N4: tabs, aside, search, Refetch, confirm on edited envelope → AC-23.c–g. N5: format 10, segment enabled, badges, masks removed, SOAP import stays HTTP → AC-02, AC-24.a, AC-03.g, AC-26.b, AC-22.f.
- **The one real deviation from discuss N2** (CLI `send` one-shot MQTT publish → now `send.kind_unsupported`) is deliberate and recorded. It is D7, it has a "Chuyển phase" row (CONTEXT :402), and it is listed in NEEDS-CONFIRM (:411). The ROADMAP M8B → M9 line repeats it. OK.
- **§4 NEEDS-CONFIRM**: item 1 → AC-23.j `[manual]`. Item 5 → AC-09.j, AC-20.j `[manual]`. Item 6 → gate `deny`, `lock-allowlist`.
- **Integration Contract M8A → M8B**: every item is used or retired by a task. `Run.dialect`/`WsOut` → T7. `event`/`MessageKind::Ack` → T8 rows. `SessionCmd::Emit`/`session_emit` → AC-15.d (T17). `WS_DIALECTS_FORMAT_VERSION = 9` → AC-02.d (T1). Feature `fixture` → T5/T6. Segment `mqtt` disabled → T20/AC-24.a. 6 masks `M8B` → T21/AC-26.b.
- **Contract M8B → M9**: every listed item has an owning task. T1: model, consts, `auto_headers`, clippy ban. T2: `stream_connect`/`Alpn::None`. T7: `WsOut::Binary`, `Conn::Stream`. T12/T13: `wsdl::Loader`, `skeleton`, `fault::parse`. T5/T6: fixtures. T11: skip. T15/T16: SOAP as HTTP. T21: masks.
- **Coverage**: every AC sits in `[AC:]` of ≥1 code task and of TZ. Every task has `[UC: UC55]`. T0a/T0b carry no `[AC:]`, which matches the `[trivial]` T0 template in `plan.md` (:71, :92).

---

## P1 — blocks coding

### P1-1 · PLAN T3 (:22) / T18 (:52) / T20 (:56) · `bindings.ts` regen breaks `pnpm -C app/ui check` in `method.ts`, which only T18 may edit
**Wrong.** T3 regenerates `app/ui/src/lib/bindings.ts`, so `RequestKind` gains `"mqtt" | "soap"`. `app/ui/src/lib/ui/method.ts:28` declares `const KINDS: Record<Exclude<RequestKind, 'http'>, …> = { graphql, websocket, sse, grpc, mcp, socketio }`. Once the union grows, that object literal is missing two required keys and `svelte-check --tsconfig` (the `check` script) fails. This is an earlier-phase pin (M7A T14) that M8B breaks, and the task that breaks it does not own the file:
- T3's own `[verify:]` runs `pnpm -C app/ui check`, so it fails. T3 cannot fix it: `method.ts` is only in T18's `[file:]`.
- T20 (`[depends: T3]`, same tier as T18) runs `pnpm -C app/ui check` in a worktree without T18's change, so it also fails.
- Precedent: M8A put `method.ts` in T3 for exactly this reason. Its T3 green step reads "UI vỡ vì `bindings.ts` thêm `'socketio'` vào `RequestKind`: `kindLook` `KINDS` thêm `socketio`…" (commit `f63e05f2` "… and socket.io kind look").

**Fix.** Add `app/ui/src/lib/ui/method.ts` to T3's `[file:]`. Add to T3's description: "bước green (UI vỡ vì `bindings.ts` thêm `'mqtt' | 'soap'` vào `RequestKind`): `kindLook` `KINDS` thêm `mqtt: ['m-stream', 'MQTT']`, `soap: ['m-other', 'SOAP']`". Remove `method.ts` from T18's `[file:]`. T18 keeps the badge-title/`kindLook` tests (AC-03.g) as its checks. Update D27 (file ownership) to match.

## P2 — should fix

### P2-1 · PLAN T21 (:58) / CONTEXT AC-26 (:75, :286–288), Hợp đồng › Fidelity (:335) · the 22 non-Protocols fidelity screens shift another 56 px, and no task owns that
**Wrong.** T21 and AC-26.b only mention deleting the 6 `"phase": "M8B"` masks (graphql/realtime/grpc/mcp). But 22 screens in AC-26's `--screens` list carry two entries that pin the current 2 extra Protocols rows. The screens are `main-light`, `main-vi`, `main-dark-dark`, `auth-types-light`, `editor-details-light`, `sidebar-ops-light`, `workspace-switch-light`, `new-workspace-light`, `onboarding-light`, `error-toast-light`, `empty-state-light`, `shortcut-sheet-light`, `palette-light/dark`, `cookies-light/dark`, `file-conflict-light`, `import-light/dark`, `drag-drop-light`, `code-snippet-light`, `prompt-vars-light`, `scripts-tests-light` and `workspace-trust-light`. The two entries are:
- `regions` "sidebar rows below Live prices": `app [0,526,241,274]` vs `ref [0,470,241,274]` ("56 px lower in the app").
- `exempt` "Live prices and SIO Notifications rows": `app [[0,470,241,56]]`, `ref [[0,744,241,56]]`.

AC-26.c adds `Sensors` and `CurrencyConverter` to Protocols, so every row below `Live prices` sits 112 px lower and these regions no longer line up. T22's fidelity step then fails on those screens. T22 must not touch `tools/fidelity`, so the fix loops back to T21. In M8A this exact shift was found late and patched inside the capture task (commit `ae27f8c3` "sidebar regions follow the socket.io row").

**Fix.** In T21's description and Hợp đồng › Fidelity (:335), add: "22 màn ngoài Protocols (`main-*`, `auth-types`, …, `workspace-trust`): region `sidebar rows below Live prices` dời `app` y 526 → 582 (cao giảm 56 cho vừa cửa sổ, `ref` cao giảm theo); exempt `Live prices and SIO Notifications rows` đổi tên và cao 56 → 112 phía `app` (4 hàng: Live prices, Sensors, Notifications, CurrencyConverter) và phía `ref` (khoảng trống tương ứng), lý do nêu hàng M8B". Also add this to AC-26.b: "region/exempt hàng Protocols của 22 màn khớp 4 hàng thêm". The rows exist in the fixture but not on these mockups, so this is a legitimate exempt (D46) and does not conflict with deleting the masks.

### P2-2 · CONTEXT AC-05.d–e (:113–114), AC-09.c–d (:149) vs Goal (:27), scope (:11), D2, Luật trích (:395) · PAC and resolver-routed proxy for `mqtt(s)://` are claimed but no clause tests them
**Wrong.** Goal, scope and D2 promise "proxy CONNECT, PAC, NO_PROXY, CA … như mọi request" for the new transport. Luật trích (:395) says "AC-05/AC-09/AC-20 chứng minh chúng". But:
- The only "proxied" clauses (AC-05.d, AC-09.c, AC-09.i) use the per-request `settings.proxy`. In `connect::open` that override bypasses the resolver (`crates/http/src/connect.rs:57-63`).
- The resolver branch (`opts.proxy.route(&http_url(url))`, i.e. Env/System/Manual/PAC modes) is only exercised for the bypass direction (AC-05.e NO_PROXY).
- `http_url` (`crates/http/src/lib.rs:216`) only maps `ws`/`wss`. `mqtt` is not a special scheme, so it cannot be mapped there. If `stream_connect` ever hands the resolver the raw `mqtt://` URL, the Env mode (`HTTP(S)_PROXY` keyed by scheme) and PAC would silently return DIRECT. No clause would catch that, and it is the corporate-proxy demo path.

**Fix.** Add AC-05.j (T2): "proxy mode Manual (`proxy_url` = proxy local) và PAC (`FindProxyForURL` trả `PROXY 127.0.0.1:<pp>`) → proxy ghi `CONNECT 127.0.0.1:<p> HTTP/1.1` cho `mqtt://` và `mqtts://`; PAC nhận URL `http://127.0.0.1:<p>/` / `https://…`". Add AC-09.k (T7, through the Settings proxy mode, not `settings.proxy`): "`Sensors` với proxy mode Manual → proxy ghi `CONNECT`, phiên `Open`". Use the existing PAC helpers of `crates/http/tests/proxy.rs` / `engine/tests/network.rs`. Also reword Luật trích :395 so it names the clauses that prove PAC.

### P2-3 · CONTEXT AC-16 (:65) + AC-16.g (:211) / PLAN T1 (:18), T11 (:38) · AC-16.g is assigned to T11, but T1 implements it and T11 cannot touch the file
**Wrong.** AC-16.g ("chữ en `run-kind_skipped` nêu HTTP, GraphQL và SOAP") lives in `locales/*/errors.ftl` (`en:354`, `vi:330`). D27 makes that file T1-only, and T1's description already writes it ("chữ mới `run-kind_skipped`"). Yet AC-16's "Task nguồn" is T11 only. T1's `Mệnh đề` (AC-01…AC-04, AC-22.g, AC-25.b) and `[AC:]` leave AC-16.g out, while T11 lists `Mệnh đề: AC-16.a–g`. Result: T11's red test for .g is already green when `engine_red` runs (T1 landed first), so the red guard trips. And if the text is wrong, T11 has no file in which to fix it.

**Fix.** Move AC-16.g to T1. Add `AC-16.g` to T1's `Mệnh đề` and `AC-16` to its `[AC:]`, and change T11 to `Mệnh đề: AC-16.a–f`. Set AC-16's Task nguồn to `T1, T11`, with verify for .g = `cargo test -p sendrook-engine --test codes_m4c m8b::` (or the i18n step).

## P3 — nits

### P3-1 · CONTEXT AC-23.c (:261), AC-23.h (:266) vs discuss N4, D11, demo "Send → XML response" · two N4 UI promises have no UI clause
N4/D11 promise two things that no UI clause checks:
- **"Load WSDL… URL/file".** AC-20.g tests the file path in the engine only. AC-23.c only exercises a URL.
- **Response "XML pretty".** The ROADMAP demo ends on "Send → XML response". AC-23 checks the `request_send` call and the Fault card, but never the 200 XML body in the response pane.

**Fix.** Extend AC-23.c with "ví dụ: `soap-wsdl` = `wsdl/currency.wsdl` + `soap-wsdl-load` → `soap_operations` với `draft.soap.wsdl` = đường dẫn đó". Add AC-23.k (T19): "response 200 `text/xml` envelope `ConvertCurrencyResult` → body hiện XML định dạng (chế độ XML của `ResponseViewer`), không `soap-fault`". The data is already in Fixture GUI › SOAP.

### P3-2 · ROADMAP :78 (contract M8B → M9) · it omits public surface that later phases call
The line names the model types and IPC command names but leaves out:
- `MqttPublish`, `MqttSubscribe`, `MqttVersion` (all in `M8B_TYPES`, used by `session_publish`/`session_subscribe`);
- the engine API `SessionHandle::{publish, subscribe, unsubscribe}` and `Engine::{soap_operations, soap_envelope}`;
- the `soap.fault` warning `Diagnostic {code, reason, detail}` that CLI, report and history consume.

M12 (AI/MCP server driving requests) and M9 would build on these. **Fix:** add them to the line, in the same style as the M8A → M8B line, which names `SessionHandle::emit`.
