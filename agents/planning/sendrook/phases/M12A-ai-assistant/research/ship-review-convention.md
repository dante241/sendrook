# M12A ship review: convention

Range: `git diff a906df14..HEAD -- . ':!agents' ':!docs'` plus `docs/knowledge/**` and `CHANGELOG.md` (docs accuracy).
Checked against: AGENTS.md, agents/DECISIONS.md, agents/PREFERENCES.md (empty), `.omp/rules/*` (architecture-index,
rust-engine, rust-pure-crates, rust-infra-crates, rust-composition-root, rust-crate-manifest, rust-tests,
ui-contrast-layout), the M12A-CONTEXT conventions line (no plan ids in product comments, ftl en+vi, no em dash, closer
indent, no new crate/dep, AR-03/04/40/60-62/70/131), and the knowledge map.

Verdict: **NEEDS-FIX** (0 P0, 0 P1, 2 P2, 4 P3).

## Findings

### P2-1 Vietnamese "Fail" verdict is clipped in the assertions card (ui-contrast-layout, AC-26.a / AC-30)
`app/ui/src/lib/components/assistant/ArtifactCard.svelte:156-165`: `col.verdict { inline-size: calc(var(--s1) * 12) }`
(48 px) with `td.verdict` end padding `--s2` leaves 40 px for the `StatusPill`. `.tbl` is `table-layout: fixed`, and
`.tbl td` is `white-space: nowrap; overflow: hidden` (`components.css:982,998-1003`). The English labels fit ("Pass"
about 26-30 px at 12 px semibold), but vi `assistant-check-fail = Không đạt` is about 50-60 px (SF Pro, measured with
PIL). It is cut mid-word with no ellipsis, because the ellipsis does not apply to the inline-flex pill. That breaks the
rule "no text clipped mid-word … never fixed widths that only fit the mockup frame". The responsive gate cannot see it:
the `assistant` fixture has only passing rows (`app/ui/src/dev/fixture-data.ts:1718`, `passed: true` for every
row), so `assistant-vi` never draws "Không đạt".
Fix: size the verdict column for the longest translation, or let the pill ellipsize and set `title`. Make one fixture
row fail (or add a vi responsive variant with a failing row) so the gate covers the case.

### P2-2 model.md is stale for the new `sendrook-model` types (knowledge map, AC-01)
`docs/knowledge/modules/model.md:53` still lists `SecretScope` as
`Globals | Environment | Collection | Folder | ClientCert | Proxy`. It is missing the new 7th variant
`Ai { provider }` (`crates/model/src/auth.rs:336`). model.md also has nothing on `crates/model/src/ai.rs`
(`AiProvider`, `AiAuthScheme`, `AiEndpoint`/`AiGateway`/`AiSettings`, `UserSettings.ai`, `AiAsk`/`AiPreview`/
`AiArtifact`/`AiSegment`/`AiResult`/`AiEvent`, `AiModels`/`AiConnection`). engine.md's Assistant section links to
`crates/model/src/ai.rs`, but the model crate's own doc does not.
Fix: add `Ai { provider }` to the `SecretScope` line, plus one Assistant bullet that lists the `ai.rs` types and their
serde shape (snake_case tags, `extra`, `skip_serializing_if` default).

### P3-1 The fixture map omits `fixture::ai` and `fixture::trace`
`docs/knowledge/modules/engine.md:86` (the `fixture.rs` row) lists only sio, graphql_ws, mqtt and soap.
`docs/knowledge/modules/tests.md:21-22` has the same gap. Neither file mentions `fixture::ai` (`FakeProvider`,
`FakeScript`, `EchoServer`, `Recorder`, `closed_port`) or `fixture::trace` (`mark`/`since`). The `trace` module
carries a real trap: one global subscriber per test binary (`crates/engine/src/fixture/trace.rs:54`, `Once` +
`set_global_default`), and `runner/plugins_host.rs` now uses it. A second subscriber in the same binary panics.

### P3-2 i18n.md and INDEX.md do not mention the Assistant
`docs/knowledge/modules/i18n.md` has a bullet per code family (script, assertion, load, gRPC…) but none for `ai-*`
(`errors.ftl`, warnings `ai-invalid_output|reply_truncated|models_unavailable`, the `$retry_after` `[0]` select). Its
area list (line 6) leaves out `assistant`. In `docs/knowledge/INDEX.md`, the Covers cells for Model, Engine, Desktop
shell, UI and Translations never mention the assistant, so the map entry point does not lead to the new sections.

### P3-3 Product attribute cites the plan instead of behaviour
`crates/engine/src/ai/wire.rs:281`: `#[expect(clippy::result_unit_err, reason = "the contract's signature")]`. The
phase convention says comments describe current behaviour, not the plan. Suggested:
`reason = "the only failure is an over-long line; callers map it to their own code"`.

