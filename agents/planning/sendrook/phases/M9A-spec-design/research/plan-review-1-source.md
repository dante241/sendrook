# M9A plan review 1: lens `source` (match with sources, UC54 coverage, M9B boundary, NEEDS-CONFIRM)

Reviewed 2026-12-15 at HEAD `cee25eeb`. Sources read: `REQUIREMENTS.md` UC54 (:122), UC51 (:119), UC35 (:64); `ROADMAP.md` M9A line (:34), contract "M9A → M9B" (:80), decision log (:110); `ARCHITECTURE.md`; `PROJECT.md`; `../M9-api-design/research/scout.md` §1–5; `research/scout-{engine,ui}.md`; M8B review and converge precedent. Code checked: `crates/import/src/openapi.rs`, `crates/engine/src/{ops,watch,lib}.rs`, `app/src-tauri/src/windows.rs`, `app/src-tauri/src/commands/import.rs`, `app/src-tauri/tests/acceptance_m4/main.rs`, `app/ui/src/lib/{stores/workspace.ts,components/sidebar/Sidebar.svelte}`, `tools/fidelity/{screens.json,compare.py}`, `app/src-tauri/capabilities/default.json`, `Cargo.lock`. External: Spectral `docs/reference/openapi-rules.md`, spec.openapis.org.

**Verdict: NEEDS-FIX.** 2 P1 · 4 P2 · 7 P3.

## What holds up (checked, no finding)

- **Verbatim quotes.** A script (`/tmp/m9a-review/quotes.py`) compared every `Luật trích` row with `ARCHITECTURE.md`. All 27 rows match. The only byte difference is AR-22 `` `\|` ``, which is the escape a markdown table needs; it renders the same. Every AR id in a Nguồn cell is quoted, and every quoted AR is cited. The §13 budget "Load workspace 5.000 request < 500 ms" is real (ARCHITECTURE :202).
- **Other quotes.** The UC54 text in Requirement scope matches `REQUIREMENTS.md:122` word for word. The ROADMAP M9A quote matches `:34` (italics dropped). The line numbers 122/119/64 are correct.
- **Prior decisions cited.** M4R D45/D46, M7A-D67/D68, M8A-D17, M8B-D12/D14/D17/D22 and M7B-D48 exist with the meaning claimed. The `Cargo.lock` claims hold (`boon` 0.6.1, `granit-parser` 2.1.0). `default.json` has 173 permissions now, so 174 is right. The reused codes `engine.no_workspace`, `engine.undo_expired` and `vars.stale_revision` exist (`error.rs:452,457,493`).
- **UC54 coverage, part by part.**
  - Editor: AC-23, AC-24, AC-25, AC-26.
  - Spectral-style lint: AC-06–AC-12, AC-27, AC-28.
  - Docs preview: AC-13, AC-29.
  - Generate: AC-14, AC-30.b.
  - Sync on spec change: AC-15–AC-21, AC-30.
  - Each part (a)–(f) of M9 scout §1 has clauses. The ROADMAP demo (1 error, 2 warnings → Sync creates/updates) is covered by AC-06 and AC-14/AC-15.
- **Fixture numbers.** I recomputed the `USERS_SPEC` positions: 12:7–12:14, 25:7–25:16 and 28:5–28:13 all match. Walking the rule table over `PETS_V1`/`V2`/`V3` and the `spec_create` skeleton gives 0 errors and 0 warnings (the skeleton has 1 hint). That is consistent.
- **Scout recommendations carried over:**
  - boon reducer steps 1–4.
  - `schema-base` for 3.1, and the empty loader.
  - `from_value` unchanged plus `generate`, so goldens stay as they are.
  - FNV-1a, not `DefaultHasher`.
  - The watcher split, and `watch::ignored` unchanged (M9B `mocks/`).
  - The three ways to match a request.
  - Orphans unchecked by default.
  - `Entry::Sync` with the stale check.
  - CLI out of scope.
  - Swagger 2 listed but not synced.
  - The bridge for ⌘S/undo.
  - `lineNumberMarkers` gutter.
  - Exempt boxes instead of phase masks.

  Deliberate improvements over the scouts are recorded in D-rows: `SyncUndone` instead of a bare tree; `spec_lint(text)` without a path (D21); Keep Mine uses the event revision instead of `None`.
