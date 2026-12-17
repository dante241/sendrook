# M12B scout: app host, permission prompt, UI, fidelity (HEAD, after M12R)

## 1. Findings

### 1.1 App side: hosting a long-lived server (`app/src-tauri`)
- **`AppState`** (`lib.rs:42-59`) has these fields: `registry`, `idle`, `settings_path`, `data_dir`, `windows: windows::Windows`, `monitors: monitors::Scheduler`, `ai_streams: commands::ai::AiStreams` and `ai: Option<Arc<AiService>>` ("always `Some` while the app runs").
  - `app_state()` (`lib.rs` ~516-550) builds them all: `ai: Some(Arc::new(AiService::new(AiLimits::default())))`, then `monitors.reload(idle.all_monitors(), now_ms())`.
  - `setup` (`lib.rs:507-513`) calls `apply_shell`, `appearance::watch` and `monitors::start(app.handle())`.
  - `on_exit` (`lib.rs:600-604`) calls `monitors.stop()` and `remove_response_files()`. The process exits **without dropping `AppState`**, so stopping the server must be added here. `app_restart` already runs `on_exit` first.
- **There are two existing models for a long-lived task.**
  - **Monitors** (`monitors.rs:228 start`): one app-wide loop with no window. It is spawned in setup, waits on `select!{stop.cancelled(), wake.notified(), sleep}`, and is reloaded from `settings_set` (`state.monitors.reload(saved.monitors…)`). To reach a workspace by root it uses `engine_of(state, root)`, i.e. `registry.open(root)`.
  - **Mocks** (`windows.rs:384` `Windows.mocks: Mutex<Vec<(Weak<Engine>, Arc<Mocks>)>>`, plus `mocks_of` at 817 and `mocks_if_any` at 807): one set per engine, created lazily on first use. `forward_mock_events` sends `mock://traffic` and `mock://changed` only to API Design windows. `release()` (`windows.rs:1126-1135`) calls `mock_stop_all` when the engine's last API Design window closes.
  - The listener itself is `sendrook-mock` `serve.rs`: `bind(port)` binds `Ipv4Addr::LOCALHOST`, then `run(listener, running, events)` runs a hyper http1 accept loop with a 30 s `HEADER_READ_TIMEOUT`, a `CancellationToken` stop, and `MockPortInUse` / `MockBindFailed` errors.
  - `answer()` throws the body away and adds `Access-Control-Allow-Origin: *`. Its body handling and CORS must not be reused for MCP.
- **An MCP server is app-wide, not per engine.** It serves every trusted workspace and must not depend on any window, so it should follow the monitors model:
  - Add a field `mcp_server: …` to `AppState`, built in `app_state()` the same way as `ai`.
  - Start it in `setup` when the setting is on; re-apply it in `settings_set` next to `monitors.reload` (restart when enabled/port changes); stop it in `on_exit`.
  - Resolve workspaces through `registry.open(root)` / `engine_of`.
- **Settings change path:** `commands/settings.rs settings_set` does `set_user_settings_checked`, then `monitors.reload`, `apply_shell`, and `emit settings://changed` to every window. There is no other hook, so an `McpServer::apply(&saved.mcp_server)` call goes on this path.
- **Layering:**
  - The app already depends on the L5 crates `sendrook-ai`, `-mock`, `-load`, `-monitor`, `-report` and `-platform`, plus `tokio`, so `tokio::sync::oneshot` and `tokio::time::timeout` are available.
  - ARCHITECTURE reserves an L5 slot `mcp-server` (AR-01, no crate yet), and AR-132 covers it ("chỉ bind 127.0.0.1 … chỉ workspace đã trust … xin phép trước mỗi lần gửi").
  - An L5 `sendrook-mcp-server` may depend on engine and L0–L2, **not on `sendrook-ai` or `sendrook-mock`**. Two consequences:
    - The old outline's "reuse `mock/serve.rs`" means copying the roughly 30-line hyper loop or moving `bind` down a layer.
    - `ai::context::mask_leaks` is `pub(crate)` in `crates/ai/src/context.rs:84`. It is built from `sendrook_engine::leaks::PATTERNS` (`crates/engine/src/leaks.rs:25`, public) plus two AI-only `CONTEXT_PATTERNS`. **Move `mask_leaks` into engine `leaks`** (e.g. `leaks::mask(text) -> (String, u32)`) so `ai` and `mcp-server` share it. Otherwise mcp-server would need an L5→L5 edge.

