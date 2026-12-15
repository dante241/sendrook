# Plan-review round 1 — lens: contracts (+ clauses, Luật trích, ABI)

Scope: `M11B-CONTEXT.md` (Fixture chung, AC table, `### Mệnh đề`, `### Hợp đồng chung`, `### Luật trích`), `M11B-01-PLAN.md` task `Hợp đồng:` lines, `M11B-GATE.steps`.
Checked against HEAD `f8f0374f` (rg/read): `apply_auth` (engine/src/auth.rs:206), `ExecutionResult` (send.rs:189), `ConsoleEntry` (model/console.rs:59), `import_preview*` (engine/src/import.rs:50-90), `template_save_from_request` (templates.rs:159), `set_user_settings_checked` (settings.rs:289), `register_external_theme` (themes.rs:471, async, `parse_theme` at themes/parse.rs:26), `ThemeSource::Plugin`, `ImportSource` (interop.rs:54, `format: Option<ImportFormat>`), `Collection`/`Item` (`id: Id` = ULID, `Item` tag `type`), CLI `SendArgs`/`RunArgs` (cli/src/main.rs:79, run.rs:27), `AUTH_TYPES`/`STARTS` (auth-fields.ts:9/124), `PopUp` (native `<select>`), `MenuEntry` (native-menu.ts:16, keyed by `id`), `ICONS` (ui/icons.ts), M11A UI acceptance (`tests/acceptance/m11a/{window,themes}.test.ts`).
Luật trích: every AR code in the Nguồn column is present; texts match ARCHITECTURE.md except AR-130 (see P3-9).

Verdict: **NEEDS-FIX** — 6 × P1 (tests will be red/UNFAIR or unwritable), 9 × P2, 10 × P3.

---

## P1 — blocks red audits / makes tests unwritable

