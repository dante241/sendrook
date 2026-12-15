# M9B plan review 1: lens `source` (UC51 coverage, AR-132, D1–D30, verbatim quotes, M10+ boundary, demo, NEEDS-CONFIRM)

Reviewed 2026-12-15 at HEAD `74b1cc08`. The only change since `M9B_BASE` `dfa54b0f` is the plan commit (docs only), so every code claim made against `dfa54b0f` still holds.

Sources read:
- `REQUIREMENTS.md` UC51 (:119) and UC35 (:64).
- `ROADMAP.md`: the M9B line (:35), the M10–M13 lines (:36–39), the "M9A → M9B" contract (:80) and the decision log (:110).
- `ARCHITECTURE.md` (all AR rows plus the Layering paragraph at :47).
- `research/scout-{engine,ui}.md`.
- M9A `M9A-CONTEXT.md` (D3, D10, D17, D36, NEEDS-CONFIRM), `M9A-VERIFICATION.md` and `research/plan-review-1-source.md`.

Code checked:
- `crates/engine/src/{error.rs,sensitive.rs,load/parse.rs,oauth2.rs,examples.rs,spec_sync.rs}`
- `crates/import/src/openapi.rs` (`Resolver`, `media_example`, `generate`)
- `crates/spec/src/{sync.rs,link.rs,fixture.rs}`
- `crates/model/src/{example.rs,user.rs,lib.rs}`
- `app/src-tauri/capabilities/{default,apidesign}.json`
- `app/ui/src/dev/fixture.test.ts`
- `docs/design/sendrook-ui/source/ApiDesign.dc.html`
- `docs/knowledge/modules/cli.md`

**Verdict: NEEDS-FIX.** 1 P1 · 3 P2 · 5 P3.

## What holds up (checked, no finding)

**Verbatim quotes.** A shell loop compared every `### Luật trích` row with `ARCHITECTURE.md`. All 23 AR rows and the Layering row match byte for byte. Every AR id in a Nguồn cell is quoted. AR-82 appears only inside the AR-132 quote. AR-86 is cited only in the plan's Review dimensions (P3-5).

**UC51 and ROADMAP text.**
- The UC51 text in Requirement scope matches `REQUIREMENTS.md:119` word for word.
- The ROADMAP M9B quote matches `:35`.
- The `:80` contract quote matches ("mock đọc operation + example từ đây, không resolver thứ hai"). `Resolver::examples` extends the single resolver; it does not add a second one.

**Code facts the ACs depend on hold at HEAD:**
- The reused codes exist in `error.rs`: `spec.not_found`, `spec.path_invalid`, `spec.syntax`, `spec.not_openapi`, `spec.version_unsupported` and `engine.no_workspace`.
- `sensitive::QUERY` has `token` and `access_token`, so AC-15.d holds.
- `parse_error_rate` accepts `5%`.
- `default.json` has 174 permissions.
- `CURRENT_FORMAT_VERSION = 10`.
- `Resolver::example` gives the first example only, and `generate` turns a string into `"string"` and an integer into `0`. So `{"id":0,"name":"string"}` and `[{"id":0}]` are right.
- `Example` stores no request (D22 is honest).
- `PETS_V1` has `title: Pets API`, which matches AC-18.b.
- `spec_sync` makes `baseUrl` from `servers[0]` (`import/openapi.rs:73`), which matches the AC-20 demo.
- `MOCK_USERS_V2` adds exactly 9 lines, giving 5 → 6 operations.

**UC51, part by part:**

| UC51 part | Covered by |
|---|---|
| server built from OpenAPI | AC-10, AC-19.a |
| server built from examples | engine API only, AC-19.d (see P1-1) |
| method + path + query/header matching | AC-03, AC-05, AC-19.f |
| latency / error simulation | AC-08, AC-13, AC-14, AC-22.a/b, AC-29 |
| default `127.0.0.1` bind | AC-12.a, AC-18.d, AC-22.f, gate `app-binds-loopback` |
| on/off from the app | AC-27.d, AC-28.c |
| on/off from `sendrook mock` | AC-21 |

Every item in the ROADMAP line has an AC: Prefer (AC-07), body generated from schema (AC-06.c, AC-07.d), traffic log (AC-15, AC-30), ApiDesign window and CLI (AC-21–AC-28), and "cần M2 (example)" (AC-19).

**Demo is reachable.** "viết spec → mock chạy → collection gọi được mock" is AC-20 (engine pipeline, which AR-04 makes equal to the GUI). The GUI half is AC-28.c, AC-24.d and AC-18.d (toggle → `mock_server_create` → `mock_start_saved` → real bind).

**No M10+ drift.**
- M10 (git), M11 (plugin/theme/template), M12 (AI + MCP server, UC61) and M13 (distribution) are untouched.
- The AR-132 Settings toggle is deferred, not built.
- `format_version` stays 10.
- No npm packages and no Cargo names are added.

**NEEDS-CONFIRM 1 and 3–9** each map to the D-row they cite (D7, D8/D15, D18, D22, D4, D17, D1, D9). Each has a working default with clauses behind it. NC 3 is a genuine departure: `docs/knowledge/modules/cli.md` gives Ctrl-C = 130 for `send`/`run`/`load`.

---

## Findings