### 1.2 Permission prompt: existing patterns
- **`TrustAlert`** (`components/trust/TrustAlert.svelte`) is a kit `Alert` (`holdModal`). Its actions are Trust (`variant default`, Return), Don't Run (Esc via `onclose`) and Review…
  - The question lives in a store, `lib/trust.ts`: `trustQuestion` writable plus a module-level `pending`. `ask()` drops the previous question (resolves `null`). `dropTrustQuestion()` exists. `sendWithTrust(send, review, {denyCancels})` is a **UI-initiated** round trip: an error code comes back, the user answers, the UI calls a command, then sends again.
  - It is mounted in `App.svelte:1241` and `RunnerWindow.svelte:92` (`{#if $trustQuestion}<TrustAlert …/>`).
  - Kit `Alert` props: `titleKey`/`title`, `message`, `actions[{labelKey, variant, testid, cancel?, run}]`, `children`, `icon`, `wide`, `onclose`, `testid`. `cancel: true` marks the safe answer, which gets focus, so for MCP **Deny = `cancel`**.
- **There is no Rust→UI ask-and-await pattern in the app today** (no `oneshot` anywhere in `app/src-tauri/src`). The closest are:
  - The detach transfer: `windows.rs:30 TRANSFER_TIMEOUT = 10 s`, `Transfer {…, deadline}` in a map, `expire()` sleeps and then discards, and the UI answers with a command (`window_ready`). That is a map of pending ids, a deadline, and an answer command.
  - The close round trip: `close_requested` emits `window://close-requested`, the UI asks, then calls `window_close`. It is only sent to a `booted` window (trap in `app.md`: never emit to a non-booted window or it waits forever).
  - The monitor failure card: Rust picks `windows::alert_target(app)` (`windows.rs:449`: the last focused main **or load test** window, else the first main window by label, else `None`). It emits `monitor://failed` via `emit_to`, and when `!any_focused(app)` (`:459`) it also uses `Notifier` / `OsNotifier` (`tauri-plugin-notification`). The UI side is `lib/monitor-alerts.ts` (`listenWindow('monitor://failed')`), mounted by `App.svelte` and `LoadTestWindow.svelte`.
- **Proposed MCP ask:**
  - Rust holds `PendingAsks: Mutex<HashMap<Id, oneshot::Sender<bool>>>` in the server or app state. It picks the target with `last_main` filtered to booted **main** windows; don't use `alert_target`, which may return a loadtest window that has no prompt mounted. It emits `mcp://ask {id, client, workspace, request_name, preview}` to that window, sends an OS notification and/or focuses the window when nothing in the app is focused, and waits with `tokio::time::timeout(60 s)`.
  - Possible endings: answer, timeout (`mcp_server.permission_timeout`), `notifications/cancelled`, target window `release()` (deny), or no main window (deny right away).
  - The UI answers with `mcp_server_answer(id, allow)` and Rust checks that the caller is the window it asked. On timeout or cancel Rust emits `mcp://ask-closed {id}` so the UI drops the Alert.
  - Serialize asks: one open at a time per app, queued in Rust, because the UI `ask()` pattern drops older questions.
