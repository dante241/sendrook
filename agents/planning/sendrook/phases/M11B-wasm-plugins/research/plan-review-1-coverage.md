# Plan-review round 1, lens: coverage (source match · UC/AC coverage · missing tasks)

Reviewed: `M11B-CONTEXT.md`, `M11B-01-PLAN.md`, `M11B-GATE.steps` against `research/discuss.md` D-a…D-h, REQUIREMENTS UC56/UC60, ROADMAP M11B row and the M11A → M11B Integration Contract, and the M11A CONTEXT section "Xuất cho M11B". I checked the cited code at HEAD `f8f0374f`.
`phase_gate.py --check plan` exits 0. It prints only the 4 expected WARN lines (T16–T19 have no `[red:]`, as M10-D24 allows).

**Verdict: NEEDS-FIX** (1 × P1, 7 × P2, 6 × P3).

## Coverage that holds (no action)
- **UCs:** UC56 has AC-01…AC-38 except AC-29. UC60 has AC-01, AC-10, AC-29, AC-30, AC-36. Both UCs are covered.
- **ACs → tasks:** every AC-01…AC-38 is in the `[AC:]` of at least one code task and of TZ. The AC table's "Task nguồn" column matches the PLAN tags.
- **Tasks → UC/AC:** every code task has `[UC:]` and `[AC:]`. T0a, T0b and T20 are `[trivial]` with no AC, as plan.md Step 3 allows.
- **M11A → M11B contract, all covered:** `ThemeSource::Plugin` and `register_/unregister_external_theme` (AC-29), `settings_dir()/plugins` (AC-06, AC-11), the ExtSidebar Plugins slot (AC-31.a), `installFromFile` for `.wasm` and folders (AC-33.b/d), and the fidelity exempt/mask rewrite on the Cognito state (AC-36.a/b/e).
- **Fidelity:** T18 re-measures the regions; T19 captures last and depends on T1 and T15–T18. Both match D-g.
- **D-a…D-h:** mapped to D1–D8. The 4 NEEDS-CONFIRM items are carried over. ROADMAP demo = AC-37.

## Findings

### P1-1 · AC-08.d's send clause is assigned to T7, which cannot pass it
- **Where:** CONTEXT l.124 (AC-08.d: "gửi request dùng nó → `plugin.not_installed`"); PLAN l.30 (T7 `[AC: …AC-08…]`, red file `plugins_store.rs`).
- **What is wrong:**
  - At T7 time, `execute` reaches the T1 skeleton arm `Auth::Plugin` → `plugins::auth::apply`, which is `todo!()`. The arm's body lands in T9 and the state checks land in T11.
  - So T7's red test must either panic or leave out the assertion. If it leaves it out, `engine_red` returns INCOMPLETE. T7 is blocked either way.
- **Fix:** move "missing store folder → send fails `plugin.not_installed`" into AC-23 as a new clause AC-23.e (T11, `plugins_missing.rs`). Keep AC-08.d to the restart warning `plugin.missing` only.

### P2-1 · "bad JSON → `plugin.abi`" (D-c) has no clause and no fixture
- **Where:** CONTEXT l.62 (the AC-12 row says "output không phải JSON → `plugin.abi`"); l.135–137 (AC-12.a–c only cover `bad_ptr`); Fixture chung (l.41–42: no module returns non-JSON); D-c ("An out-of-bounds pointer or bad JSON → `plugin.abi`").
- **What is wrong:** the row promises the behaviour, but no clause tests it. AC-28.d only covers well-formed JSON of the wrong type.
- **Fix:** add a `bad_json` fixture to T1 (`sr_auth` returns `not json` with a valid ptr/len). Then add clause AC-12.b: `bad_json` → `PluginError::Abi {reason}` (`plugin.abi`). Add it to T3's contract.