- **P1-1** · scope table "hoặc chỉ example của một collection … CLI là lối vào chính", Chuyển phase "CLI cho nguồn collection" vs › CLI `sendrook mock <SPEC_PATH> [--collection]`, AC-22.c, D8 · UC51 "dựng server giả từ example (UC35) **hoặc** OpenAPI" has no user-facing path for the examples-only case:
  - **Evidence:**
    - The `SPEC_PATH` positional is required, and it must sit under `specs/` (otherwise `spec.path_invalid`).
    - `--collection` only replaces the linked collection of a *spec* source (`MockDef.collection`; AC-22.c still passes `specs/users.yaml`).
    - `mock_server_create(spec_path)` and IPC `mock_start({id})` only ever create a `Spec` source.
    - So `MockSource::Collection` (AC-19.d) is reachable from tests only. The scope table and Chuyển phase claim the CLI covers it, which is false.
    - scout-engine §4 proposed `sendrook mock <PATH>`, where a collection dir → `MockSource::Collection`. D8, tagged "auto-decided via scout", narrowed this without saying so.
  - **Fix:**
    - In › CLI and D8: `sendrook mock [SPEC_PATH] [--collection <NAME_OR_ID>]`. Only `--collection` → `MockSource::Collection` (no spec, reload on `WorkspaceEvent`). Neither → exit 2 (clap usage).
    - Add AC-22.g (T10, T0a `mock.rs`): scenario E, `sendrook mock --collection "Users API" --port 0 --format json` → `listening` with `"operations":0,"examples":3`; `GET /health` + `X-Probe: on` → 200 `ok`; `GET /users/42` → 404.
    - Add NEEDS-CONFIRM 10: "GUI does not create an examples-only mock (CLI only)".
- **P2-1** · AR-132, D5, NEEDS-CONFIRM 2, Luật trích note · the CLI breaks AR-132 ("mở ra mạng ngoài phải bật rõ trong Settings"), and NC 2 asks the wrong question:
  - **Evidence:**
    - `--host 0.0.0.0` exposes the mock with only a stderr warning; no Settings opt-in is involved.
    - The engine accepts any `MockDef.host`, again with only a warning (AC-12).
    - scout-engine §3 proposed an AR-132 gate in the engine: user setting `local_servers.allow_network`, otherwise `mock.network_disabled`. CONTEXT drops it with no D-row saying why.
    - NC 2 asks only "có cần thêm nút Settings … ở phase sau không". It never states that M9B ships a network-exposing path that bypasses Settings.
  - **Fix (either one):**
    - (a) Reword NC 2 to "CLI `--host` mở mạng ngoài không qua Settings: lệch AR-132 (scout đề xuất `local_servers.allow_network` + `mock.network_disabled`, bỏ ở M9B)", and add a D5 sentence explaining why the gate was dropped.
    - (b) Drop `--host` from M9B, so every bind is loopback and AR-132 is met in full. Delete AC-12.c's non-loopback path, AC-22.f's `--host` part and `mock.network_exposed`.
- **P2-2** · AC-12 row vs AC-12.a–c · the row says "mock bind host không loopback → `MockInfo.warnings` có `mock.network_exposed {host}`", but no clause covers it:
  - **Evidence:**
    - AC-12.a is loopback, AC-12.b tests the pure function and AC-12.c is a bind failure.
    - Under the Fixture chung rule ("chỉ `127.0.0.1`"), a non-loopback bind can never succeed in a test. So the AR-132 "hiện cảnh báo" behaviour of a *running* exposed mock (and of the CLI `listening.warnings`) is never proven.
  - **Fix:**
    - Add AC-12.d: "`host "0.0.0.0"`, `port 0` → `MockInfo.warnings == [mock.network_exposed {host: "0.0.0.0"}]`, stopped at once". Add a Fixture chung exception: "trừ AC-12.d".
    - Alternatively, delete the sentence from the AC-12 row. If P2-1 (b) is taken, the point goes away.
- **P2-3** · NEEDS-CONFIRM 2 / Chuyển phase row "nút Settings … phase sau, cùng MCP server" · the deferral has no home:
  - **Evidence:**
    - The MCP server is M12 (UC61 :129, ROADMAP :38).
    - Neither the M12 line nor UC61 mentions a network toggle, and UC61 says "chỉ lắng nghe local".
    - So "cùng MCP server" names a phase that will not pick this up.
  - **Fix:** name the target in the row ("M12, thêm vào dòng ROADMAP M12 khi ship M9B"), or write "không làm (chờ user, NC 2)".
- **P3-1** · D8 "Ctrl-C dừng sạch exit 0 (auto-decided via scout)" · scout-engine §4 recommended **130** for consistency. The 0 is the writer's D15 choice. **Fix:** in D8, write "exit 0 (D15, khác scout)", or re-tag it.
- **P3-2** · AC-16 row "lưu/xoá example … `examples` cập nhật" vs AC-16.e (delete only) · saving a new example while the mock runs is never tested (D28). **Fix:** extend AC-16.e: "rồi `example_save` lại `up` → `Changed.examples` 2 → 3, `GET /v1/health` + header → 200".
- **P3-3** · NEEDS-CONFIRM 9 vs AC-27.d, and "Nguồn đã đọc" › Thiết kế "không artboard cho … tạo/xoá mock" · the artboard has no context menu (`ApiDesign.dc.html:26–28`, 0 matches for `contextmenu`/`Delete`), so Start/Stop/Delete on a row is an undrawn state. NC 9 does not list it. **Fix:** add "menu ngữ cảnh Start/Stop/Delete của hàng Mock servers" to NC 9.
- **P3-4** · › CLI "không có workspace → `engine.no_workspace`" vs scout-engine §4 "Outside any workspace the mock serves the spec alone" · `sendrook mock some.yaml` outside a workspace is cut, and neither Chuyển phase nor "Không làm" mentions it. UC51 does not require it. **Fix:** add a Chuyển phase row "UC51 › `sendrook mock` cho spec ngoài workspace | không làm | D8".
- **P3-5** · PLAN Review dimensions "spec path qua `read_spec` … — AR-86" · AR-86 is cited but not in `### Luật trích`. **Fix:** quote AR-86 verbatim (ARCHITECTURE :175), or drop the citation.
