I couldn't write `agents/planning/sendrook/phases/M12-ai/research/scout-ui.md`. This session has no file-write tool and no shell, so the full report is below. Save it to that path as is. For the same reason I couldn't run `codegraph` from bash (R10); I used grep/glob/read, and viewed the PNGs as images.

# Scout: M12-ai UI (Assistant panel + AI/MCP settings)

## Summary
- **Mockups:** Only one artboard pair exists: `Assistant` / `AssistantDark`. It is the main window (`dc-import name="Main" res-tab="body"`) with a floating `.float-panel` (372 px wide) on the right, over the response pane. The background is not dimmed (`<!--nodim-->`).
- **No AI/MCP settings mockup:** `Settings.dc.html`, `SettingsDark` and `WorkspaceSettings` have no AI, MCP or provider rows (grep is empty). The Settings sidebar is General · Appearance · Language · Network · Privacy · Shortcuts · Data. An AI/MCP section has to be built from kit `Card`/`FormRow` with no reference, so it gets responsive coverage only.
- **What already exists for M12:**
  - `.float-panel` is already in `app/ui/src/lib/styles/components.css`, written in tokens.
  - The `sparkles` icon is registered in `lib/ui/icons.ts`.
  - `ds-icon-assistant` is in `ds.ftl`.
  - Every main-window fidelity pair (about 25) already masks the toolbar button at `x 1342, y 6, 30×32` with `phase: "M12"`, reason "Assistant toolbar button".
  - The phase list allowed in `fixture.test.ts` already includes `'M12'`.
- **Main trap:** `app/ui/src/lib/components/layout/shell.test.ts` currently asserts that nothing exists for the Assistant:
  - test "has no Assistant button and no window action buttons": no testid or aria-label matching `/assistant/i`, and no `[role="toolbar"]` in `toolbar`.
  - the toolbar-order test: no `.glass-grp` in the toolbar and no buttons after the trailing `.sp`.

  M12 must deliberately change both tests. The rule "no window action buttons" (ui.md › `WindowToolbar.svelte`) needs an exception for the Assistant toggle, or the toggle goes somewhere else. I found no D-decision covering this, so it is a decision for the user.
- **Estimate:** about 16 UI ACs (breakdown at the end).

## Files
- `docs/design/sendrook-ui/source/Assistant.dc.html`: the whole panel markup (described element by element below).
- `docs/design/sendrook-ui/source/AssistantDark.dc.html`: `<dc-import name="Assistant" dark="{{ true }}">`. It has its own source and its own board in `canvas.json`, so no `VARIANTS` entry is needed in `render-refs.sh`.
- `docs/design/sendrook-ui/screens/Assistant.png`, `AssistantDark.png`: 1440×900. Neither is in `tools/fidelity/refs/` yet.
- `docs/design/sendrook-ui/tokens/mac.css:548-549`: `.float-panel` (top 44, right 7, bottom 7, width 372, `--bg-sidebar` + blur, `--sh-glass` + shadow, z 4).
- `docs/design/sendrook-ui/UI-HANDOFF.md`:
  - :152 `FloatPanel` → `.float-panel` "Panel Assistant"
  - :180 Assistant icon `sparkles`
  - :243 screen row `Assistant` → `shell/AssistantPanel.svelte`
  - :245 dark list includes Assistant
