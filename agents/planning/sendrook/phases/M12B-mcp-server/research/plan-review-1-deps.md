# M12B plan review 1 — lens: deps (Phụ thuộc đúng · Nghiệm thu · Skill đúng)

Verdict: **NEEDS-FIX** (4 P1, 7 P2, 3 P3)

Method: I parsed every `[file:]`/`[depends:]` in M12B-01-PLAN.md and took the transitive closure. For each pair of tasks
that can run at the same time, I checked for path-prefix overlap the way the engine does (`overlaps()` in
`~/.omp/agent/extensions/ckit-engine.ts:249-258`: equal path, or one is `<other>/…`). I also checked D20's own rule for
running in parallel ("crates disjoint and neither is a dep of the other, or Rust ‖ UI"). Then I looked up each symbol the
tasks touch (rg / codegraph at HEAD `31b03e9d`) to find files a task must edit but does not list. All line numbers below
are the unfolded file.

## Findings

### F1 [P1] T9 ‖ T10 and T9 ‖ T11 break D20: the app builds the crate T9 is editing (PLAN l.4, T9 l.31, T10 l.33, T11 l.35)
T9 edits `crates/mcp-server/src/bridge.rs`, and since T3 `sendrook-app` depends on `sendrook-mcp-server`. T10 and T11 run
`cargo test -p sendrook-app …` and `cargo clippy -p sendrook-app --all-targets … -D warnings` in the same checkout. Both
compile whatever state T9's `bridge.rs` is in at that moment, so they go red for no reason of their own. That costs retries
and can trip the 3-identical-failures guard. PLAN l.4 states the rule ("không crate nào là dep của crate kia"), but the
graph breaks it: both T9 and T10 depend only on T8.
Fix: split T9.
- T9a: `bridge.rs` + `bridge/tests.rs`, `[depends: T8]`.
- T9b: `crates/cli/**`, `cli.ftl`, `run_cli/**`, `[depends: T9a]`.
- T10 (or at least T11) depends on T9a. Then T9b ‖ T10/T11 is legitimate, because app and cli do not depend on each other.

### F2 [P1] `crates/platform/src/lib.rs` must change, no task owns it, and two parallel tasks need it (CONTEXT l.309, T9 l.31, T10 l.33)
CONTEXT › App says "`SecretStore` re-export ở `sendrook_platform`", but HEAD does not do this:
- `crates/platform/src/lib.rs:9` re-exports only `SecretStores`.
- `secrets.rs:13` imports `SecretStore` and `UnavailableStore` privately.

`allowed()` forbids app → storage and cli → storage (`crates/engine/tests/layering.rs:211-220, 253-263`). So:
- T10 cannot name `Arc<dyn SecretStore>` in `McpAppOptions`.
- T9 cannot build `UnavailableStore` for `SENDROOK_SECRET_STORE=none`. `keychain()` at `secrets.rs:260-265` ignores the env var.

Both tasks would add the same line to a file neither of them lists, at the same time.
Fix: T3 adds `pub use sendrook_storage::{SecretStore, UnavailableStore};` to `crates/platform/src/lib.rs`. List the file in
T3 and write the line into CONTEXT › Pin.

### F3 [P1] T0 cannot finish the app suite on the T3 skeleton, and T10's directory entry blocks T10 while T0 runs (T0 l.14, T10 l.33, CONTEXT l.309)
The app fixture "Máy E" (`AppOptions.mcp = McpAppOptions {…}`) and `ipc.rs` (AC-23–AC-25) need types that T10 creates, not
T3. Also, T10's `[file:]` contains `app/src-tauri/tests/`, which is a prefix of T0's
`app/src-tauri/tests/acceptance_m5a/m12b/`. While T0 is in_progress, `engine_ready` refuses T10, which is on the critical
path. That leaves the tester two bad outcomes:
- Wait for T10, which deadlocks.
- Mark T0 done with `ipc.rs` and the app half of `support.rs` not `mod`ed. Then the AC-23–25 acceptance tests never
  compile. The gate step `accept-app` (`m12b::`) still passes, because nothing checks for each file.

Fix:
(a) In T10, replace `app/src-tauri/tests/` with the concrete AppOptions sites:
- `acceptance_m1/main.rs`, `acceptance_m1b/main.rs`, `acceptance_m2/main.rs`, `acceptance_m3/main.rs`, `acceptance_m3b/main.rs`
- `acceptance_m4/main.rs`, `acceptance_m4b/main.rs`, `acceptance_m4c/support.rs`
- `acceptance_m5a/m6b/windows.rs`
- `contract.rs`, `cookies_ipc.rs`, `detach_draft.rs`, `history_ipc.rs`, `ipc.rs`, `menu.rs`
- `run_ipc/loadtest_window.rs`, `run_ipc/monitors/fresh.rs`
- `windows.rs`, `workspaces.rs`