### P3-4 No contrast pins for the new text/background pairs (ui-contrast-layout § Contrast)
The rule says "add the new pair there when you introduce a new text/background combination". `contrast.test.ts` is
unchanged in the range. The new pairs on the `.float-panel` surface (`--bg-sidebar`) are:
- `Disclosure` box `--fill-1 over --bg-sidebar` carrying `--fg`, `--fg-2` (`.cap`, `.details dt`) and the `--link`
  "Show request JSON";
- the code block `--fill-2 over --bg-sidebar` carrying `--fg`.
Computed for the opaque sidebar: light `--link` 4.64:1, `--fg-2` 5.33:1; dark `--fg-2` 5.38:1, `--link` 5.37:1. All
pass today, but the link margin is thin and nothing pins it.

## Checked clean
- **No new crate or dependency (AC-32):**
  - no new `Cargo.toml`;
  - `Cargo.lock`, `app/ui/package.json` and `pnpm-lock.yaml` are unchanged;
  - `tracing` moved from engine dev-deps to deps as a workspace dep, with no lock change; it is used by
    `ai.rs:253` and `fixture/trace.rs`;
  - no `reqwest`/SDK.
- **Test layout (rust-tests):**
  - no new `tests/*.rs` or `tests/*/main.rs` binary and no `[[test]]`;
  - the m12a suites are modules of `acceptance_m5a`; runner/run_ipc/i18n_codes add modules only;
  - the reordered `runner/main.rs` keeps every `#[cfg(feature = "fixture")]` on the same module.
- **Test naming:** every acceptance test (engine, app, UI) is clause-coded `acNN_x_*`. Plan ids in non-acceptance test
  names and comments follow existing precedent (DECISIONS 2026-11-16, and many run_ipc / `*/src/**/tests.rs` files at
  the base commit).
- **ftl:**
  - `assistant`, `errors`, `menu`, `palette`, `settings` and `viewer` have the same key sets in en and vi;
  - every vi string differs from en;
  - no `—` or `–`; select closers are indented;
  - error keys follow `ai-<snake_code>`.
- **No plan ids in product comments:** none in `crates/*/src`, `app/src-tauri/src` or `app/ui/src` outside tests (the
  only plan reference is P3-3).
- **Styling:** tokens only. There is no raw colour, px, opacity or z-index in the new `.svelte` styles; the one new
  token `--lh-chat` is pinned in `design-tokens.test.ts`. Kit components are `FloatPanel` and `Disclosure` in
  `lib/ui`; pills use `StatusPill`; labels come from `t()`.
- **Errors (AR-62/70):**
  - `EngineError::Ai*` variants with `code()`/`args()` (numbers passed as strings; the UI maps numeric strings to
    `FluentNumber` for the `[0]` select);
  - `ERROR_CODES`/`WARNING_CODES` updated;
  - no `anyhow`; no new `process::Command`; no mutable static outside the fixture; `LEAKS` is a read-only
    `LazyLock<Vec<Regex>>`.
- **Composition root:**
  - the 7 `ai_*` commands are `<domain>_<verb>` with `#[specta::specta]`, and each body is at most 20 lines;
  - `AiEvent` is registered with `.typ`;
  - build.rs, capabilities and the autogenerated permissions match app.md.
- **UI gate:**
  - fixtures `assistant`, `assistant-off` and `settings-assistant` exist, with responsive entries en+vi;
  - the fidelity pairs `assistant-light/-dark` have reasoned masks;
  - departures from the mockup are recorded as decisions.
- **Docs accuracy:**
  - Every symbol cited in the engine.md Assistant section exists: `check_model`, `check_endpoint`, `ai_request`,
    `ai_api_key`, `ai_transport`, `models_endpoint`, `decode_sse`/`decode_ndjson`, `parse_models`, `Decoder::new`,
    `target`, `artifact_kind`, `SYSTEM`, `mask_leaks`, `MODELS_BODY_LIMIT` (1 MiB).
  - The documented limits match `AiLimits::default`.
  - The claims about loopback proxy bypass and TLS/redirects match `ai_transport`/`ai_request`.
  - app.md streams and permissions, the ui.md entry points, store, artifacts, kit props and anchors, and the
    script.md `check` notes all match the code.
  - CHANGELOG: two entries under `[Unreleased] › Added`. Their labels match the vi ftl, and the shortcut,
    key-store and limit claims match the code.
- **Commits** follow `<type>: M12A - T<n> …` (DECISIONS 2026-11-16).

## Noted, not a finding
`rust-engine` ("feature areas such as AI belong in L5 crates", "no new `crate::<module>` edge") was committed in
`09a2c501`, after the assistant code. The M12A contract explicitly places the module in `crates/engine/src/ai.rs`, and
the new `ai → assertions|chain|console_redact|history_mask|response|leaks|drafts` edges are by design. Moving it out is
for the L5 refactor brief, not this ship.
