# M8B ship review: convention lens

Range `075a6da8..HEAD` (26 task commits, `agents/` excluded). Sources checked: `AGENTS.md`, `agents/DECISIONS.md`, `agents/PREFERENCES.md` (empty), `.omp/rules/rust-tests.md`, `.omp/rules/ui-contrast-layout.md`, CONTEXT › Quy ước code / Hợp đồng chung / Luật trích (AR-01..AR-127, D1..D24).
Known gate failures being fixed elsewhere (rustfmt, soap_send ac21_h, app ipc ac15_a, layering matrix, 7 UI acceptance tests) are not repeated.

Counts: P1 0 · P2 2 · P3 5

## Findings

### P2-1 · CHANGELOG `Unreleased` has no MQTT / SOAP entry
- Rule: `CHANGELOG.md:4` "**8sync rule:** mỗi PR cập nhật mục `Unreleased`"; every earlier protocol phase added entries (M7A `43150f84`, M7B `ac91ce95`, M8A `f6ace7ea`).
- Where: `CHANGELOG.md:6-95` (`## [Unreleased]` › `### Added`); `grep -n -i mqtt CHANGELOG.md` → nothing.
- Evidence: the phase ships user-visible behaviour: new request kinds MQTT / SOAP (New Request, palette, sidebar badge), MQTT session (pub/sub, QoS, retain, will, reconnect, v5 → 3.1.1 fallback), WSDL load + envelope, `soap.fault` card / CLI / report, `format_version: 10` (older Sendrook opens read-only), CLI `send` refuses MQTT, run/load/monitor skip MQTT, export SOAP as POST / MQTT `export.kind_skipped`, `run-kind_skipped` text changed to "HTTP, GraphQL and SOAP".
- Fix: add Vietnamese entries in the existing style under `### Added` (kinds + MQTT session + SOAP/WSDL + storage/history masking + CLI/runner/export behaviour) and a `### Changed` line for runs now sending SOAP requests.

### P2-2 · Knowledge map not updated for MQTT / SOAP (stale facts)
- Rule: CONTEXT › "🗺 Bổ sung bản đồ" (ship Step 3 input) lists required additions, incl. a new `docs/knowledge/modules/soap.md`; M7A/M7B/M8A updated the map in their ship commit.
- Where / evidence (current text now wrong):
  - `docs/knowledge/modules/model.md:39` `RequestKind` list ends at `socketio`, `min_format_version` stops at 9; `:113` "`CURRENT_FORMAT_VERSION` … 9" (code: `crates/model/src/lib.rs` = 10).
  - `docs/knowledge/INDEX.md:10` workspace row ends at `format_version: 9`; no row for `sendrook-soap`; `:22` CLI row says `run.kind_skipped` "for every kind but HTTP and a GraphQL query/mutation" (SOAP now runs).
  - `docs/knowledge/modules/engine.md:72` `session.rs` row lists `SessionHandle (send, emit, close)` only (now `publish/subscribe/unsubscribe`, `Conn::Stream`, `pump_stream`); no `session/mqtt.rs`, `session/mqtt/codec.rs`, `soap.rs` rows.
  - `docs/knowledge/modules/import.md:30` kind-skip list lacks MQTT and SOAP-as-POST (`soap_as_http`).
  - `docs/knowledge/modules/http.md` has no `stream_connect` / `raw.rs` / `Alpn::None`.
  - No `docs/knowledge/modules/soap.md`.
- Fix: apply the six bullets of CONTEXT › 🗺 (http, engine ×3, soap.md new, model, ui, tests) plus the INDEX rows above.

### P3-1 · Plan decision id in a production comment
- Rule: CONTEXT › Quy ước code "comment trong code không ghi mã task/phase/AC; mô tả hành vi hiện tại"; DECISIONS 2026-11-16 (plan ids allowed only in commit subjects and acceptance test names).
- Where: `crates/engine/src/soap.rs:105` `// Origins the request's auth may go to (D24).`
- Evidence: only production-code hit of `\bD[0-9]+|\bT[0-9]+|\bM[0-9][AB]?\b|AC-` across all non-test files of the diff.
- Fix: `// Origins the request's auth may go to: the request URL's and the root WSDL's.`