- **M9B boundary.** No AC builds mock DOM, mock IPC or the CLI. M9B has room to grow:
  - sidebar sections;
  - `capabilities/apidesign.json` can be extended;
  - mock areas are `exempt` with reason `M9B (UC51)`;
  - `workspace::watch::ignored` is untouched;
  - examples from the spec are written (AC-14.d);
  - the ROADMAP :80 contract names every item M9B needs.
- **NEEDS-CONFIRM 1–7 and `[manual]` AC-23.h / AC-32.e are legitimate.** Each one either has no artboard (Save button, Docs, Sync sheet) or makes a design choice the user owns (hint counts, fixed severities, opening points, comment = stale, demo text ≠ artboard). Each has a working default with clauses behind it, so none of them avoids work. Native menu accelerators and window chrome cannot be observed by scripts (M8B precedent). The `Chuyển phase` rows cut nothing that UC54 itself asks for. P2-3 below is the one undeclared cut.

---

## P1: a task fails its own verify

### P1-1 · CONTEXT AC-15 (row, "Ví dụ") / AC-15.h · `unchanged 2` after the default commit contradicts the contract; the correct value is 3
**Wrong.** After the default commit of scenario S (include = every `add:`/`upd:`/`mov:`, `theirs []`), the collection holds:
- `All pets`: params taken from the spec; the name conflict was kept with base = spec hash, per **Khoá của plan**: "Xung đột giữ của mình vẫn ghi base = hash của spec".
- `Get pet`: headers conflict kept, base = spec hash.
- `Delete pet`: just added and stamped (AC-15.f says it exists).
- `Create pet`: orphan.

A new preview then finds nothing to do for `All pets`, `Get pet` and `Delete pet`: theirs = base for every group. So `unchanged` = 3 and `orphaned` = 1. `unchanged` counts requests only; AC-18.a gets 3 for 3 imported requests. AC-15.h pins `unchanged 2`. The T8 lib test (`sync::`), the T10 runner test (`spec_sync::`) and T0a `sync.rs` all assert 2, so a correct planner fails `engine_verify`. An implementer who makes the test pass has to break the "kept conflict ⇒ base = spec hash" rule or skip the new request.

**Fix.** In the AC-15 row "Ví dụ" and in AC-15.h, write: "preview ngay sau commit → `added 0`, `updated 0`, `conflicts 0`, `moved 0`, `orphaned 1`, `unchanged 3` (`All pets`, `Get pet`, `Delete pet`)".

### P1-2 · GATE `apidesign-mock-exempt` · reads `exempt` inside `regions`, but `screens.json` and `compare.py` keep `exempt` on the pair
**Wrong.** The step computes `[b for i in (…) for r in p[i].get("regions", []) for b in r.get("exempt", [])]`. In `tools/fidelity/screens.json`, `exempt` is a top-level key of a pair: 39 pairs have one, and 0 regions carry `exempt`. `compare.py:219` reads `pair.get('exempt', [])`. So when T17 writes the exempt boxes correctly, the step prints `0` and fails `assert len(e) >= 6`, which makes AC-34.a fail. If T17 nests them under a region to satisfy the gate instead, `compare.py` ignores them, the mock areas count as "outside every region and not exempt", and AC-32.b fails.

**Fix.** Use this step body:
`python3 -c 'import json; p = {x["id"]: x for x in json.load(open("tools/fidelity/screens.json"))}; e = [x for i in ("apidesign-light", "apidesign-dark") for x in p[i].get("exempt", []) if x.get("reason", "").startswith("M9B (UC51)")]; print(len(e)); assert len(e) >= 6, "mock areas need exempt boxes in both pairs"'`
AC-32.c should say the exempt entries sit at pair level with a reason starting `M9B (UC51)`.

## P2: should fix

### P2-1 · CONTEXT AC-24.a, AC-25.b, AC-26.a, AC-30.f/j vs UC54 "đồng bộ khi spec đổi", D5 (badge), scout-ui §4 · in-app edits never refresh `spec_list`, so the "spec changed" badge and the sidebar count go stale
**Wrong.** Both the `spec-sync-badge` (AC-30.j) and `spec-row-count` (AC-24.a) come from `spec_list`. The only clause that re-reads the list is AC-26.g (an event for *another* spec). The main path is the user editing the open spec in the app. That path saves through `spec_save`, and the app's own save raises no `SpecChanged` (AC-05.e). So after an edit the linked collection is stale on disk (AC-21.b), but the badge never appears. Similarly, after `spec_sync_commit` or `spec_sync_undo` (AC-30.f), the badge stays on. Fixing the one error also leaves the sidebar showing `3` while the toolbar says `0 errors`. scout-ui §4 recommended that "the open spec's row and toolbar use the live `spec_lint` counts"; CONTEXT dropped this without a D-row. M9 scout §3 makes the badge the way UC54's "sync when the spec changes" reaches the user.