(b) Split T0:
- T0a `[depends: T3]` covers everything except the app IPC part.
- T0b covers app `ipc.rs` plus the app-build helper, `[depends: T10]`.
- TZ depends on both.

(c) Add a GATE step for each acceptance file, e.g. `m12b::ipc::` piped through `rg '^running [1-9]'`, so a file that is
not `mod`ed fails TZ.

### F4 [P1] T12 and T13 verify T0's UI tests, but neither depends on T0 (T12 l.37-38, T13 l.39)
- T12's verify runs `tests/acceptance/m12b/{card,activity,ask}.test.ts`.
- T13's verify runs `m12b/{settings,i18n}.test.ts`.

The only link to T0 is the prose "(đợi T0)" on l.38. T12 `[depends: T10]` becomes ready as soon as T10 is done, and its
verify fails with "no test files found".
Fix: T12 `[depends: T10, T0(a)]`. T13 then inherits it through T12.

### F5 [P2] T2's own verify cannot pass, and it moves 4 `ac09_f` tests when there are 5 (T2 l.17, CONTEXT l.244/l.286/D21 l.392)
- The verify step `! rg -q '\bmask_leaks\b' crates` matches the doc comment at
  `crates/engine/tests/acceptance_m5a/m12a/mod.rs:36` ("`context::mask_leaks` is crate-private"). That file is not in
  T2's `[file:]`. The gate step `no-mask-leaks-left` matches it too.
- `crates/ai/src/context/tests.rs` has **5** `ac09_f_*` tests (lines 10, 18, 24, 33, 42). T2, D21 and AC-32.c say 4, so a
  literal move drops one.

Fix: add `crates/engine/tests/acceptance_m5a/m12a/mod.rs` to T2 and change "4" to "5" in T2, D21 and AC-32.c.

### F6 [P2] T1 does not list `crates/engine/src/secrets.rs`, which has an exhaustive `match` on `SecretScope` (T1 l.15, CONTEXT › Model)
`crates/engine/src/secrets.rs:56-70` lists every variant and has no `_` arm. `SecretScope::McpServer` → E0004.
The contract names only the arms in storage, `import.rs` and `leaks.rs`.
Fix: add the file to T1, and add `McpServer` to the `ClientCert | Proxy | Ai` arm list in the contract (that arm returns
`secret_key`).

### F7 [P2] T11 does not list `app/src-tauri/src/windows.rs` (T11 l.35)
`release(label) → Deny` has to hook `AppState::release`:
- It is at `windows.rs:1108`, the same place as `self.ai_streams.release(label)`.
- Its callers are at lines 1915, 1995 and 2023.

Choosing the target ("main focused last that has the workspace open") uses `windows.last_focused`, the bound state and
`alert_target` (line 449), all in that file.
Fix: add `app/src-tauri/src/windows.rs` to T11 `[file:]`.

### F8 [P2] T10 does not list `app/src-tauri/permissions/autogenerated/` (T10 l.33)
`build.rs` writes one tracked toml per entry in `COMMANDS` (e.g. `ai_send.toml`). The 5 new commands produce 5 new tracked
files, and `engine_advance` commits only the paths listed in `[file:]`. M12A's plan listed this directory.
Fix: add it to T10.

### F9 [P2] Locale files are shared with no ordering between T9 and T12/T13 (T9 l.31, T12 l.37, T13 l.39)
`crates/i18n/build.rs` embeds every `locales/*/*.ftl`. T9, T12 and T13 all run `cargo test -p sendrook-i18n` (parity
check), so a half-written `cli.ftl` turns T12's verify red, and the other way round. There is no dependency path between
T9 and T12, or between T9 and T13.

plan.md's dependency rule requires an edge between tasks that touch language files. This also makes T15's claim false (l.43:
"sau nó không task nào sửa … locales"), because T9 is not an ancestor of T15.
Fix: T12 `[depends: …, T9b]`. T9b ‖ T10 is still allowed.

### F10 [P2] T0 can turn other tasks' verify red (PLAN l.5 "không làm đỏ verify task khác")
- T10 and T11 run `cargo clippy -p sendrook-app --all-targets --features acceptance -- -D warnings`.
- T11 also runs `cargo test … --test acceptance_m5a m12a::`.

Both build the whole `acceptance_m5a` binary, including every file T0 has `mod`ed. A `support.rs` helper that only a
not-yet-`mod`ed file uses is `dead_code`, which fails under `-D warnings`.
Fix: add to T0: before adding each `mod` line, run
`cargo clippy -p <crate> --tests --features acceptance -- -D warnings`, and add `mod` lines only for files that pass.