- **Masked request for the prompt:** `Engine::export_snippet(id, lang, env)` (`crates/engine/src/export.rs:21`) is public. It builds the request with `preview(id, ctx)` (`pub(crate)`, `send.rs:1521`), then `export_mask` replaces sensitive headers and query values with `***`. It **refuses WebSocket, gRPC, MCP, Socket.IO and MQTT** (`ExportKindUnsupported`) and keeps `{{…}}` and Auth-origin rows as they are.
  - [INFERENCE] I did not verify whether auth secrets are already `***` coming out of `preview`. Check before using it as the "masked request".
  - Alternative display: `RunSentSheet.svelte` shows a `SentRequest` (method, url, version, headers with origin, already masked) in a `Sheet` + `Table`. That is a good look for "Show details" in the Alert or in Activity.

### 1.3 UI pieces
- **`AssistantPanel.svelte`:** the `FloatPanel` header (`assistant-provider` PopUp), the body, then the `footer` snippet (composer, only when `ready`), then the `extra` snippet, which currently holds `<div class="assistant-footer" data-testid="assistant-footer"></div>` (empty, reserved for M12B).
  - The card goes there and must render **even when the provider is Off or has no key**, because MCP is independent of the AI provider. `extra` is rendered unconditionally.
  - Closing the panel unmounts everything (`{#if assistantOpen}`), so the MCP state must live in a store, not in the panel.
