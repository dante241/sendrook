**Findings (most severe first)**

1. **P1, AC-03.a / Fixture F4:** `{"schema":` is 10 bytes, and serde_json reports an EOF here at **line 1 column 10**. Its own test suite has the same case: `{"a":` gives "EOF while parsing a value at line 1 column 5". T3 is told to take `line()`/`column()` from serde_json, so the expected `column:"11"` can never pass. Change it to `column:"10"` in the AC-03 row, in AC-03.a and in T3's `Hợp đồng:`.
2. **P1, Fixture W + AC-13.a/.b + AC-12.a + AC-15.a:** the model keeps the query out of `Request.url`. `RequestEdit::Url` moves the query into `params` and drops enabled rows that are not in the new URL text (`edit.rs` `apply`). So the AC-13 draft edit to `…/orders?page={{page}}&sort=desc` removes `api_key`. That makes the two `credential_dropped` warnings impossible, and the saved template's `url` would be `{{baseUrl}}/orders`. Changes needed:
   - Fixture W: write `url {{baseUrl}}/orders` with `params [page, api_key]`.
   - AC-13: make the draft change a `RequestEdit::Params` (add `sort=desc`), and assert on `url` and `params` separately.
   - Write the hand-made `paginated-get.req.yaml` with `params:`.
   - Define `TemplateInfo.url` in › Model as `sendrook_model::url::compose_url(url, params)` (or as the raw field). AC-12.a and the GUI fixture show the composed URL.
3. **P2, › Engine — themes:** only `themes()` is marked async, and `active_theme`/`effective_mode` sync. Nothing says whether `theme_preview/install/remove/export` and `register_/unregister_external_theme` need `.await`. T0a works black-box and "không nhìn code", so it cannot know. › Engine — templates says "async" for every method, including `subscribe_templates`, but the precedent `subscribe_specs` is sync. State async/sync for each method.
4. **P2, › Model serde:**
   - The built-in `sendrook-default` file is specified as `light: {}, dark: {}`, but `ThemeVariant.colors` (and `fonts`) have no `#[serde(default)]`.
   - The fixture `json-body.snippet.yaml` has no `headers` key, but `SnippetDef.headers` has no `#[serde(default)]`.
   - With typed deserialization, the built-in fails to load, and the snippet becomes a `request_template.parse` warning, which breaks AC-12.a.
   - Fix: add `default` to those fields in the contract.
5. **P3, AC-20.b / › UI:** the contract passes `applyAppearance(root, {accent: theme accent ?? system, focus_ring: system})`. But `Appearance` is `{accent: Rgba, focus_ring: Rgba}`: not a string, and not nullable. Also, `applyAppearance(null)` removes the inline `--accent`. Say that the theme accent is converted with `parseColor` to `Rgba`, and what `focus_ring` is when there is no system appearance (no system accent, as in tests). Otherwise the "exact value" assertion cannot be built.
6. **P3, clauses not fully split:**
   - AC-06: the table says "F3 → cài được", but AC-06.e only tests the preview warnings. Add `theme_install(F3)` → Ok.
   - AC-18: "mỗi thân ≤ 20 dòng" has no clause and no GATE step.
   - AC-27.c: give the call after `PromptDialog`: `template_save_snippet({name, snippet:{name, headers:[], body:<text>}, replace:false})`.
   - AC-28: "responsive extensions-vi" appears only in AC-29.d. Add an AC-28 clause or cite AC-29.d.
7. **P3, visual clauses turned into DOM/CSS tests (plan.md Step 1 item 4):** AC-23.b "chấm 8 px" and AC-25.a "URL mono" will be checked through `design-css`. Drop them; the `extensions-light/dark` regions in AC-29 already measure this.
8. **P3 (outside this lens):** T7's `[file: app/src-tauri/tests/]` is a path prefix of T0a's `app/src-tauri/tests/acceptance_m5a/m11a/`. `engine_ready` therefore won't run T0a and T7 together as the Dispatch line claims. List T7's pin files explicitly instead.

**Checked and correct:**
- Names the plan claims already exist do exist at HEAD: `set_user_settings_checked`, `insert_node`, `renew`, `spec_seen_lock`, `subscribe_specs`, `sensitive::{HEADERS,QUERY}`, `with_trash`, `open_workspace`, `native_theme`/`apply_native_theme`, `open_single`, `last_main`, `forward_workspace_events`, `on_window`/`eventually` in m9b, `windowLook`, `applyAppearance` (with `INLINE`), `listenWindow`, `rowMenu` in KvTable, `parentFor`, `openPinned`, `reasonKey`, `RUNTIME_GEOMETRY`, `FIXTURE_SCREENS`, every capability id, and `slugify` ("Frost (2)" → `frost-2`).
- All 30 `THEME_COLOR_KEYS` are in both `:root` and `:root[data-theme='dark']` of `tokens.css`. The contrast-more list matches the `@media` block.
- No type-name collisions with the existing `Template*`/`Theme` types.
- Every Nguồn rule code is quoted word for word in `### Luật trích`.
- `[manual]` is used only for native chrome or the real-app demo.
- The fidelity threshold is ≥ 98 % / SSIM ≥ 0.95, and the screens.json keys match the GATE scripts.

VERDICT: NEEDS-FIX