### P3-2 · `Prepared.soap` is dead outside tests; its `expect(dead_code)` reason is false
- Where: `crates/engine/src/send.rs:154-160`
  ```rust
  #[cfg_attr(not(test), expect(dead_code, reason = "the WSDL loader is the only caller"))]
  pub(crate) soap: Option<SoapSpec>,
  ```
- Evidence: the WSDL loader reads `Resolved.soap` (`crates/engine/src/soap.rs:93` via `preview_resolved`), and `Engine::auto_headers` reads `Resolved.soap` too (`send.rs:1452`). The only reader of `Prepared.soap` is the unit test `send.rs:2166`. So the field is a leftover seam kept alive by a test, with a reason that misstates the call graph (the T1 seam was never wired to `Prepared`).
- Fix: either drop `Prepared.soap` (and its fill at `send.rs:667/782`, and assert `soap.wsdl` interpolation on `preview_resolved` instead), or, if the Hợp đồng chung field must stay, change the reason to the truth: `reason = "interpolated for parity with mqtt; the WSDL loader reads Resolved.soap"`.

### P3-3 · SOAP editor copies the HTTP editor's auto-header rows instead of reusing them
- Rule: AGENTS / workflow "reuse existing patterns; never add a second convention"; `.omp/rules/ui-contrast-layout.md` "kit components only".
- Where: `app/ui/src/lib/components/protocols/SoapEditor.svelte:301-305` (`toggleAuto`), `:447-500` (auto `<tbody>`, toggle button, raw `<input type="checkbox">` rows), `:629-672` (`.auto-toggle*`, `.auto-row*` CSS) — near-verbatim copy of `app/ui/src/lib/components/editor/RequestEditor.svelte:407-411`, `:575-640`, `:838-883`.
- Evidence: `diff` of the two blocks differs only in ids (`soap-auto-` vs `auto-`) and already drifted: header name/value use `class="mono"` in RequestEditor but CSS `font-family` on both cells in SoapEditor; RequestEditor colours `.name` separately. Any later fix to auto-header rows (AR-42 behaviour) must now be made twice.
- Fix: extract an `AutoHeaderRows.svelte` (props: `auto`, `disabled`, `idPrefix`, `ontoggle`) used through the `extraRows` snippet of both editors; move `toggleAuto` into it (or a shared helper in `lib/`).

### P3-4 · `soap-wsdl_too_large` text has no unit and one arg carries two meanings
- Where: `locales/en/errors.ftl:421` `The WSDL is { $bytes }, above the limit of { $max }`; `locales/vi/errors.ftl:397`.
- Evidence: the code is raised for the document count (`crates/soap/src/wsdl.rs:106-110`, `max` = 32, `bytes` = number of documents per Hợp đồng chung) and for the byte size (`wsdl.rs:462-466`, `crates/engine/src/soap.rs:171-174`, `max` = 8388608). The user reads "The WSDL is 33, above the limit of 32" or "The WSDL is 9437184, above the limit of 8388608" — neither says documents/bytes (compare `mqtt-payload_too_large` "… { $bytes } bytes …"). AR-121: Fluent should carry the distinction.
- Fix (args unchanged, contract kept): select on `$max`, e.g. en
  `soap-wsdl_too_large = { $max -> [32] The WSDL imports { $bytes } documents, above the limit of { $max } *[other] The WSDL document is { $bytes } bytes, above the limit of { $max } bytes }`
  and the matching vi (`… { $bytes } tài liệu …` / `… { $bytes } byte …`).