### P2-2 · "Plugin strings are never template-resolved" (D-d) has no AC
- **Where:** discuss D-d; CONTEXT D4 and contract l.294 ("không chuỗi template nào được nội suy"); AC-17.a–f (l.149–154) have no such clause.
- **What is wrong:** this is a security decision: `{{api_secret}}` in a plugin URL would bypass the secrets grant. No test pins it, so T10's red file and T0a will not cover it.
- **Fix:** add AC-17.g: `auth_http` with `__URL__ = http://127.0.0.1:<port>/echo?k={{api_secret}}` (grant network, no grant secrets) → S receives the literal `{{api_secret}}` (URL-encoded) and never `s3cret`.

### P2-3 · AC-17.a's "no Authorization/Cookie from the workspace" proves nothing; "no history, no cookie jar" is not tested
- **Where:** CONTEXT l.149 (AC-17.a); Fixture chung W (l.40: no cookies and no collection auth, so nothing could leak); D-d ("no cookie jar, auth, scripts or history").
- **What is wrong:** the "absent" assertions hold even if `plugin_send` used the jar and the auth. No clause checks that the plugin's own request stays out of history and out of the jar.
- **Fix:** in AC-17.a:
  - Seed W's jar with a `127.0.0.1` cookie and set collection auth Bearer `{{user}}`, with `Get me` inheriting.
  - Assert that the plugin's `/echo` request has neither the cookie nor the token.
  - Assert that history has exactly 1 new entry (the main request).
  - Assert that a `Set-Cookie` on a plugin response is not stored in the jar (add an S route, e.g. `/echo?set=1`).

### P2-4 · AC-08.b tests only one of the three widening rules; "themes are unregistered" proves nothing
- **Where:** CONTEXT l.122 (AC-08.b); D-b ("Any widening (new glob, new prefix, newly asked secrets) → `New`").
- **What is wrong:**
  - Only "add a host" is tested. A `widens` that compares only hosts would pass.
  - "themes of the plugin (if any) are unregistered" never runs: `auth-http` has no themes. Registration also belongs to T8, not T7.
- **Fix:**
  - Extend AC-08.b with two more variants, each → `widens:true`, `new`, all grants false: base without `secrets` → new version asks for `secrets`; prefix `demo` → `demo2`.
  - Move theme-unregister-on-widen to a new clause AC-29.f (T8): an `aurora-themes` folder version that adds a network host → `themes()` loses Aurora.

### P2-5 · AC-28.b's "log has no `thunder` line" cannot be observed
- **Where:** CONTEXT l.194 (AC-28.b); contract › Log (l.296 defines logs only as `script_logs` of a send); › Importer (l.299 has no log sink); the `import_const` fixture never calls `log`.
- **What is wrong:** import is not a send, so there is no log to read. The clause cannot be checked, and a red reviewer will flag it as unfair or impossible.
- **Fix:** drop the log wording. "Not asked" is already shown by `format "postman_collection"`. If importer logs should be visible, name their sink in the contract, e.g. `ImportSource.warnings`.

### P2-6 · Responsive regression misses the M11A Extensions screens that T16 changes; empty-catalog Plugins section unspecified
- **Where:**
  - CONTEXT l.239 (AC-36.d lists only `extensions(-vi)` and `auth-plugin-missing(-vi)`).
  - PLAN l.52 (T19 `responsive.js --screens …`).
  - GATE `responsive-plugin-screens` (wants 12 rows).
  - `tools/fidelity/responsive.js:97-100` (`extensions-preview(-vi)`, `extensions-template(-vi)`).
- **What is wrong:**
  - T16 changes `ExtSidebar.svelte`, `stores/extensions.ts` and `ExtensionsWindow.svelte`, and the two M11A screens render all of them. `--check` only judges the screens that were captured, so a layout regression there would pass.
  - No clause says what the sidebar shows with an empty catalog (hidden section or empty header). M11A shipped the slot hidden.
- **Fix:**
  - Add AC-31.g: `plugin_list` → empty catalog → no `ext-section-plugins` (or state the intended empty state).
  - Add `extensions-preview,extensions-preview-vi,extensions-template,extensions-template-vi` to T19's `--screens` and to AC-36.d, and raise the gate count to 24.