- **`lib/ui/FloatPanel.svelte`:** props `label`, `testid`; snippets `header`, `children`, `footer`, `extra`; `extra` is rendered after `<footer class="foot">` with no wrapper styling. Position and surface come from the global `.float-panel` rule in `components.css`.
- **`stores/assistant.ts`:** `assistantOpen`, `toggleAssistant`, `explainTarget`, `exchange` and `review`/`send`/`stop`, plus `resetAssistant()` at window start. Put MCP status in a **new** store (e.g. `stores/mcp-server.ts`: status + activity + ask) rather than in `exchange`.
- **Settings:** `SettingsScreen.svelte:4` has `SECTION_IDS = [..., 'assistant']`, and `SECTIONS[assistant] = {icon 'sparkles', color 'purple', rows: [settings-assistant-provider, -base-url, -key, -scheme, -headers, -models, -test, -idle]}`. `rows` are the Fluent keys the settings search looks through.
  - `AssistantSettings.svelte` has `<section data-testid="settings-assistant">`, a privacy caption, then kit `Card` + `FormRow` blocks (provider; the kind's fields; headers `Table`; models).
  - M12B adds one more `Card` ("MCP server": switch, port, token Reset/Copy, client config) and the new row keys in `SECTIONS`.
  - The Settings window capability `capabilities/settings.json` currently allows `ai_key_state|models|test_connection`, `settings_get|set`, `secret_set`, … Any new command the Settings window calls goes there **and** into the exact set in `tests/contract.rs`.
- **Activity sheet patterns:**
  - `Sheet` kit (`RunSentSheet`, `MonitorSheet`, `SaveLoadTestSheet`).
  - A table log in `apidesign/MockTraffic.svelte`: a `traffic` store map with `TRAFFIC_MAX`, rows keyed by `seq`, `Table` + `MethodBadge` + an `Empty` state + a "last N" caption, fed by the `mock://traffic` event.
  - `protocols/MessageLog.svelte` (JSON-RPC log).
  - Activity… is best done as a `Sheet` (`width="table"`) with a `Table` of `{seq, at, client, tool, workspace, request, decision, status}`.
- **i18n:** `locales/{en,vi}/assistant.ftl` (the repo-root `locales/`, not `app/ui/src/locales`) holds `assistant-*` keys. Add `assistant-mcp-*` keys there and `settings-assistant-mcp-*` keys in `settings.ftl`.
  - Codes `mcp_server.*` give keys `mcp_server-<code>` in `errors.ftl`, plus `ERROR_CODES`/`WARNING_CODES` in `crates/engine/src/error.rs`.
  - Rules: en + vi; no em dash in `.ftl`; the closing `}` of a select is indented; `parity` test. Watch for an id clash with the existing MCP *client* area `mcp-*` (`mcp.ftl`), so prefix with `assistant-mcp-` / `mcp_server-`.
- **Style guards:** `lib/styles/no-hardcoded-style.test.ts` (tokens only, `var(--hairline)`, 3px `--focus` ring; a new components directory must become a guarded source tree, checked at `:662`) and `ui-consistency.test.ts` (no local rules on design classes; toggles only through `Switch`/`Segmented`).
  - A new **component folder** must also go into `tests/acceptance/design-tokens.test.ts` `COMPONENT_DIRS` (KNOWLEDGE M12A TZ). Simplest is to keep the new files in `components/assistant/`.
  - Tokens are only in `lib/styles/tokens.css`.

### 1.4 Mockup: MCP card (`Assistant.dc.html:55-58`, `Assistant.png`/`AssistantDark.png` 1440×900)
- Under the composer (top hairline, textarea, "Include response body" ticked, **Review and Send**) sits a `.box` (kit `Card`) with `margin: 0 12px 12px` and two `.frow` rows:
  1. Left column: label **"MCP server"**, and under it a small mono caption **"127.0.0.1:7731 · trusted workspaces only"**. On the right: a **switch, on** (accent), `aria-label="MCP server"`.
  2. Left column: label **"Connected: Claude Desktop"**, and under it a small caption **"Asks you before it sends any request"**. On the right: a normal button **"Activity…"**.
- Panel x 1037 w 372 in a 1416×854 window at (12, 34). Ref card box `[1037,730,372,117]`; the M12B mask is `x1049 y735 w348 h100`. The ref composer is at y 618-730.
- The dark artboard has the same layout. The header PopUp reads "Claude · your key".

### 1.5 Fidelity (`tools/fidelity`)
- **`screens.json`:** pairs `assistant-light` (~line 59049) and `assistant-dark` (~59420), screen `assistant`, refs `tools/fidelity/refs/Assistant(.png|Dark.png)`.
  - Regions (`app` = `ref` unless noted):

    | Region | Box |
    |---|---|
    | `assistant header` | `[1037,44,372,40]` |
    | `assistant conversation` | `[1037,84,372,220]` |
    | `assistant preview` | `[1037,304,372,194]` (WARN 0.939, cause AC-24.f) |
    | `assistant composer` | **app `[1037,730,372,112]`, ref `[1037,618,372,112]`** (bottom-aligned "because no card") |

  - Exempt areas: "window behind the panel"; "panel body below the preview" (app `[1037,498,372,232]`, ref `[1037,498,372,120]`); "MCP server card" (app `[1037,842,372,5]`, ref `[1037,730,372,117]`).
  - Masks: 10 `native`, one `M12B` (reason contains "MCP server card (MCP server switch, Connected client, Activity…)"), one `D46` (Review and Send disabled, at ref y 700), and in light only four 1 px `D49` field-border strips.
  - Masks are in **ref coordinates** and move with each region's ref box (README §Regions).
- **Gate:** `compare.py` `PIXEL_TOLERANCE 16`, `PIXEL_MIN 98.0`, `SSIM_MIN 0.95`, `BLOCK 16`. The pair is judged on the union of its regions; a region below the thresholds on its own is only a WARN. Stale capture (`src_hash` of `app/ui/src` + `locales`) means FAIL.
  - Capture with `capture({screens:['assistant']})` (`capture.js`, Bun via omp eval, headless Chrome at DSF 1, dev server `pnpm -C app/ui dev --port 5191 --strictPort`).
  - M12A command: `python3 tools/fidelity/compare.py --evidence <M12A evidence>/fidelity --screens assistant,settings`. Results: assistant-light 99.17 %/0.959, assistant-dark 98.95 %/0.956, settings-light/-dark about 99 %.
  - Responsive check: `node tools/fidelity/responsive.js --check --evidence …/responsive`, with rows `assistant`, `-checks`, `-off`, `settings-assistant` (+ `-vi`) (`responsive.js:105-112`).
  - `settings-assistant` has **no artboard pair** (responsive only). The `settings-light/-dark` pairs carry one `D39` mask on the Assistant sidebar row (AC-29.c), so there is no M12B mask in the settings pairs.
- **Fixture:**
  - `app/ui/src/dev/screens/assistant.ts`: `assistantAnswered(ctx)` sets `ai: assistantSettings()`, calls `ctx.mockIpc(assistantHandlers())`, `openMainWindow({send:true})`, `assistantOpen.set(true)`, types the question, clicks include-body, Review, then Send, and waits for `assistant-artifact`.
  - `fixture-data.ts:1756 assistantHandlers` mocks `ai_key_state`, `ai_prepare` and `ai_send`.
  - `fixtureIpc` defaults (`:1880`): `ai_*` throw `engine.internal` (a new MCP status command needs a default handler there too).
  - Screens are registered in `dev/fixture.ts:92-95` and the screen→root map in `dev/fixture.test.ts:121-124`.
- **Pins that M12B must update when it removes the masks** (KNOWLEDGE: "a fidelity mask removed in a later phase breaks the earlier phase's pin test"):
  - `dev/fixture.test.ts:1077` AC-29.a: phases must equal `['D46','D49','M12B','native']` / `['D46','M12B','native']`, exactly one M12B mask, region names equal `PANEL` (4), and no holes on either side.
  - The allowed-phase lists at `:392` and `:503` (`'M12B'` in the arrays; it can stay).
  - `tests/acceptance/m4r/fixture.test.ts` screen table.
  - README §assistant text.

### 1.6 IPC conventions
- Commands live in `commands/<domain>.rs` and are thin, `≤ MAX_BODY_LINES` (contract test). Each is `#[tauri::command] #[specta::specta]` and takes `WebviewWindow<R>`, with the engine resolved from `windows::engine(&window)` and never from a label in the payload. Errors go through `error_info` and `internal`.
  - Name check (`tests/contract.rs:1407 is_command_name`): the domain is the text before the first `_` and must be lowercase, so `mcp_server_status` has domain `mcp`. The MCP *client* already uses `mcp_list` and `mcp_call` (`build.rs:178-179`), so pick unambiguous verbs (`mcp_server_status|set|answer|activity|token_reset`).
- **Registration chain (from `app.md` "New IPC command"):**
  1. `collect_commands![… ::<tauri::Wry>]` in `specta_builder` (`lib.rs`).
  2. `COMMANDS` in `build.rs` (`AppManifest::commands`; without it every command is allowed).
  3. `allow-<cmd>` in `capabilities/default.json` (main + `workspace-*`), plus `settings.json` when the Settings window calls it.
  4. `tests/contract.rs` (`COMMANDS`, signature table, exact per-capability sets).
  5. `tests/bindings.rs` signature list.
  6. `tests/acceptance_m2/contract.rs` list.
  7. `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings` (never hand-edit `bindings.ts`).
  8. Event-only payload types get `.typ::<T>()` in `specta_builder`.
- **Events:** characters `[A-Za-z0-9-/:_]`. Every emit goes through `windows::emit` (all windows) or `emit_to` (one label) (M7A-D68: one emit lock).
  - Existing: `ai://<stream_id>` (targeted), `mock://traffic|changed` (API Design windows), `monitor://ran` (all), `monitor://failed` (target), `settings://changed`, `themes://changed`, `plugins://changed`.
  - Suggest `mcp://ask` and `mcp://ask-closed` (targeted) and `mcp://status` + `mcp://activity` (all, or main + settings).
  - UI: `listenWindow` for targeted events, `ipc.listen` for app-wide ones.

### 1.7 Test conventions
- **Rust:** no new `tests/*.rs`, `tests/<dir>/main.rs` or `[[test]]` (`.omp/rules/rust-tests.md`).
  - App IPC tests go into `tests/run_ipc/` as a new module next to `ai_ipc.rs` (`mod mcp_server_ipc;` in `run_ipc/main.rs`).
  - Acceptance goes into `tests/acceptance_m5a/` as `mod m12b;` (as `m12a/{mod,ipc}.rs`), run with `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12b::`.
  - Use `on_window` + `eventually` from `acceptance_m5a/support.rs` (a Tauri `listen` racing an emit can stay pending, KNOWLEDGE). Use `MockRuntime`, with `memory_stores()` in place of the keychain.
  - Clause-coded names (`ac07_b_*`).
- **UI unit:** vitest files next to the code (`AssistantPanel.test.ts`, `AssistantSettings.test.ts`, `assistant.test.ts`). Tests load components via `import.meta.glob` so red tests compile before the component exists (as `trust-alert.test.ts` does).
- **UI acceptance:** `tests/acceptance/m12b/*.test.ts` plus a `helpers.ts` like `m12a/helpers.ts` (on top of `../harness`: `boot`, `emitEvent`, `calls`, `ipcLog`, `tr`, `byTestId`). Unmocked commands fail with `engine.internal`, so add handlers. Lookups use `data-testid`, role and Fluent text only. Run with `pnpm -C app/ui test:acceptance tests/acceptance/m12b`.

## 2. Proposed shape and options

| Piece | Where | Note |
|---|---|---|
| Server state (listener, token check, `Origin` check, client name, activity ring, pending asks) | new L5 `crates/mcp-server` (AR-01 slot) or the app | L5 keeps the app thin (AR-61); the app only wires it. Needs the `layering.rs` `allowed()` + ARCHITECTURE table updated in the same commit. |
| `mask_leaks` | move to `sendrook_engine::leaks` | Avoids an L5→L5 `ai` edge; `ai::context` then calls it. |
| Hyper loop | copy the shape of `mock/serve.rs` (no CORS `*`, read body with a cap) | `mock` is L5, so it cannot be imported. |
| Ask/answer | app: `PendingAsks` + `oneshot` + `timeout(60 s)`; port trait `Asker` declared in mcp-server and implemented in the app | Port declared where it is needed (rule). The CLI stdio bridge has no `Asker`, so it denies. |
| `AppState.mcp_server` | built in `app_state()`, started in `setup`, `apply()` in `settings_set`, stopped in `on_exit` | Same as `monitors`. |
| Settings | `UserSettings.mcp_server {enabled, port}` (model, keeps `extra`) | Fixture `fixture-data.ts` `userSettings` must get the fields (KNOWLEDGE T45). |

**Option A (rejected): ask in any focused window, including loadtest.** The prompt would have to be mounted in every window type.
**Option B (recommended): ask in main windows only.** Use `last_main`, else `mains_of`, mount the prompt once in `App.svelte`, and send an OS notification when the app is not focused.
**Option C: no main window → deny at once.** This follows NEEDS-CONFIRM 7: "a send … refused".

## 3. Risks
- Tests build many apps in one process (`Windows.emitting` comment). A server that binds 7731 by default collides, so tests must use port 0 or keep the server off by default. Add a port override in `AppOptions` or make the setting default off; AR-131/132 point to off by default.
- Two modals: an MCP Alert and a `TrustAlert`/close prompt in the same window at the same time can clash under `holdModal` stacking. The MCP prompt should wait until no other Alert is open, or Rust should queue asks.
- The panel unmounts on close, so the card's state must survive in a store that is fed by events even while the panel is closed.
- `extra` renders below `footer`. With the composer bottom-aligned the card pushes the composer up, so the region and exempt geometry changes (see §4).
- `export_snippet` refuses non-HTTP kinds, and auth masking is still unverified. The prompt may show an unmasked bearer token if `preview` resolves secrets; this needs a test with a secret env var and Bearer auth.
- Stale captures: any `.ftl` or UI edit after capture fails `compare.py`, so recapture as the last task (M8B-D12).
- The `mcp-*` i18n namespace is already used by the MCP client.

## 4. Rough AC list
- **AC-a:** `assistant-light/-dark` without an `M12B` mask.
  - New region `assistant mcp card` with app = ref `[1037,730,372,117]`.
  - `assistant composer` app box = ref `[1037,618,372,112]`.
  - "panel body below the preview" is 120 px on both sides.
  - The "MCP server card" exempt area is removed.
  - Both pairs pass ≥ 98 % / SSIM ≥ 0.95.
  - AC-29.a pin updated (phases `['D46','D49','native']` / `['D46','native']`).
- **AC-b:** The fixture `assistant` shows the card with the switch on, "127.0.0.1:7731 · trusted workspaces only", "Connected: Claude Desktop" and "Activity…". New `mcp_server_status` default handler in `fixtureIpc`.
- **AC-c:** The card renders with provider Off or no key (`assistant-off` screen), and responsive rows `assistant*` (+`-vi`) have 0 findings at 3 sizes.
- **AC-d:** The switch calls `settings.update` (revision-checked). Rust starts or stops the listener in `settings_set`. A port in use shows `mcp_server.port_in_use` in the card, not a toast.
- **AC-e:** A send tool targets the booted main window focused last with `mcp://ask`. The Alert shows client, workspace, request and the masked request (no secret value; `***`). Deny is focused and Esc denies. Allow calls `mcp_server_answer(id, true)`.
- **AC-f:** No answer within 60 s gives `mcp_server.permission_timeout`, and `mcp://ask-closed` removes the Alert. Closing the window denies. With no main window the request is denied with no event. An answer from another window is refused.
- **AC-g:** Two concurrent sends give one Alert at a time, the second after the first is answered.
- **AC-h:** Activity… opens a `Sheet` table, newest last, capped at N, with the decision and status per call; it updates live on `mcp://activity`.
- **AC-i:** Settings › Assistant gains an "MCP server" `Card` (switch, port, token Reset/Copy config). New `rows` keys are found by settings search. Its commands are in `capabilities/settings.json` + contract.
- **AC-j:** All new commands are `<domain>_<verb>`, ≤ 20-line bodies, have bindings regenerated, and the contract/bindings/acceptance_m2 lists are updated. No new test binary.
- **AC-k:** `on_exit` stops the listener (the port is free after exit/restart in an IPC test).
- **AC-l:** en + vi keys `assistant-mcp-*`, `settings-assistant-mcp-*` and `mcp_server-*`; parity passes; no em dash.

## Bổ sung bản đồ
- **Entry points:**

  | Concern | Where |
  |---|---|
  | State and lifecycle | `AppState` (`lib.rs:42`), `app_state()`, `setup` (`lib.rs:507`), `on_exit` (`lib.rs:600`) |
  | Settings hook | `settings_set` (`commands/settings.rs`) |
  | Long-lived loop model | `monitors::start` |
  | Picking the target window | `windows::{alert_target, any_focused, run_command, release}` |
  | Prompt UI | `lib/trust.ts` `ask`/`sendWithTrust`, `TrustAlert.svelte`, kit `Alert` (`cancel`) |
  | Panel and store | `AssistantPanel.svelte` `extra` → `assistant-footer`; `stores/assistant.ts` |
  | Settings UI | `SettingsScreen.svelte` `SECTIONS`; `AssistantSettings.svelte` |
  | Fidelity | `tools/fidelity/screens.json` `assistant-light/-dark`; `dev/screens/assistant.ts`; `dev/fixture-data.ts` `assistantHandlers`/`fixtureIpc`; `dev/fixture.test.ts` AC-29.a |

- **To add an MCP command:** `commands/mcp_server.rs` → `specta_builder` `collect_commands!` → `build.rs` `COMMANDS` → `capabilities/default.json` (+`settings.json`) → `tests/contract.rs` + `tests/bindings.rs` + `acceptance_m2/contract.rs` → `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings` → `ipc.call` in the UI → handler in `fixtureIpc` + `tests/acceptance/harness.ts`.
- **To ask the user:** the server calls `Asker::ask(preview)`. The app inserts a `oneshot` into `PendingAsks`, `emit_to(last booted main, "mcp://ask")`, and awaits `timeout(60 s)`. The UI store sets the `mcpAsk` question, `App.svelte` mounts `McpAskAlert`, and the answer comes back through `mcp_server_answer`, which checks the caller label and resolves the `oneshot`.
- **To remove the M12B masks:** fill `assistant-footer` → move the composer app box to 618 → add the card region → drop the mask and exempt → update the AC-29.a pin + README → `capture.js` + `compare.py --screens assistant` + `responsive.js` as the last step.
- **Traps:**
  - `AppState` is not dropped on quit, so stop the listener in `on_exit`.
  - Never emit an ask to a non-booted window.
  - `alert_target` can return a loadtest window.
  - Default port 7731 in multi-app tests.
  - `mask_leaks` is `pub(crate)` in an L5 crate.
  - Mock `answer` CORS `*` must not be copied.
  - `export_snippet` refuses non-HTTP kinds.
  - New component folder → `COMPONENT_DIRS`.
  - New `UserSettings` fields → fixture data.
  - Recapture after any `.ftl` edit.

---

The decisions that matter most for planning:

1. **Host it like the monitor loop, not like mocks.** The MCP server is app-wide: build it in `app_state()` next to `ai` (a new `AppState.mcp_server` field), start it in `setup`, re-apply it in `settings_set` beside `monitors.reload`, and stop it in `on_exit`. The app never drops `AppState` on quit, so `on_exit` is the only place cleanup runs. Mocks are per engine and stop when the last API Design window closes, which doesn't fit.
2. **Layering changes the old outline.** A new L5 `mcp-server` crate can't use `sendrook-mock`'s `serve.rs` or `sendrook-ai`'s `mask_leaks` (which is `pub(crate)` anyway). Copy the hyper loop shape without its `Access-Control-Allow-Origin: *`, and move `mask_leaks` into `sendrook_engine::leaks` so both crates share it.
3. **The permission prompt has no existing pattern to copy.** `TrustAlert`/`sendWithTrust` starts from the UI, and the app has no `oneshot` today. Proposed: pending asks with a 60 s timeout, `mcp://ask` sent to the booted main window focused last, an answer command that checks the caller, and `mcp://ask-closed` on timeout or cancel. Rust should queue asks so only one Alert shows at a time. `alert_target` is wrong here because it can pick a loadtest window that has no prompt.
4. **Masked request is unverified.** `export_snippet` masks sensitive headers and query values but refuses WebSocket/gRPC/MCP/Socket.IO/MQTT and keeps auth-origin rows as they are. I didn't confirm that auth secrets arrive masked; this needs a test with a secret env var and Bearer auth.
5. **The card goes in the panel's empty `assistant-footer` slot.** It must render even when the provider is Off or has no key, and its state needs its own store because closing the panel unmounts it.
6. **What fidelity needs to drop the M12B mask:**
   - add a card region at `[1037,730,372,117]`;
   - move the composer's app box to y 618;
   - shrink the "panel body below the preview" exempt area to 120 px and remove the card exempt area;
   - update the AC-29.a pin in `dev/fixture.test.ts:1077` and the README;
   - add a default status handler in `fixtureIpc`;
   - recapture last.

   Gate is 98 % / 16/255 / SSIM 0.95. `settings-assistant` is responsive-only.
7. **Command and test layout.** `mcp_server_*` passes the `<domain>_<verb>` check (domain `mcp`), but `mcp_list`/`mcp_call` and the `mcp-*` i18n keys already belong to the MCP client. Use `assistant-mcp-*` and `mcp_server-*` keys. Add the full registration chain and put tests in existing binaries only: `run_ipc` module plus `acceptance_m5a` `mod m12b`.
8. **Port 7731 in tests.** Tests build many apps in one process, so a default bind to 7731 would collide. Default the server off (which also fits AR-131/132) or add a port override in `AppOptions`.