### P3-5 · Phase id in three new test module names
- Rule: CONTEXT › Bố cục test "tên test theo mã mệnh đề"; plan ids allowed only as clause ids (DECISIONS 2026-11-16). Hosts elsewhere use topic names (`runner/dialect_skip.rs`, `kind_skip.rs`, `run_ipc/rpc_ipc.rs`, `dialect_ipc.rs`, `run_cli/rpc_send.rs`, `dialect_send.rs`).
- Where: `crates/engine/tests/runner/m8b_skip.rs`, `app/src-tauri/tests/run_ipc/m8b_ipc.rs`, `crates/cli/tests/run_cli/m8b_send.rs` (test paths become `m8b_skip::…`, `m8b_ipc::…`, `m8b_send::…`).
- Evidence: the names were fixed in Hợp đồng chung, so this is a contract-level nit, not an implementer slip; they are the only phase-named modules in these task hosts (acceptance `m8b/` and `codes_m4c/m8b.rs` follow their own established per-phase layout and are fine).
- Fix: rename to topic names (`mqtt_soap_skip.rs`, `mqtt_soap_ipc.rs`, `mqtt_soap_send.rs`) and update the `mod` lines in `runner/main.rs`, `run_ipc/main.rs`, `run_cli/main.rs`.

## Checked and clean
- Test layout (`.omp/rules/rust-tests.md`, D17): no new `tests/<name>.rs`, `tests/<dir>/main.rs` or `[[test]]`; all new Rust test files are modules under existing hosts (`acceptance_m5a/m8b/`, `runner`, `run_cli`, `run_ipc`, `send_transport`, `codes_m4c`, `m3_model`, `acceptance_extra`); `sendrook-soap` has lib tests only (`src/{wsdl,envelope,fault}/tests.rs`), no `tests/` dir. Acceptance names are clause-coded (`ac11_h_*`); no `t<n>_`/`m8b_` test function names.
- Layering (AR-01/02/03/05/70, D1/D8): `sendrook-soap` normal deps = `sendrook-model`, `quick-xml` (workspace, `default-features = false`), `thiserror`, `url`; no IO/async/tokio in `crates/soap/src` (only compile-time `include_str!` behind `fixture`); `rumqttc` only in `sendrook-engine`, `=0.25.1`, `default-features = false`, client types banned in `clippy.toml`; app/cli reach `sendrook-soap` only as a `fixture` dev-dependency (same as grpc/mcp); `Cargo.lock` adds exactly `fixedbitset`, `flume`, `rumqttc`, `sendrook-soap`.
- Codes + Fluent (AR-62/120-123, D20): every new `EngineError`/`SoapError` variant has `code()` + `args()`; all 16 error codes in `ERROR_CODES`, 4 warnings in `WARNING_CODES`; every code has `errors.ftl` key (`.`→`-`) in en and vi with matching `$arg` names (`publish_lost` → `$packet_id`, `soap.fault` → `$code/$reason/$detail`, `session-cmd_unsupported` select gained `publish/subscribe/unsubscribe`); en/vi key sets identical for errors/protocols/sidebar/palette; no em dash in added locale lines.
- UI i18n/tokens (AR-122/126, ui-contrast-layout): every `t('…')` key used in changed Svelte/TS exists in en and vi; no hard-coded visible text, raw colours, px sizes, `opacity` dimming, inline `style=` or physical `left/right` margins in added Svelte; selected SOAP operation uses `--sh-sel-mark`; new text/background pairs (MQTT chips, SOAP version chip, fault card) added to `contrast.test.ts`; new screens `realtime-mqtt` / `soap` have a dev fixture and en+vi entries in `tools/fidelity/responsive.js`; no `"phase": "M8B"` mask left in `screens.json`.
- Leftovers: T1 stubs replaced (no `todo!`/`unimplemented!`/stub comments; codec's `expect(dead_code)` removed by T7 as planned); only lint suppression added in src is `codec.rs:25` `expect(clippy::enum_variant_names)` with a reason; Tauri commands `session_{publish,subscribe,unsubscribe}` and `soap_{operations,envelope}` are thin (≤ 20 lines, AR-61).
- Commit subjects follow `<type>: M8B - T<n> …` (DECISIONS 2026-11-16).