### P2-7 · No task owns the M11B → M13 export (JIT entitlement)
- **Where:** CONTEXT l.321 ("Xuất cho M12/M13 (đề xuất dòng Integration Contracts)"); "Chuyển phase" l.361–367 (allow-jit/Pulley → M13); PLAN T20 `[file:]` has no `ROADMAP.md`; ROADMAP has no M11B → M13 line.
- **What is wrong:** signed builds under hardened runtime crash on Cranelift without `allow-jit`. M11A wrote its M11A → M11B line into ROADMAP at plan-review. Here no task writes this hand-off, so M13 can miss it.
- **Fix:** add the line to ROADMAP Integration Contracts now: `PluginLimits`, `Runtime::new` as the only place that sets `Config`, the allow-jit/Pulley decision, `PluginCatalog`/`plugins://changed`, `Auth::Plugin` + format 11. Alternatively add `ROADMAP.md` to T20.

### P3-1 · An old-phase pin that breaks at format 11 is not listed
- **Where:** `crates/engine/tests/acceptance_m5a/m8b/format.rs:183` (`ac02_g_newest_kinds_carry_the_current_version`: `assert_eq!(newest, Some(CURRENT_FORMAT_VERSION))`); PLAN l.18 and l.74 list only the `== 10` pins. The rg pattern `'format_version: 10|FORMAT_VERSION, 10|== 10'` does not match this line.
- **What is wrong:** the newest kind version stays 10, so the assert fails at 11. T1's verify (`m8b::`) will catch it, but the replacement is not specified, so the dev would choose one alone.
- **Fix:** name the pin in T1's contract and in the "Pin phase cũ" item, with the replacement `Some(MQTT_SOAP_FORMAT_VERSION)`.

### P3-2 · AC-37's verify filter matches no tests
- **Where:** CONTEXT l.87 (`cargo test -p sendrook-plugin --lib examples::`); the module is `examples_tests` (PLAN T21, GATE `examples-wasm-match`).
- **What is wrong:** the filter `examples::` matches 0 tests, so it passes vacuously.
- **Fix:** use `examples_tests::`.

### P3-3 · The AC-11 row and its clause disagree on `limits`
- **Where:** CONTEXT l.61 (the row's `PluginCatalog {…}` has no `limits`); AC-11.a l.133 and T7 (l.30) include `limits {5000, 67108864}`.
- **What is wrong:** an exact-equality test written from the row would fail against the clause.
- **Fix:** add `limits` to the row.

### P3-4 · Some D items have no edge clause
- **Missing edge cases:**
  - Theme larger than `THEME_LIMIT` (64 KiB, D-b) → `reason "provides.themes[0]"`. Neither AC-04.b nor AC-29.e covers it.
  - Importer text larger than `IMPORT_TEXT_LIMIT`, or not UTF-8 → the original detect error (D-e). AC-28 does not cover it.
  - The `sr_auth` input `headers` field (D-e). AC-22.c does not assert it.
  - Collection- or folder-level `Auth::Plugin` raising `format_version` through `uses_plugin_auth` (contract l.302). AC-21 tests only request level.
- **Fix:** add one cheap edge clause for each: AC-04.b, AC-28.d, AC-22.c, AC-21.b.

### P3-5 · CLI `import` is out of reach, and no AC or scope boundary says so
- **Where:** `crates/cli/src/main.rs:387` (`import` builds `EngineShared` without `settings_path`, unlike `send`/`run` at l.584–586). Requirement scope l.11 "Không làm" is silent.
- **What is wrong:** plugin importers will never run in `sendrook import`. The plan does not say whether that is intended.
- **Fix:** state it under "Không làm" or "Chuyển phase", or add `settings_path` and an AC.

### P3-6 · Notes for the dependency lens (lessons from M11A)
- **T1 red list:** T1 `[red:]` (l.18) leaves out its own new test file `crates/plugin/src/tests.rs`, which runs in verify as `tests::`. Either list it or record in Decisions why it is a non-red helper.
- **Shared `call.rs`:** T10 and T11 both write `crates/engine/src/plugins/call.rs` and both have only `[depends: T9]`. The ownership header (l.10) gives `call.rs` to T1 → T9 only. Either add T11 → T10 or name the owner chain.