**Fix.** Add AC-24.h (T12, testing the store) plus AC-30.k (T16):
- after a successful `spec_save`, `spec_sync_commit` or `spec_sync_undo`, and after `spec://changed` for the open spec, call `refreshSpecs()` (one `spec_list`);
- the open spec's `spec-row-count` = `errors + warnings` of the live `lint`.

Example for the test: the fake `spec_list` returns `stale: false`, then `stale: true` after `spec_save` → `spec-sync-badge` becomes visible without any event.

### P2-2 · CONTEXT AC-14–AC-20 / AC-22 vs scout-engine §6, AR-25 · a sync commit or undo from the ApiDesign window never reaches the main window
**Wrong.** Engine writes go through `Engine::write` (`ops.rs`), which only `publish`es the index. The watcher reload then finds an equal model and returns before sending (`watch.rs`: `if ws == s.workspace && deleted.is_empty() { return vec![] }`). The main window updates its tree only on `workspace://changed` (`Sidebar.svelte:138`, `stores/workspace.ts:197`).
- Import gets that event (it publishes vars) and has a pin for it: `acceptance_m4 ac14_a_import_preview_then_commit_emits_workspace_changed`.
- scout-engine §6 counts on "+ the existing `workspace://changed` after a commit".
- ApiDesign is the first secondary window that writes collections, yet no M9A clause makes `spec_sync_commit`/`spec_sync_undo` emit it.

Result: the new `Pets API` collection and the updated requests of the ROADMAP demo do not show in the main window. An open draft of a synced request is not marked `ChangedOnDisk`, so saving it later overwrites the sync silently, against AR-25 ("không tự đè").

**Fix.** T10:
- After commit and after undo, send `WorkspaceEvent { changed: created + updated, removed: deleted, conflicts: (open drafts among updated, ChangedOnDisk), ..vars_event(s) }` on `self.events`.
- Clause AC-20.e (engine, `subscribe()`): after commit → one event whose `changed` contains the ids of `List pets` and `Delete pet`.
- Clause AC-22.g (app, T11 `spec_ipc`): after `spec_sync_commit` from the ApiDesign window, the main window gets `workspace://changed` (listener confirmed alive by probe first).

### P2-3 · CONTEXT AC-07 / AC-07.f vs UC54 "OpenAPI 3.x" · OAS 3.2 is rejected without a scope record, and doc/sync disagree with lint
**Wrong.** UC54 says "editor OpenAPI **3.x**". OAS 3.2.0 was published 2025-09-19 (3.2.1 since; spec.openapis.org/oas), and Spectral's `oas` ruleset covers v3.2. AC-07.f makes `openapi: 3.2.0` a `spec.version_unsupported` error. That narrows UC54, but it is not in "Không làm ở phase này", `Chuyển phase` or NEEDS-CONFIRM. Meanwhile the importer accepts any `3.` version (`crates/import/src/openapi.rs:53`), so `generate`/`sync::plan` would accept a 3.2 spec that lint rejects. AC-13.f and AC-19.d only pin Swagger 2, so `doc` and preview behaviour for 3.2 is undefined.

**Fix (recommended: record it).**
- Add a `Chuyển phase` row: "UC54 › OpenAPI 3.2 | không làm | M4-D 3.0/3.1; schema 3.2 + `additionalOperations`/`query` để sau".
- Add NEEDS-CONFIRM 8 with the same default.
- Extend AC-13.f and AC-19.d: "`openapi: 3.2.0` → `spec.version_unsupported {version: "3.2.0"}`" for `doc` and `spec_sync_preview`, so all three agree.

(Alternative: embed `oas/3.2/schema-base`, 2020-12 like 3.1, as `Dialect::V32`, and move the AC-07.f boundary to `3.3.0`.)

### P2-4 · CONTEXT AC-25.d, AC-23.d vs AR-25, scout-ui §3 risk · the "flush on close" promise has no Rust side; the ApiDesign window is destroyed with its buffer
**Wrong.**
- `windows.rs:1642` `close_requested` emits `window://close-requested` only when `unsaved_only_in(label)` (unsaved *request drafts*) is non-empty. Otherwise `discard` destroys the window. An ApiDesign buffer is UI-only, so the real window closes at once.
- AC-23.d companions are `destroy()`ed (`windows.rs:1507–1517`, `1594–1599`), so no close event fires there either.