### F11 [P2] Width: T10 depends on T8 but needs only T3 (T10 l.33, PLAN l.4)
- T10's ACs are AC-25.a–c: registration, capabilities and bindings only.
- T3 already provides real constructors for `McpServer`, `Toolbox` and `Activity`.
- T10's verify runs no T4–T8 behaviour.

If the Rust order becomes T3 → T10 → T4 … T8 → T11 (still serial, per D20), the UI chain T12 → T13 → T14 → T15 can run
while T4–T9 build (Rust ‖ UI is allowed by D20). The critical path drops from 14 tiers to about 10. T11 stays
`[depends: T8, T10, T9a]`.

### F12 [P3] Skills (T5 l.23, T6 l.25, T8 l.29, T9 l.31, T0 l.14)
- T6, T8 and T9 handle the security core: the Host/Origin/constant-time Bearer check, token generation and storage, the
  Allow gate, and keeping the token out of CLI stdout. None of them has `senior-security`, which M12A gave its key-handling
  tasks (M12A T4, T5, T14).
- T5 (L3, AR-07 session map) has only `karpathy-guidelines`. Add `sendrook-architecture`, as T4 has.
- T0: add `sendrook-architecture` (the `rust-tests` rule: no new test binary), as M12R's T0 had.

### F13 [P3] Redundant edge and lost width (T14 l.41, T15 l.43)
`T14 → T12` is already implied through T13. T14 (assistant fidelity config) actually needs only T12.
With `T14 [depends: T12]` and `T15 [depends: T13, T14]`, T13 ‖ T14 can run, and their files are disjoint.

### F14 [P3] Ownership wording contradicts the T0 text (l.7 vs l.5/l.14)
Line 7 gives T0 `m12b/**` "(trừ `mod.rs` rỗng của T3)", but T0 has to add the `mod` lines to that `mod.rs`.
Change it to: "T3 creates the empty file; from then on T0 owns it".

## Nghiệm thu
- T0 is `[trivial][acceptance]` and TZ is `[acceptance]`.
- TZ depends on all 16 other tasks and carries AC-01..AC-35. All are must-test except AC-35 (verify-only, `[manual]`).
  AC-34 sits only on TZ, which fits a quality-gate AC.
- TZ's verify is `gate_run.py M12B-GATE.steps`.
- T0 has `[depends: T3]` instead of the template's `—`. This is justified: T0 needs `mod m12b;` and the skeleton in place.

Remaining problems: F3 (app IPC cannot be written on the skeleton, and T0 blocks T10) and F4 (T12/T13 have no edge to T0).

## Skill đúng
Every code task has ≥1 skill, and all the skills named exist:
- T12 and T13 have `impeccable`.
- T14 and T15 have `ui-fidelity`.
- TZ has `—`, which is acceptable.

The gaps are listed in F12.

## Checked and OK
- **Single owner, or a real dependency chain, for each shared file:**
  - `Cargo.toml`, `Cargo.lock` and every member manifest: T3 only.
  - The layering files, `ARCHITECTURE.md` and the rules: T3 only.
  - `errors.ftl`: T1 only.
  - `assistant.ftl`: T1 → T12 (a real chain).
  - `bindings.ts`: T10 only.
  - `crates/mcp/src/server.rs`: T3 → T4 → T5.
  - mcp-server modules: T3 → T6 → T7 → T8 → T9.
  - `harness.ts` / `app-backend.ts`: T10 → T12.
- **Settings model:**
  - Every Rust `UserSettings { … }` literal uses `..Default`.
  - `bindings.ts` types `ai?:` as optional (because of `skip_serializing_if`), so `mcp_server` will be optional too. No TS
    literal needs to change.
  - The `SecretScope` TS union is never switched over exhaustively in the UI.
- **EngineError:** only `error.rs` matches it (`code()`/`args()`).
- **Already at HEAD, no new task needed:**
  - `crates/mcp/Cargo.toml` already has `bytes`, `futures-util` and `tokio-util`, so the mcp manifest needs no edit.
  - `console_redact::url` and `Secrets::of` are `pub`.
  - `sendrook_mcp::transport::Transport::set_protocol` is public.
  - `EchoServer` already serves `/post`, `/uuid`, `/big`, `/png` and `/fail`.
- **Parallel pairs with no conflict:**
  - T11 ‖ T12 and T11 ‖ T13 (Rust vs UI): file sets are disjoint.
  - T0 vs T9: `acceptance_m5a/m12b/` vs `run_cli/` are disjoint.
- **Minor note:** `futures-util` is only an app dev-dependency (`app/src-tauri/Cargo.toml:50`). T10's `impl Workspaces` /
  `impl PermissionAsker` must either spell out `Pin<Box<dyn Future…>>` or have T3 add `futures-util` to app
  `[dependencies]` (and to the `LATER_RUST_DEPS` pin).