### P1-1 ABI v1 does not say how host-import answers reach the guest (CONTEXT:283-286)
`› ABI v1` lists `var_get`/`var_set`/`http` as `(ptr,len) -> i64` and their JSON shapes, but never says **who allocates the answer and how it is returned**. Only `research/discuss.md` D-c says "JSON out written through a re-entrant `sr_alloc`". Also unstated: the host writes the export input by calling `sr_alloc(len)` first; how `(ptr << 32) + len` is packed (unsigned: `i64.extend_i32_u`), whether `len == 0` / `ptr == 0` are legal, and that `log` takes UTF-8 (invalid → lossy?). T1 writes 13 `.wat` fixtures (auth_http, auth_vars unpack the import's i64) and T3 implements the linker from this text alone; T21 writes token-auth.wat. A tester who never sees the code cannot write `auth_http.wat`.
**Fix:** add to `› ABI v1`: "Export call: host calls `sr_alloc(len) -> ptr` once, writes the input bytes at `ptr`, calls `sr_<kind>(ptr, len)`; result i64 = `(u64(ptr) << 32) | u64(len)` (both u32). Host import `var_get|var_set|http(ptr, len) -> i64`: host reads the request JSON at `[ptr, ptr+len)`, then calls the guest's `sr_alloc(answer_len)` re-entrantly, writes the answer there and returns the packed i64 the same way. `log(ptr, len)` returns nothing; bytes are UTF-8 (invalid → U+FFFD). Out-of-bounds ptr/len anywhere → `Abi`; a trap inside re-entrant `sr_alloc` → `Trap`."

### P1-2 AC-17.f (and AC-17.a's `truncated`) is unobservable with the specified fixture + log cap (CONTEXT:67, 154, 164, 286, 296)
The only plugin output channel in the engine tests is the log line, capped at `LOG_LINE_LIMIT` 4 096 bytes (AC-20.b asserts the `/big` line ≤ 4 096). The http answer key order is `{"status","headers","body","truncated"}` — `truncated` comes **after** an 8 MiB `body`, so it is cut off; "độ dài body trong answer = 8 388 608" cannot be measured either. A tester cannot write AC-17.f.
**Fix:** put `truncated` before `body` in the answer (`{"ok":{"status","truncated","headers","body"}}`, state the key order is fixed), and measure the 8 388 608 bytes somewhere observable — e.g. name the plugin request's own console entry (`console_list` row with `request_name = "<plugin id>"`, `response.size`/body length) or add a fixture placeholder that makes the guest log only `len` of the answer. Rewrite AC-17.f accordingly.

### P1-3 CLI syntax in AC-24 does not exist (CONTEXT:74, 179-181; PLAN T0a/T11)
`sendrook send W "Get me" --env Dev --format json`: `SendArgs` (cli/src/main.rs:79) has one positional `file: PathBuf` (a request file), no request-name positional. The test written from the clause fails on clap parsing.
**Fix:** AC-24 / AC-24.a: `sendrook send <W>/collections/shop/get-me.req.yaml --env Dev --format json` (path as written by `create_workspace` + `save`, same file AC-21.b names). AC-24.c `sendrook run <W> --format json` is valid (`RunArgs.path`), but name the JSON field path the test reads for the item error (the existing `sendrook.run/1` item shape) instead of "item `Get me` có `error.code`".

### P1-4 Black-box tests cannot read `reason`/`import`/`export` args of `PluginError` (CONTEXT:276, 300; PLAN T0a line 14, T1 line 18)
`PluginError` has only `code()` (no `args()`), and the re-export for black-box tests is `sendrook_engine::plugins::{parse_manifest, embedded_manifest, validate_module, host_allowed, glob_valid, Export}` — the error **type** is not re-exported. T0a's `manifest.rs` must assert `reason:"id"`, `reason:"permissions.network.hosts[0]"`, `import:"wasi_snapshot_preview1.fd_write"`, `export:"sr_auth"`, `bytes:"262145"` (AC-04.b–c, AC-05.c–d): impossible without naming the type or parsing `Debug` (over-pinning → UNFAIR). Further, T0a's text and T1's text list the re-export **without** `glob_valid` (and T1 without `Export`), contradicting `› Engine — plugins` line 300 — AC-16.d `glob_valid(...)` tests would not compile.
**Fix:** add `pub fn args(&self) -> BTreeMap<String, String>` to `PluginError` (same key names as `› Mã`, numbers as decimal strings) and re-export `PluginError` in line 300; make T0a + T1 copy the full re-export list (`parse_manifest, embedded_manifest, validate_module, host_allowed, glob_valid, Export, PluginError`).

### P1-5 M11A UI acceptance pins that M11B must break have no owner and no replacing clause (PLAN T16 line 46)
- `app/ui/tests/acceptance/m11a/window.test.ts:44-51` `ac23_a_window_has_themes_and_templates_sections_and_no_plugins` asserts `ext-section-plugins` is **null**.
- `app/ui/tests/acceptance/m11a/themes.test.ts:196-207` `ac24_f_install_from_file_takes_the_same_path` and `ac24_g_cancelled_open_dialog_previews_nothing` click `ext-install` and wait for `plugin:dialog|open` directly; M11B puts a native menu (Files…/Folder…) in between.
T16's `[verify:]` runs `test:acceptance … tests/acceptance/m11a`, so T16 is red by construction, and these files are not in any task's `[file:]` (exactly the M11A lesson "shared pin files must have an owner task").
**Fix:** add these two files to T16 `[file:]` with a clause (e.g. AC-31.g "M11A pins: `ac23_a` now expects `ext-section-plugins` above Themes; `ac24_f/g` pick `ext-install-files` through the recorded menu before the dialog"). Owner: T16.

### P1-6 T1 breaks `pnpm -C app/ui check` in a file it does not own (PLAN T1 line 18; CONTEXT:318)
After T1 regenerates `bindings.ts`, `Auth['type']` gains `'plugin'`, and `app/ui/src/lib/components/auth/auth-fields.ts:124` `const STARTS: Record<AuthType, Model>` no longer type-checks. T1's verify ends with `pnpm -C app/ui check`; `auth-fields.ts` is owned by T17 (`[file: app/ui/src/lib/components/auth/]`). Likewise `ImportSource.plugin` (TS `plugin: PluginRef | null`, required because AC-01.d pins `null`) and `VariableContext.functions` (no serde default stated → required `functions: string[]`) break typed literals in `src/**` tests that `tsconfig.include` covers (`src/lib/components/import/{import,import-m4r,import-report-r2}.test.ts`, `src/lib/commands.test.ts`, `src/lib/export-collection.test.ts`, `src/lib/components/sidebar/sidebar-export.test.ts`, `src/lib/cm/variables.test.ts`, `src/lib/components/editor/*.test.ts`, `src/lib/components/env/*`, `src/lib/components/kv/*.test.ts` …). T1's `[file:]` lists only `bindings.ts` + `fixture-data.ts` ("literal TS khác" is not a file list).
**Fix:** T1 `[file:]` += `app/ui/src/lib/components/auth/auth-fields.ts` (minimal `plugin: {plugin:'', auth_type:'', fields:{}}` in `STARTS`, T17 reworks after) and the exact literal-bearing files found by `rg -l 'format: .postman_collection|requests: \[' app/ui/src`; or declare `VariableContext.functions` `#[serde(default, skip_serializing_if = "Vec::is_empty")]` (TS optional) to shrink the list. Add the `STARTS` change to the T1 → T17 ownership chain in the PLAN header.

---

## P2 — contract gaps a red reviewer will flag or tests will guess

### P2-1 `plugin_wasm(name, vars)` key form + missing defaults (CONTEXT:36-44, 301; PLAN T1)
"thay `__KEY__` bằng giá trị" — is the `vars` key `"URL"` or `"__URL__"`? Five test authors (T0a, T6–T13) call it; a mismatch panics ("còn placeholder → panic"). `__URL__` has no default (every auth_http call must pass it — say so); `__PARSE__` (used by AC-28.d) is only defined in PLAN T1, not in Fixture chung.
**Fix:** "`vars` keys are written with the underscores, e.g. `&[("__URL__", url)]`"; Fixture chung `import_const`: "`sr_import_parse` returns `__PARSE__` (default = the Thunder output below)"; `auth_http`: "`__URL__` has no default (must be passed)".

### P2-2 `sr_import_parse` output = internal model JSON with required ULID ids (CONTEXT:41, 285)
`Collection.id`/`Request.id` are required `Id` (ULID string), `Item` is `#[serde(tag="type")]`. The fixture "<Collection "Thunder" có request "Ping" …>" gives no JSON; a `.wat` author must know required fields + ULID format; and if two imports reuse the fixed ULIDs, does the host re-id?
**Fix:** give the literal output in Fixture chung (`{"collections":[{"id":"01J…","name":"Thunder","items":[{"type":"request","id":"01J…","name":"Ping","method":"GET","url":"https://example.test/ping"}]}],…}`) and state in `› ABI v1` "ids must be ULID strings; the host assigns fresh ids before import" (or "ids optional, host fills").

### P2-3 Install validation order + arg values unspecified (CONTEXT:291; AC-06.e/07.c)
Engine `plugin_install` errors: `path_unsafe`, `too_large`, `manifest_missing`, `manifest_invalid`, `abi_unsupported`, `import_unknown`, `export_missing`, theme `parse_theme` failure, `exists`, `prefix_taken`, `function_taken`. AC-06.e's "file 16 777 217 byte" is junk without a section — implementation that reads the manifest first returns `manifest_missing`. Values of `too_large.file` (file name? `"plugin.wasm"` in folder form?) and `path_unsafe.path` (as given? canonical?) are unnamed. Also: are `prefix_taken`/`function_taken`/`exists` raised by `plugin_preview` too (AC-33.f shows preview errors)?
**Fix:** one line in `› Engine — plugins`: "order: source symlink/regular → size (manifest then module) → manifest source (plugin.json, else section) → `parse_manifest` → `validate_module` → each theme `parse_theme` (fail → `manifest_invalid {reason:"provides.themes[i]"}`) → `exists` → `prefix_taken` → `function_taken`; `file` = last path component of the file read (`plugin.json`/`plugin.wasm` in folder form); `path` = the path as given; preview runs the same checks except `exists` (→ `replaces`)".

### P2-4 `widens` and `PluginReplaces.version` undefined (CONTEXT:268; AC-08, AC-33.c)
Only examples (drop secrets → false; add host → true). Undefined: glob subsumption (`*.x.com` → `a.x.com`), prefix rename, reason-only change, network added when none before. `replaces.version` old or new? (AC-33.c alert shows "hai phiên bản" — new comes from `manifest.version`.)
**Fix:** "`widens` = new hosts ⊄ old hosts (exact strings, case-insensitive) ∨ new prefix ≠ old prefix (when new declares one) ∨ secrets newly declared; reasons ignored. `replaces.version` = installed (old) version."

### P2-5 Overlay values masked in a *later* send is not in the contract (CONTEXT:295; AC-18.b)
`› Engine — plugins › Biến` puts written/read values into `secrets` "của lần gửi" (send A). AC-18.b requires `X-T: ***` in console/history of send **B**, which only references `{{demo.token}}`. The existing global overlay (`s.script_vars.globals`, scripts.rs:318) carries no secret flag, so nothing in the contract makes B mask it.
**Fix:** "keys under a plugin prefix are secret for resolution: any send that resolves `{{<prefix>.*}}` adds the value to its `secrets`" (and name where the flag lives).

### P2-6 Masking after cap can leak a secret prefix (CONTEXT:296; D11)
"mỗi dòng → … sau `cap_logs`, giá trị trong `secrets` … thay `***`": cut first, mask second → a secret straddling byte 4 096 leaves its head unmasked (AR-72/AR-83).
**Fix:** "mask with `secrets`, then `cap_logs`"; add an edge clause (AC-20.d: secret value at byte 4 090 → no partial secret in the kept line).

### P2-7 Which console entry? Plugin requests add entries (CONTEXT:294; AC-19.a, 20.a, 22.d, 15.a)
`plugin_send` "có console entry riêng", so after `Get me` with `auth-http` there are ≥2 entries. Clauses say "JSON của console entry" / "console entry `script_logs`" / "console entry `outcome` cancelled" without saying how to pick the send's entry vs the plugin's. The plugin entry's `request_id`, `request_name`, `workspace_name` (required fields of `ConsoleEntry`) are unspecified.
**Fix:** name both: "the send's entry has `request_id = id_R`; the plugin request's entry has `request_id = id_R`, `request_name = "<plugin id>: <METHOD> <host>"`…" (or whatever), and make clauses say "entry with `request_name == "Get me"`".

### P2-8 `plugin.missing` row: in `catalog.plugins` or not? (CONTEXT:264, 292; AC-08.d)
`PluginInfo` requires `manifest`; with the folder gone there is none. Is the settings row kept (status? `plugin_remove` allowed → `TrashBin` of nothing?) or dropped? UI (AC-31) and T0a need to know.
**Fix:** "a plugin whose files are missing/unreadable is dropped from `catalog.plugins` but its settings row is kept; `plugin_remove(id)` drops the row (no trash call, no error)". Add a clause.

### P2-9 Host parsing for the network grant can differ from the sender's parser (CONTEXT:279; AC-16; PLAN T2)
T2: "host từ `url::Url` hoặc tách tay", while `› Plugin crate` deps (line 273) exclude `url`. A hand parser that differs from reqwest's `url` parsing is a classic allowlist bypass (`http://127.0.0.1\@evil.test/`, `http://evil.test#@127.0.0.1`, userinfo, trailing dot `127.0.0.1.`, IPv6 `[::1]`, percent-encoded host). AC-16 has none of these edges.
**Fix:** mandate `url::Url` (add `url` to the plugin crate deps in `› Plugin crate` and T1 `Cargo.toml`; it is already a workspace dep) and add AC-16.e: `http://user@a.amazoncognito.com/` true; `http://127.0.0.1\@evil.test/`, `http://evil.test#@127.0.0.1/`, `http://127.0.0.1.evil.test/` false (with `["127.0.0.1"]`).

### P2-10 UI strings the tests pin have no en text in `› Fluent` (CONTEXT:319; AC-33.c, AC-34.e, AC-32.f)
AC-33.c pins "asks for more permissions" (`extensions-plugin-replace-body`, select `$widens`), AC-34.e pins "not enabled" (`auth-plugin-banner` select `$state`) — neither text is given. Also no text for `extensions-plugin-remove-body`, `extensions-plugin-secrets-caption`, `extensions-plugin-file-title`, `extensions-plugin-folder-title`. T0b can only assert substrings that are in the contract.
**Fix:** give the en string (with select variants) for each of these keys.

### P2-11 Auth type menu separator + Fixture GUI field labels unnamed (CONTEXT:226-227, 316, 47)
`auth-type` is `PopUp` = native `<select>` (no separator support; options keyed by `value`). AC-34.a asserts "option gạch ngăn" without a value/label/testid. AC-34.b pins labels "Client ID", "Client secret", "User pool", but Fixture GUI gives only the keys `client_id, client_secret (secret), user_pool`.
**Fix:** `› UI`: "separator = `<option disabled value="plugin:-">──────</option>`" (or `PopUp` gains a `separator` option kind — name it); Fixture GUI: full `fields` with labels.

---

## P3 — precision / nits

1. **Provides line order** (AC-31.d): expects `faker.email` before `faker.name` while the fixture manifest lists `["faker.name","faker.email"]` → say "Provides lines sorted by kind then name" in `› UI`.
2. **`window_open_extensions({item:"plugins"})`** (line 312, AC-34.e): meaning in the window (select first plugin row; none → first theme) is unstated; `open_extensions` (app/src-tauri/src/windows.rs:1615) forwards it verbatim, so it is a UI contract.
3. **Icon `puzzle`** (line 315): not in `app/ui/src/lib/ui/icons.ts` (`ICON_NAMES`, pinned by `icon.test.ts`); add the file to T16 `[file:]` and the icon name to the contract.
4. **`PluginCatalog.limits`** (line 267, AC-11.a): state "= `SharedOptions.plugin_limits`".
5. **`TemplateValues.functions` closure argument** (line 303): say it receives the name without `$` (`"faker.name"`).
6. **Serde vs D10 `reason`** (line 277): missing required key (`id`, `name`) or wrong type (`"abi":"1"`) → `"json"` or the field path? Say which.
7. **`sr_*` output edge cases** (lines 282-285): `{"error":{}}` (no message), `score` > 100 / non-integer, `headers` not `[[str,str]]` → state `Abi {reason}` (or `Failed {message:""}`).
8. **AC-12 table row** (line 61) says "output không phải JSON → `plugin.abi`" but no clause and no fixture produces non-JSON; add AC-12.d with a `bad_json` fixture or a placeholder on `fail`.
9. **AR-130 in Luật trích** (line 357) is not verbatim: "— phase này chặt hơn: không WASI linker nào (D8, NEEDS-CONFIRM 2)" is appended inside the quoted rule; move it to a note after the table.
10. **Reserved prefix / fixture collision:** prefix regex allows `process`, but `{{process.env.X}}` is classified as Env (template/src/lib.rs:138), so `process.*` overlay keys are unreachable → reserve `process`. `auth_http` and `auth_vars` both declare prefix `demo`, so a helper that installs both fails `prefix_taken`; give `auth_http` its own prefix or note it. AC-37 "Cách verify" filter `examples::` (line 86) matches nothing — the module is `examples_tests::` (PLAN T21, GATE `examples-wasm-match`). AC-21.d "(giữ 4 như trước)" pins `AUTH_FORMAT_VERSION`'s value — write "`== AUTH_FORMAT_VERSION` (< 11)".

---

## Cross-lens notes (not contract, seen while checking)
- T10 and T11 both edit `crates/engine/src/plugins/call.rs` and run in parallel after T9 (PLAN dispatch line); add `T11 [depends: T10]` or move T11's `call.rs` change into T9/T10.
- `register_external_theme` is an async `Engine` method; `EngineShared::new` (sync, no `Engine`) must register plugin themes "cùng đường" — name the shared helper (e.g. `ThemeRegistry::register_external(...)`) so T7/T8 do not both invent one.