What is lost: up to 800 ms of typing, or *every* edit made while the changed-on-disk bar has paused autosave (AC-26.f). The AC-25.d UI test passes on a faked event, so the AC is met on paper while the behaviour is missing. The T11 contract (`windows.rs`: prefix, kind, spec, open, companions, Focused) does not touch `close_requested`. scout-ui §3 named this exact loss as the reason for autosave.

**Fix.**
- Add to Hợp đồng › IPC `windows.rs`: "`close_requested`: nhãn `apidesign-*` luôn emit `window://close-requested` (payload `[]`) và chờ `window_close`; `companions_left_by` gửi cùng sự kiện cho cửa sổ ApiDesign và đóng sau `window_close` (hạn 2 s)".
- Add clause AC-23.i (T11, `windows_support/apidesign.rs`): "close request on `apidesign-*` → that window gets `window://close-requested`, still open until `window_close`".
- If losing the buffer is accepted instead, record it as NEEDS-CONFIRM, and stop AC-25.d from promising it.

## P3: nits

### P3-1 · CONTEXT "Nguồn yêu cầu đã đọc" › PROJECT.md · two cited lines are not in PROJECT.md
PROJECT.md Key Decisions has no "2026-12-15 tách M9 → M9A/M9B" row and no "trần ~40 AC/phase" text (grep: no `M9A`/`M9B`, no `~40`). Both live in the ROADMAP decision log (`ROADMAP.md:110`, and the split lines :105–108). **Fix:** cite `ROADMAP.md:110`, or add the row to PROJECT.md in the same commit as the CONTEXT.

### P3-2 · CONTEXT › Luật lint header "`rule` = tên Spectral `oas` nếu có" · the schema rule name and two severities deviate silently
- Spectral's schema rule is `oas3-schema` (`openapi-rules.md`), not `oas-schema`.
- `path-declarations-must-exist` is `warn` in Spectral (the plan has E), and `info-description` is `warn` (the plan has H).

**Fix:** rename `oas-schema` → `oas3-schema` everywhere (table, AC-07.b/d/e, T5/T6). Note in D3 or NEEDS-CONFIRM 4 that these two severities differ from Spectral's defaults on purpose.

### P3-3 · CONTEXT D1 vs AC-04.e / › Workspace `create_spec` · file name shape conflicts
D1 says new specs are `specs/<slug>.openapi.{yaml,json}`. AC-04.e and the contract say `specs/<slug>.yaml` (`users-api.yaml`), as scout-engine §1.1 does. **Fix:** D1: "tạo mới `specs/<slug>.yaml`; list nhận mọi `*.yaml|yml|json`".

### P3-4 · CONTEXT AC-26.e · "Keep Mine" after a failed save has no revision to send
AC-26.c uses "revision của sự kiện". On the AC-26.e path (`spec_save` → `spec.changed_on_disk`), no event has arrived yet, and scout-engine §1.2 recommended `expected: None`. **Fix:** in AC-26.e, write "Keep Mine dùng revision của `spec://changed` mới nhất cho path đó; chưa có → `spec_read` lấy revision rồi `spec_save`".

### P3-5 · CONTEXT AC-23 row vs AC-23.f and › IPC · wrong IPC argument shape
The row says `window_open_api_design({spec: null})`. AC-23.f and the IPC contract say `{open: {spec: null}}`. **Fix:** the row should read `{open: {spec: null}}`.

### P3-6 · CONTEXT D5 "không bao giờ đụng … biến" · no clause covers variables other than `baseUrl`
Scenario S has only `baseUrl`, and AC-15.g/AC-20 never check another variable. **Fix:** add collection variable `token = abc` to scenario S, and to AC-15.g: "`token` giữ nguyên sau commit và sau undo".

### P3-7 · CONTEXT › Model `SyncPlan.warnings` vs AR-91 · importer warnings from `generate` can be dropped
AR-91 says "Không bỏ qua im lặng". `generate(v).imported.warnings` (`import.auth_unsupported`, `import.server_ignored`, `import.external_ref`; `crates/import/src/openapi.rs:222,275,691`) is not said to reach `SyncPlan.warnings`, so the sheet (AC-30.i) only ever shows `spec.sync_*`. **Fix:** in Hợp đồng › Crate `Planned.warnings`, state that the importer warnings come first; add AC-14.h: "operation có `security` kiểu `openIdConnect` → `SyncPlan.warnings` có `import.auth_unsupported`".