- `docs/design/sendrook-ui/source/Main.dc.html:103`: the toolbar `.tb` "Assistant" (sparkles) links to `Assistant.dc.html`. It sits in the `.glass-grp` after a `.gsep`, between the code-xml button and panel-right.
- `app/ui/src/lib/styles/components.css:2499-2516`: `.float-panel` in tokens (`top: var(--h-pane)`, `right/bottom: var(--inset-side)`, `width: calc(var(--s1) * 93)`).
- `app/ui/src/lib/components/layout/shell.test.ts:52-63, 150-158`: the no-Assistant / no-action-buttons asserts.
- `app/ui/src/App.svelte:1061-1100`: window shell. `<main class="content">` holds `WindowToolbar` (the `tabs` snippet plus the view's own controls); this is where the panel and toolbar button mount.
- `app/ui/src/lib/components/settings/SettingsScreen.svelte:1-67`:
  - `SECTION_IDS` / `SECTIONS` (`id`, `icon`, `color` limited to `'gray'|'green'|'orange'|'teal'`, `rows` = Fluent keys searched by the Settings search).
  - Privacy row `settings-allow-outside` at :583.
- `app/ui/src/lib/components/settings/NetworkSettings.svelte:126-140`: the secret-field pattern to copy for an API key: `type="password"`, `autocomplete="off"`, placeholder `settings-network-secret-placeholder`, `storeSecret(e, { type: 'proxy', host }, 'password')` → `secret_set`. The value never goes into settings (`network.test.ts` `ac19_a_proxy_password_secret_set_not_in_settings`).
- `app/ui/src/lib/commands.ts:25-27, 82-84`: the `toggle-*` commands (`toggle-inspector`, `toggle-console`…), the model for a `toggle-assistant` command.
- `app/ui/src/dev/fixture.ts:27-92`: `FIXTURE_SCREENS`, `FixtureScreenModule {root, setup}`, `installFixture`.
- `app/ui/src/dev/main-window.ts`: `openMainWindow(ctx, {send:true})`, `foldResponseHeaders`, `focusUrl`, `shown`, `typeInto`.
- `app/ui/src/dev/screens/main.ts`, `mcp.ts`, `settings-privacy.ts`: templates (main window with a sent response; events played through `emitEvent`; Settings opened on a section).
- `app/ui/src/dev/fixture.test.ts`:
  - :79-120 `TABLE` (screen → root testid)
  - :206 "FIXTURE_SCREENS is exactly the screen table"
  - :467-520 per-phase `NEW_PAIRS` checks: keys allowed in a pair, PNG must be 1440×900, mask phases from an allow-list, responsive en + vi.
- `tools/fidelity/screens.json`: pair shape `{id, screen, theme, lang, artboard, note, regions, exempt, masks}`. The `"phase": "M12"` masks are at lines 88, 1892, 3696 … 47958.
- `tools/fidelity/render-refs.sh`: renders the refs from `screens.json` (`render-refs.sh Assistant AssistantDark`).
- `tools/fidelity/responsive.js:31-90`: `SCREENS` (e.g. `{ id: 'mcp', screen: 'mcp', theme: 'light', lang: 'en' }` plus `-vi`).
- `app/ui/src/lib/components/protocols/MessageLog.svelte`: the JSON-RPC log (`variant="jsonrpc"`), a candidate for the MCP server "Activity…" view.
- `agents/planning/sendrook/ARCHITECTURE.md:238-239`:
  - AR-131: opt-in, user's key in the keychain (AR-80), OFF by default, send only on click, show exactly what is sent, mask secrets (AR-83), never auto-send a request the AI generated.
  - AR-132: local servers bind `127.0.0.1`; opening them to the network needs an explicit Setting plus a warning; MCP serves trusted workspaces only and asks before every real send.
- `agents/planning/sendrook/REQUIREMENTS.md:127, 131`: UC57, UC61.

## Architecture (UI side)
- **Placement:** `App.svelte` adds a toolbar button that toggles a store such as `assistantOpen`, through a `toggle-assistant` command in `commands.ts` (palette label `palette-cmd-toggle-assistant`, optional shortcut in `shortcuts.ts` `DEFAULTS`, View menu entry through `menu://command`). When open, `AssistantPanel.svelte` (`.float-panel`) is absolutely positioned inside `main.content`, over the response pane.
  - The UI never builds the provider payload or masks anything itself (IPC contract, AR-131/AR-83). The engine returns the preview, and that preview is what gets sent.
- **Streaming:** use the existing pattern. Listen on a targeted event (e.g. `assistant://<id>` via `listenWindow`) **before** calling the start command, as `run://` and `session://` do (trap noted in ui.md › Runner "Start" and `stores/session.ts`).
- **MCP server card:** a `Switch` bound to settings (engine starts/stops the server) plus the connected-client status from an event (e.g. `mcp-server://changed`).
  - "Activity…" opens a Sheet listing the client's calls; `MessageLog` or kit `Table` fit.
  - "Asks you before it sends any request" means an approval `Alert` modelled on `TrustAlert` (kit `Alert`, default and cancel buttons). No mockup exists for it.

## Report

### 1. Assistant panel, element by element (Assistant.dc.html; same in dark)
Panel geometry, in window coordinates of the 1416×854 window box (window at x 12, y 34 in the 1440×900 board): x 1037, y 44, w 372, h ≈ 803. It sits below the toolbar row and covers the right part of the response pane.

| # | Element | Markup / kit | Content (mockup text) | Notes |
|---|---|---|---|---|
| 1 | Panel shell | `<aside aria-label="Assistant" class="float-panel">` | n/a | Use a new kit `lib/ui/FloatPanel.svelte` (HANDOFF lists `FloatPanel` as a kit element; it is missing from `lib/ui/`). The CSS is already in components.css; kit ownership rules (ui-consistency.test) mean the design class is styled only in the kit. |
| 2 | Header bar | `.bar` 40 px: `<b>` 13 px title, `.sp`, `.pop` min-width 150 | "Assistant" | Title left, picker right. |
| 3 | Provider/model picker | kit `PopUp` (native `<select aria-label="Assistant">`) | options "Claude · your key" (selected), "Local model (Ollama)", "Off" | Label pattern "<provider> · your key". "Off" turns the feature off (AR-131 default). There is no separate model field in the panel; model, key and endpoint belong in Settings. |
| 4 | Conversation area | scrolling column, padding 12, gap 10 | n/a | `flex: 1; overflow: auto`. Needs `data-hscroll` only if a code row scrolls sideways (responsive trap). |
| 5 | User message bubble | right-aligned, max 85 %, radius 12, `background: var(--accent)`, white text | "Write assertions for this response" | Use `--fg-on-accent`, not `#fff` (token guard). |
| 6 | Assistant reply | max 92 %, column gap 8, line-height 1.45 | "Here are three checks based on the body you received:" | Plain text; the streamed answer fills here. |
| 7 | Suggested assertions | `.box` > `.tbl` 3 columns (target · operator · expected), mono | `Status == 200`; `$.json.email matches .+@.+`; `$.json.roles contains "admin"` | Kit `Card` + `Table` (`table.data-table` required by ui-consistency). Values map to `AssertionsTable` `KINDS`/`OPS` (status, JSONPath; ops `==`, `matches`, `contains`). |
| 8 | Insert actions | `.btn.def` + `.btn` | "Add to Request" (default), "Copy" | Add → append assertion rows through the existing `RequestEdit::Assertions` draft edit (send the whole list; the engine keeps the draft). For a generated request: open as an unsaved draft, never sent automatically (AR-131). Copy → clipboard. One default button per area. |
| 9 | Data-sent preview | `<details open>` radius 8, `background: var(--fill2)`; `<summary>` 600 12 px; `.code` pre-wrap 11 px; `.cap` caption | Summary "What was sent to Claude"; code: `POST https://httpbin.org/post` / `Authorization: Bearer ***` / `X-Api-Key: ***` / `{"name":"Sendrook","email":"team@example.com",…}` / `→ 200 OK, 1.2 KB body`; caption "Secrets and auth were masked. Nothing is sent until you press Send." | Engine-built masked preview (AR-83). There is no kit disclosure; `details/summary` needs kit placement or a new prop. `--fill2` is mockup naming; the app token family is `--fill-*`. |
| 10 | Composer | footer, padding 10/12, `border-top: .5px solid var(--sep)`; `textarea.input` h 52 | placeholder "Ask about this request or response…" | Kit `TextField multiline rows≈2`. The mockup's `aria-label="Value"` is a placeholder; use a real label key. |
| 11 | Context toggle | `label.check` + checkbox (checked) | "Include response body" | Kit `Check`. Changes what the preview contains. |
| 12 | Send button | `.btn.def` right-aligned | "Review and Send" | Two steps implied by the caption: Review builds or opens the preview (#9), then Send. Whether it is one button that changes label or the preview has its own Send is not drawn; decide in discuss. |
| 13 | MCP server card | `.box` margin 0 12 12 > 2 × `.frow` | Row 1: "MCP server" + `<small class="mono">127.0.0.1:7731 · trusted workspaces only</small>`, `input.switch` on (aria "MCP server"). Row 2: "Connected: Claude Desktop" + small "Asks you before it sends any request", `.btn` "Activity…" | Kit `Card` + `FormRow` (`hintMono` for the address row) + `Switch` (takes effect at once) + `Button`. The address and port come from the engine. |
| 14 | Toolbar entry (Main.dc.html) | `.tb` `sparkles` in `.glass-grp`, aria "Assistant" | n/a | Kit `ToolbarButton icon="sparkles"`. Masked at `1342,6,30,32` in every main pair; remove those masks once it is drawn. |

States not drawn (need designing, then responsive coverage):
- Off / no key ("Set up in Settings…" empty state, kit `Empty`).
- Local model unreachable (`ErrorCard` with a code).
- Streaming in progress + Stop.
- Explain-error entry (from an `ErrorCard` or the response pane).
- Generate request from a description.
- MCP off / no client.
- The MCP per-send permission Alert.
- The Activity sheet.

### 2. Settings: AI / MCP fields (no mockup)
Settings follows System Settings style (sidebar sections, cards, changes apply at once, no Save button).

Proposed new section in `SECTIONS` (or rows added to Privacy):
- `id: 'assistant'`, `icon: 'sparkles'`.
- Tile colour purple (`ds-tile-purple = purple · assistant, GraphQL`). This means extending the `color` union in `SectionInfo`.
- Rows:
  - Assistant on/off (`Switch`, default off).
  - Provider (`PopUp`: OpenAI / Anthropic / Ollama / Off).
  - Model (text or PopUp).
  - API key (password field → `secret_set` with a new `SecretScope`, never in settings; NetworkSettings pattern).
  - Base URL / Ollama URL (mono `TextField`).
  - MCP server on/off (`Switch`).
  - Port (mono).
  - "Allow connections from the network" (off; a warning is required by AR-132).
  - Possibly a link to the trusted workspaces list (Privacy section).
- Each row's Fluent key goes into `rows` so the Settings search finds it.

Fixture: a new screen `settings-assistant` (copy `settings-privacy.ts`: mount `SettingsWindow`, click `settings-section-assistant`), responsive only (en + vi), as `settings-privacy` is today.

### 3. Fixture mode + fidelity for an `assistant` pair (light/dark)
1. **Screen module** `app/ui/src/dev/screens/assistant.ts`, root e.g. `assistant-panel`. Setup:
   - `ctx.data.settings` with assistant provider = Anthropic and a key present, MCP server on.
   - `ctx.mockIpc({ … })` with handlers for the new commands: preview build, start, MCP server status.
   - `await openMainWindow(ctx, { send: true })` (Post JSON → 200 echo, Body tab) and `foldResponseHeaders()`.
   - Click the toolbar `assistant-toggle`.
   - Type "Write assertions for this response" (`typeInto`), then trigger Review. The preview must be open, as in the mockup.
   - Play the reply through `emitEvent('assistant://<id>', …)` after the command is seen in `calls(...)` (same pattern as `mcp.ts`).
   - Emit the MCP status "Claude Desktop connected".
   - Blur focus (the mockup draws no focus ring), apart from what the mockup shows.
2. **Registry updates:**
   - Add `'assistant'` (and `'settings-assistant'`) to `FIXTURE_SCREENS` in `dev/fixture.ts`.
   - Add `['assistant', 'assistant-panel']` to `TABLE` in `fixture.test.ts`.
   - Add default handlers for the new boot commands in `fixtureIpc` (`dev/fixture-data.ts`) and in `tests/acceptance/harness.ts`, otherwise every screen and acceptance test that boots `App` fails with `engine.internal` on an unmocked command.
3. **Refs:** `tools/fidelity/render-refs.sh Assistant AssistantDark` → `refs/Assistant.png`, `refs/AssistantDark.png` (1440×900, `flush=1`; AssistantDark has its own source, so no `VARIANTS` entry).
4. **`screens.json` pairs:**
   - `assistant-light` (`screen: assistant`, `theme: light`, `artboard: tools/fidelity/refs/Assistant.png`)
   - `assistant-dark` (`theme: dark`, `AssistantDark.png`)

   Regions taken from the DOM, panel only (the main window underneath is scored by main-light and has its own D57/D59/D62/D63 deviations): header bar, conversation (bubble + reply + table + actions), preview card, composer, MCP card. The app and ref panel boxes should coincide horizontally (right-anchored). Vertically the app panel starts at `--h-pane`, because the request tabs joined the toolbar row (D62); the mockup starts at 44. Record this as the region offset.

   Masks: native chrome ×9 (copy from git-light), plus any streamed-text or cursor masks, each with a reason and phase. Add a `NEW_PAIRS`-style test in `fixture.test.ts` with an allowed-phase list.
5. **Remove the old masks:** delete the `"phase": "M12"` "Assistant toolbar button" mask in every main-window pair (about 25), since the button is now drawn and scored. Then re-run compare for all main pairs.
6. **Responsive:** add `{id:'assistant',…lang:'en'}` and `{id:'assistant-vi',…lang:'vi'}` (plus the settings section) to `SCREENS` in `responsive.js`. The 372 px panel with Vietnamese labels ("Review and Send", "Include response body", "Add to Request") is the clip risk. Kit buttons must not have a fixed width (AR-126).
7. **Recapture last:** any `.ftl` or `app/ui/src` edit makes `src_hash` stale. Run `capture.js` + `compare.py --screens assistant,…` + `responsive.js` as the final step, with `--evidence agents/planning/sendrook/phases/M12-ai/evidence/...`. The default evidence directory points at M4R.

### 4. Kit components to reuse (`app/ui/src/lib/ui/`)
| Need | Kit component |
|---|---|
| Toolbar toggle | `ToolbarButton` (icon `sparkles`) |
| Provider picker | `PopUp` |
| Composer | `TextField` (`multiline`, `rows`) |
| Context toggle | `Check` |
| MCP server toggle | `Switch` |
| Buttons | `Button` (`variant` default/normal) |
| Suggested assertions | `Card` + `Table` |
| MCP rows, Settings rows | `FormRow` (`hintMono`) |
| Empty / off state | `Empty` |
| Provider/local-model errors | `ErrorCard` |
| MCP per-send approval | `Alert` |
| MCP activity, add-key prompt | `Sheet` (+ `modal.ts` `holdModal`) |
| Provider badge | `Tag` / `StatusPill` |
| Settings section tile | `IconTile` |
| Icons | `Icon` |

Missing from the kit:
- `FloatPanel` (wrapper for `.float-panel`).
- A disclosure for `details/summary`.
- A chat bubble look, either as a `FloatPanel` sub-part or a kit prop. Outside `lib/ui`, no local styles on design classes are allowed.

Outside the kit, reusable:
- `components/protocols/MessageLog.svelte` (`variant="jsonrpc"`) for the activity log.
- `AssertionsTable` `KINDS`/`OPS` vocabulary for the suggested rows.
- `TrustAlert` pattern for the permission question.

### 5. i18n files likely needed (en + vi; parity enforced by `cargo test -p sendrook-i18n --test parity`)
- **New** `locales/{en,vi}/assistant.ftl` with `assistant-*` keys:
  - title, provider options (`assistant-provider-anthropic|openai|ollama|off`, "· your key")
  - composer placeholder and label
  - include-body
  - review / send / stop
  - preview summary `What was sent to { $provider }`
  - masked caption
  - add-to-request, copy, open-as-draft
  - empty / off states
  - MCP rows: `assistant-mcp-server`, `assistant-mcp-address { $addr }` ("· trusted workspaces only"), `assistant-mcp-connected { $client }`, asks-before, activity
  - permission Alert title / body / buttons
- `settings.ftl`: `settings-section-assistant`, row labels and hints (provider, model, API key, placeholder, base URL, MCP server, port, allow network + warning).
- `errors.ftl`: new `ai.*` / `mcp_server.*` (or similar) codes → `ai-…` keys; the code must also be added to `ERROR_CODES` / `WARNING_CODES` in `crates/engine/src/error.rs`.
- `palette.ftl` (`palette-cmd-toggle-assistant`), `menu.ftl` (View › Assistant), `shortcuts.ftl` if a shortcut is added.
- `ds.ftl` already has `ds-icon-assistant` and `ds-tile-purple`.

### 6. UI AC estimate: about 16
| # | AC |
|---|---|
| 1 | Toolbar toggle + command / palette / menu (shell tests rewritten) |
| 2 | Panel shell, header, provider PopUp incl. Off (OFF by default) |
| 3 | Composer + include-body |
| 4 | Review shows the engine-masked preview before anything is sent (AR-131/AR-83) |
| 5 | Send / stream / stop through the `assistant://` event |
| 6 | Insert assertions into the draft |
| 7 | Copy |
| 8 | Generate request → unsaved draft, never auto-sent |
| 9 | Explain-error entry |
| 10 | Off / no-key / unreachable error states |
| 11 | MCP server switch + address / status card |
| 12 | MCP per-send permission Alert |
| 13 | Activity sheet |
| 14 | Settings AI / MCP section with the keychain key field (never in settings) |
| 15 | Fidelity pairs `assistant-light` / `assistant-dark` + removal of the M12 masks |
| 16 | Responsive en/vi for `assistant` + `settings-assistant`, and i18n parity |

## Bổ sung bản đồ
- **Hook points:**
  - `App.svelte` `<main class="content">` (panel mount, absolute; `.float-panel` z 4).
  - `WindowToolbar` children slot (view controls) for the toggle.
  - `commands.ts` `COMMAND_IDS` + `defineCommands` (`toggle-assistant`).
  - `SettingsScreen.svelte` `SECTION_IDS` / `SECTIONS` (+ `color` union).
  - `NetworkSettings.svelte` `storeSecret` pattern for keys.
  - `dev/fixture.ts` `FIXTURE_SCREENS`.
  - `fixture.test.ts` `TABLE` / `NEW_PAIRS`.
  - `responsive.js` `SCREENS`.
- **Recipe "new floating panel":** kit `lib/ui/FloatPanel.svelte` (owns `.float-panel`) → `components/assistant/AssistantPanel.svelte` → state + IPC in `stores/assistant.ts` (listen before start) → `assistant.ftl` en + vi → `fixtureIpc` defaults + `harness.ts` → `screens/assistant.ts` → `screens.json` pair(s) + `render-refs.sh Assistant AssistantDark` → `responsive.js`.
- **Recipe "new Settings section":** `SECTION_IDS` + `SECTIONS` entry (rows = Fluent keys) → `settings-section-<id>` in `settings.ftl` → pane in `SettingsScreen` → fixture `screens/settings-<id>.ts` (click `settings-section-<id>`) → responsive entry.
- **Traps:**
  - `shell.test.ts` forbids any `assistant` testid/label and any `.glass-grp` or `[role=toolbar]` in the toolbar; change it on purpose (and check ui.md "No window action buttons").
  - About 25 `"phase":"M12"` masks must be deleted once the button exists, or the scored area silently stays masked.
  - The mockup panel top is 44 px, the app's `--h-pane` (tabs in the toolbar row, D62): offset the regions.
  - Use `--fg-on-accent`, not `#fff`; `--fill2` in the mockup is not an app token.
  - The new boot commands need defaults in `fixtureIpc` and `harness.ts`.
  - Recapture after any `.ftl` edit (`src_hash`).
  - Vietnamese labels in the fixed 372 px panel.
  - The UI must not mask or build the provider payload; it renders the engine preview, and that preview is exactly what gets sent.