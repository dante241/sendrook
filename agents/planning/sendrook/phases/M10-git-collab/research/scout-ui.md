# M10 scout: Git UI (artboards, attach points, IPC, tests, fidelity)

## Summary
- **Git artboard = a separate window.** It has a Source Control sidebar and a content area with a field-by-field merge-conflict table and recent commits. It has no status bar, no tab row and no workspace switcher, so it matches the window precedent (Runner, `apidesign-<ULID>`), not a view inside the main window.
- **The main window also has Git parts in the `Main` artboard:**
  - a 30 px **Git bar** at the foot of the sidebar: `main`, `↑1 · 2 changed`, link `Commit…` that goes to `Git.dc.html`;
  - a **git status letter** at the end of request rows (`M` on Post JSON, `A` on Create user).
- **31 fidelity pairs already mask these with `phase: "M10"`.** Each has one "Git bar at the foot of the sidebar" mask at 0,821 241×33. Most also have two "git status letter on a sidebar row" masks at 207,261 and 207,381, 24×22. M10 must make them real and remove the masks, as M9B did with its gate `no-m9-phase-masks`.
- **`FileConflict` is not a git merge conflict.** It is the external "changed on disk" dialog (UC31, AR-25). Its copy mentions "A git pull updated this request…", but it was built in **M1** as `tabs/ConflictDialog.svelte` (testid `conflict-alert`, fixture `file-conflict`, pair `file-conflict-light`). M10 reuses it unchanged when a pull rewrites a request that has a draft.
- **Refs:** `tools/fidelity/refs/Git.png` and `GitDark.png` do **not** exist yet. The exports exist in `docs/design/sendrook-ui/screens/Git{,Dark}.png`, and both boards are in `canvas.json` (1440×900). Produce the refs with `tools/fidelity/render-refs.sh Git GitDark` once pairs naming them are in `screens.json`. No `VARIANTS` entry is needed, because `GitDark.dc.html` is its own board (`dc-import Git dark=true`).
- **Kit gaps:** no multiline text field (TextField is `<input>` only), and `PopUp` has no leading icon or caption slot (the branch picker shows a git-branch icon, the branch name in bold and `↑1 ↓2`).

## Files
- `docs/design/sendrook-ui/source/Git.dc.html`: the full artboard; `GitDark.dc.html` is the same with `dark=true`.
- `docs/design/sendrook-ui/source/Main.dc.html`: sidebar row `{{ r.git }}` (`<span class="dim" style="font-family: var(--mono); font-weight: 600">`), sample data `git: 'M'` / `git: 'A'`, foot bar `.bar.bot` (height 30, padding 0 14px, gap 8).
- `docs/design/sendrook-ui/source/FileConflict.dc.html`: the AR-25 dialog over a dimmed Main.
- `docs/design/sendrook-ui/UI-HANDOFF.md` §5: sidebar order ends with "→ thanh Git". §6: icon `git-branch`. §7: `Git` = "Git — UC53, 59", suggested `routes/Git.svelte`, dark variant listed.
- `tools/fidelity/{README.md, screens.json, render-refs.sh, capture.js, compare.py, responsive.js}`: the gate.
- `app/ui/src/App.svelte`: the `<aside class="side" data-testid="sidebar">` block (`side-top`, then `Sidebar` or `DocsNav`). The Git bar goes after `Sidebar`, inside the aside.
- `app/ui/src/lib/components/sidebar/Sidebar.svelte`, snippet `treeRow`: where the row badge goes.
- `app/ui/src/lib/stores/workspace.ts`: `WorkspaceState { tree, warnings, conflicts }` and `onChanged` (`workspace://changed`, from `forward_workspace_events`).
- `app/src-tauri/src/menu.rs`, `BAR`: the native menu bar (Window bar has `Command("api-design","menu-window-api-design")`).
- `app/ui/src/lib/commands.ts`: `CommandId`, `COMMAND_IDS`, `registerCommands`, `executeCommand`.
- `app/ui/src/lib/shortcuts.ts`: `DEFAULTS`.
- `app/src-tauri/src/commands/mock.rs`: the M9B command module pattern.
- `app/src-tauri/capabilities/{default.json (main, workspace-*), apidesign.json (apidesign-*)}`.
- `app/src-tauri/src/windows.rs`: `WindowSpec::api_design`, `is_api_design`, `open_api_design`, `emit` / `emit_to`.
- `crates/engine/src/git.rs`: existing git CLI use (`GIT`, `available`, `init_repo` for New Workspace).
- `app/ui/tests/acceptance/m9b/*` and `m9a/helpers.ts`: UI acceptance precedent.
- `app/ui/src/dev/fixture.ts` `FIXTURE_SCREENS`, plus `dev/screens/<screen>.ts` and `fixture-data.ts`.

## Git artboard, precisely (1440×900 board, macOS desk)
- **Desk:** menu bar `Sendrook File Edit View Request Window Help`. The `.win` window is found by `find_frame`; it is expected at about 12,34, 1416×854, as for Runner and ApiDesign [INFERENCE: same desk markup].
- **Left `aside.side` (aria-label "Source control")**, top to bottom:
  1. `side-top`: traffic lights only.
  2. Branch picker (`pop plain`, 26 px high, full width, padding 0 10px 8px): git-branch icon 13 px, **`feature/orders-v2`** (600 weight), caption `↑1 ↓2`, up/down chevron. Options: `feature/orders-v2`, `main`, `release/1.4`, `New Branch…`.
  3. `nav` (flex 1, padding 0 10px):
     - section **Conflicts**: row selected (`row on`): `!` + `orders/create-order.req.yaml`;
     - section **Changes**: rows are `<label class="row">` with a Stage checkbox, a letter coloured like a method badge (width 14 px), then the path:
       - ☑ `M` (m-put colour) `demo/post-json.req.yaml`
       - ☑ `A` (m-get) `users-api/create-user.req.yaml`
       - ☐ `M` `environments/dev.env.yaml`
       - ☐ `D` (m-del) `legacy/old-login.req.yaml`
  4. Commit box (padding 10, top hairline `.5px var(--sep)`, column gap 8):
     - textarea `.input`, 54 px high, padding 6px 8px, text `feat: add create-user request`;
     - row (gap 6): default button **`Commit 2 Files`** (flex 1; the count = staged rows), then pop-up **`Push`** ▾ with options `Push`, `Pull`, `Fetch`, `Force push…`.
- **Right `main.content`:**
  - `header.tbar`: title **`create-order.req.yaml`** + subtitle `Merge conflict · pulled 2 commits from origin`; spacer; buttons `Use Mine`, `Use Theirs`, default **`Mark Resolved`**.
  - `.bar` 36 px: caption `Resolve field by field. Only the request this file describes is affected.`
  - Scroll body (padding 14, gap 12):
    1. `.box` > `table.tbl` with columns `Field` (18 %) · `Mine (feature/orders-v2)` · `Theirs (origin/main)` · `Keep` (150 px, `.seg` Mine/Theirs):

       | Field | Mine | Theirs | Keep |
       |---|---|---|---|
       | `url` | `{{baseUrl}}/v2/orders` | `{{baseUrl}}/orders` | Mine |
       | `headers.Idempotency-Key` | `{{$uuid}}` | `—` (dim) | Mine |
       | `body.currency` | `"VND"` | `"USD"` | none chosen |
       | `settings.timeout` | `—` (dim) | `5000` | Theirs |

       Values are mono. A row with no choice means Mark Resolved must wait for every row [INFERENCE].
    2. Heading **`Recent commits`** (12 px, bold), then `.box` > `table.tbl` (sha 80 px · message · who and age 120 px dim):
       - `9de62d2` chore: rename staging host · an · 2h
       - `f690551` feat: orders v2 requests · you · 5h
       - `5c70b64` docs: Users API overview · minh · 1d
- **Main-window Git bar** (Main artboard): git-branch icon · `main` (fg) · `↑1 · 2 changed` (dim) · spacer · link `Commit…`.
- **Row letter:** dim mono 600, at the end of the row (x about 207..231 of the window).

## Architecture: where M10 plugs in
- **UI never computes git** (AR-04 style). The engine owns status, the mapping from file path to node id, and the per-field conflict model (parsed from ours/theirs YAML). The UI shows `GitStatus` and sends choices.
- **Events:** a new per-window event `git://changed` (`windows::emit_to` to `labels_of(engine)`, plus UI `listenWindow`). Keep it separate from `workspace://changed`: tree events stay as they are, and `.git/` churn must not reload the tree (same reason specs are partitioned out of the watcher, see api-design.md Traps). All app emits go through the per-app emit lock `windows::emit` / `emit_to` (M7A-D68, fixed per app in `2c8761c4`, test `a_held_listener_does_not_delay_another_apps_events`).
- **Commands:** one module `app/src-tauri/src/commands/git.rs`, each command ≤ 20 lines (AR-61), delegating to `Engine::git_*`. Example names: `git_status`, `git_stage`, `git_commit`, `git_branches`, `git_switch`, `git_pull`, `git_push`, `git_fetch`, `git_conflict`, `git_resolve`, `git_log`. To add one:
  1. `lib.rs` handler list (`<tauri::Wry>` generic, as `window_open_api_design`);
  2. permission under `app/src-tauri/permissions/autogenerated/`;
  3. capability entry;
  4. pin in `tests/contract.rs`;
  5. regenerate `bindings.ts`.
- **Capabilities:**
  - `git_status` (and the `git-open` window command) also go into `default.json`, because the main sidebar bar and badges need them;
  - all git commands go into a new `capabilities/git.json` for `git-*` windows;
  - copy `apidesign.json`'s base list (`core:default`, `core:event:default`, `allow-app-info`, `allow-settings-get`, `allow-workspace-tree`, `allow-window-open|run-command|close`).
- **Window:**
  - `WindowSpec::git` + `is_git` + `open_git` (one `git-<ULID>` per engine; an open one is focused and retargeted through `git://open`);
  - page `?view=git`, mounted by `main.ts`;
  - `src/GitWindow.svelte` with `startGitMenuBridge` (copy `startApiDesignMenuBridge`: Close → `window_close`, app commands → `window_run_command`).

## Report

### Q1. FileConflict and refs
- FileConflict: AR-25 external change, built in M1 (handoff §8 step 4). `ConflictDialog.svelte` testids: `conflict-alert`, `conflict-fields`, `conflict-disk-fields`, `conflict-mine-fields`, `conflict-compare*`. Keys: `tabs-conflict-*`. A pull that rewrites a dirty request must surface through the existing `WorkspaceEvent.conflicts`, the path `workspace.ts` `onChanged` already handles. No new UI.
- **Ref pipeline:**
  - `render-refs.sh` copies `source/*.dc.html` + `tokens/mac.css` + `dc-runtime.js` (as `support.js`) + `flush-sidebar.css`;
  - it serves them on 5261 and screenshots `<Board>.dc.html?flush=1` with headless Chrome at DSF 1, at the `canvas.json` size;
  - it prints a sanity line comparing the export with a plain render;
  - add the result to the README sanity table.
- **Pair shape** (`apidesign-light`): `{id, screen, theme, lang, artboard: "tools/fidelity/refs/X.png", note, regions:[{name, app:[x,y,w,h], ref:[…], reason}], masks:[{x,y,w,h, reason, phase}]}`. For a window that follows its artboard, app box = ref box and the regions tile the window with no `exempt` (gate `apidesign-no-exempt`).
- **Capture:**
  1. `pnpm -C app/ui dev --port 5191 --strictPort`
  2. `capture({screens:[...]})` from `capture.js` (omp eval under Bun)
  3. `python3 tools/fidelity/compare.py --evidence <phase>/evidence/fidelity --screens …`

  Thresholds: ≥ 98 % pixels within 16/255 and block SSIM ≥ 0.95. Captures go stale against the `app/ui/src` + `locales` hash.
- **Responsive:** add entries to `SCREENS` in `responsive.js` (as `apidesign`/`apidesign-vi`), run live at 1024×700, 1285×810 and 1600×1000, and commit `REPORT.md` for `--check`.

### Q2. Attach points (by symbol)
- **Badge:** in `Sidebar.svelte` `treeRow`, after `<span class="name">` (and after `tree-row-count` for folders), add `<span class="dim git" data-testid="tree-row-git" data-git={status}>{letter}</span>`. Add `aria`/`title` with the translated status. Mono, weight 600, through tokens only.
  - Status comes from a new `stores/git.ts` `gitMarks: Readable<Map<nodeId, GitMark>>`, filled from `git_status` plus `git://changed`.
  - Rows are virtualised (`VirtualList`, `ROW_PX` 28), so the badge must not change row height.
- **Git bar:** a new `components/git/GitBar.svelte` (`sidebar-git-bar`: icon, `git-branch` name, ahead/changed caption `sidebar-git-summary`, `Button variant="link"` `sidebar-git-commit` → `executeCommand('git-open')`). Mount it in `App.svelte` inside `aside.side` after `Sidebar`/`DocsNav`. Hide it when the workspace is not a repo (decision; the Main masks assume it is shown).
- **Tree source:** `workspace.ts` (`store`, `onChanged`, `findNode`) plus Sidebar's own `listenWindow('workspace://changed', e => tree = e.tree)`. Git marks key by node id from the engine, so no path parsing happens in the UI.
- **Commands:**
  1. `CommandId` + `COMMAND_IDS` `'git-open'`;
  2. label `palette-cmd-git-open` in `palette.ftl`;
  3. handler via `registerCommands` (disabled with a `reasonKey` when there is no workspace or repo);
  4. menu `Command("git-open","menu-window-git")` in `BAR` (Window, after `api-design`) + `menu.ftl`;
  5. shortcut `DEFAULTS['git-open']` = ⌃⇧G (`Ctrl+Shift+KeyG`; check for clashes with `validateBinding`);
  6. list it in the cheat sheet.
- **Context menus:** `lib/native-menu.ts` `openContextMenu` (`MenuEntry`). Use it for Changes rows (Stage / Unstage / Discard… / Show in Finder) and the Branch "New Branch…" item. Call `onDestroy(disposeContextMenus)`.

### Q3. Tauri side
- **Command pattern** (`commands/mock.rs`): module doc comment, `#[tauri::command] #[specta::specta] pub async fn x<R: Runtime>(window: WebviewWindow<R>, …) -> Result<T, ErrorInfo>`, `engine(&window)?.method().await.map_err(error_info)`. A bad id maps to the domain's not-found code with a `Translator::new("en")` message.
- **Network commands** (`git_pull`/`git_push`/`git_fetch`) run the system `git` CLI per AR-133. Credentials come from git's own helper or keychain; never store them in the app. They must not block: run them like `load_start`, with a progress event `git://<op_id>` when progress is shown [recommendation].
- **i18n:**
  - new areas `locales/{en,vi}/git.ftl` (`git-*`; window, bar, row status names);
  - error codes `git.*` in `ERROR_CODES` (`crates/engine/src/error.rs`) + `errors.ftl` keys `git-<code>` with underscores (e.g. `git-not_a_repo`, `git-push_rejected`, `git-conflict_unresolved`, `git-not_installed`);
  - `menu-window-git` in `menu.ftl`, `palette-cmd-git-open` in `palette.ftl`;
  - no `—` anywhere in `.ftl` (gate `ftl-no-em-dash`: `! rg -n '—' locales/en locales/vi`). The artboard's `—` for an absent value maps to the existing `tabs-conflict-absent`-style key; reuse that text style without the em dash;
  - parity test: en and vi need the same ids. After a merge, run `touch crates/i18n/build.rs`.
- **Stores** (M9B precedent `stores/mock.ts`): exported readables plus async actions plus `follow*()` returning an unlisten plus `reset*()` for fixtures. Late answers are dropped by a generation counter or `revision`.

### Q4. UI acceptance precedent
- Folder `app/ui/tests/acceptance/m10/`. One file per area (`window.test.ts`, `sidebar.test.ts`, `bar.test.ts`, `conflict.test.ts`, `store.test.ts`, `i18n.test.ts`) plus `helpers.ts`.
- Each file's header comment has a `| Clause | Tests |` table. Test names are `acNN_x_*` matching AC clauses.
- **Fake IPC:** `mockCommands` / `calls(cmd)` / `emitEvent(event, payload, LABEL)` / `setWindowLabel` from `src/test/ipc-mock`, with harness helpers `appInfo`, `userSettings`, `treeOf`, `tr`, `errorInfo` (`tests/acceptance/harness`).
  - The window is rendered with `@testing-library/svelte` `render(GitWindow)`, with `setLang` and the menu bridge started.
  - The store module is imported at run time (`await import(/* @vite-ignore */ STORE)`), so tests written red-first still list.
  - Native menus are faked with `setMenuBackend(async items => shown = items)`.
  - Lookups use `data-testid`, role and Fluent text only.
  - Styles are checked from source through `../design-css` (`SOURCES`, `parseCss`, `rulesFor`, `declValue`), because Vitest renders no CSS.
- **Scripts:** `pnpm -C app/ui test` (vitest), `test:acceptance` (`vitest.acceptance.config.ts`), `check` (svelte-check). No new npm dependency (gate `npm-unchanged`).
- **Guards that M10 components must pass:**
  - `no-hardcoded-style.test.ts`: add `describe("source tree components/git")`; tokens only; `var(--hairline)`; 3 px `--focus` ring; no `cursor: pointer`;
  - `ui-consistency.test.ts`: no local rules on design classes; `Segmented` is the only toggle group, so the Mine/Theirs `.seg` per row **must** be kit `Segmented`; `<table>` needs `data-table` or kit `Table`;
  - `no-inline-svg.test.ts`: icons via `Icon`; add `git-branch` to `ICONS` if missing;
  - `contrast.test.ts`.
- **Kit available:** Button, ToolbarButton, PopUp, TextField, SearchField, Check, Radio, Switch, Segmented, SectionTabs, Table, Card, FormRow, Sheet, Alert, Menu, Empty, Tag, Kbd, MethodBadge, StatusPill, Toolbar, VirtualList, Icon, IconTile, ErrorCard, StatusMessage, WarningsSheet, ToggleChip, LineChart, AppIcon.

### Q5. Recommendations
- **Fidelity pairs (1440×900 board, window at about 12,34, 1416×854):**

  | pair id | fixture screen | theme | lang | ref |
  |---|---|---|---|---|
  | `git-light` | `git` | light | en | `Git.png` |
  | `git-dark` | `git` | dark | en | `GitDark.png` |

  - Regions, app = ref: `sidebar branch` (side-top + picker), `sidebar changes` (Conflicts + Changes), `commit box`, `toolbar`, `hint bar`, `conflict table`, `recent commits`. No exempt area.
  - Fixture data must equal the artboard samples above: branch `feature/orders-v2` ↑1 ↓2; the conflict file; the 4 changes with 2 staged; the commit message; the conflict rows with Keep Mine/Mine/none/Theirs; the 3 commits.
- **Main-window pairs:** drop every `phase: "M10"` mask (Git bar plus row letters) in all 31 pairs, and give `fixture-data.ts` a git status matching Main: branch `main`, ahead 1, 2 changed, `post-json` M, `create-user` A. Check pair by pair: other artboards (MainDark, SidebarFilter, SidebarOps…) may show other letters or rows, so re-measure from each artboard's sample data. Add gate `no-m10-phase-masks: ! rg -q '"phase": "M10' tools/fidelity/screens.json`.
- **Responsive screens:** `git`, `git-vi`, plus `main-light`/`main-vi` already include the bar. Long Vietnamese labels need ellipsis on `Commit 2 Files` and on paths.
- **[manual]:**
  - native traffic lights, 18 px rounded corners and window borders (masks `phase: "native"`);
  - the native menu bar item Window › Source Control…;
  - real push/pull credential prompts (system git / keychain, AR-133);
  - the native context menu look.
- **Minimal component set:**
  1. `GitWindow.svelte` (page, `?view=git`)
  2. `components/git/GitSidebar.svelte`: branch `PopUp` with a new `icon` + `caption` prop added to the kit, testid `git-branch`; Conflicts list `git-conflict-row`; Changes list `git-change-row` with `Check` `git-stage`, letter `git-change-status` coloured via existing `m-*` classes or new `--git-*` tokens
  3. `components/git/CommitBox.svelte`: new kit `TextArea.svelte` or TextField `multiline`, `git-commit-message`; `Button variant="default"` `git-commit` labelled with the count; `PopUp` `git-sync` (Push/Pull/Fetch/Force push… → Alert confirm)
  4. `components/git/ConflictView.svelte`: toolbar `git-use-mine`/`git-use-theirs`/`git-mark-resolved`; kit `Table` with a `Segmented` per row `git-keep-<field>`
  5. `components/git/CommitList.svelte` (`git-log-row`)
  6. `components/git/GitBar.svelte` (main sidebar)
  7. the row badge inside `Sidebar.svelte`
  8. `stores/git.ts`

## Bổ sung bản đồ
- **To add a Git command:** `Engine::git_*` → `commands/git.rs` → `lib.rs` handler list → `permissions/autogenerated/` → `capabilities/git.json` (+ `default.json` when the main window needs it, e.g. `git_status`) → capability pin `tests/contract.rs` → regenerate `bindings.ts`.
- **To open the Git window:** `WindowSpec::git` / `is_git` / `open_git` in `windows.rs` (copy `api_design`) → `commands/window.rs` `window_open_git` → UI `CommandId 'git-open'` + `registerCommands` → `menu.rs` `BAR` Window `Command("git-open","menu-window-git")` → `shortcuts.ts` `DEFAULTS` → `palette.ftl` / `menu.ftl` (en + vi).
- **To show a status on a sidebar row:** `stores/git.ts` `gitMarks` (node id → mark, from engine) → `Sidebar.svelte` `treeRow` span `tree-row-git` → `git.ftl` status names → fixture `fixture-data.ts` → remove the `M10` masks in `screens.json`.
- **To add a fixture screen:** `FIXTURE_SCREENS` in `dev/fixture.ts` + `dev/screens/git.ts` (sets `html[data-fixture-ready]`) + test list in `dev/fixture.test.ts` (`['git','git-window']`) + `responsive.js` `SCREENS` + `screens.json` pair + `render-refs.sh Git GitDark`.
- **Traps:**
  - `.git/` changes must not go through `WorkspaceEvent` or reload the tree (load budget, as `SpecChanged`). Emit `git://changed` from a separate watcher partition [INFERENCE: the watcher likely ignores `.git` today].
  - A pull that rewrites a request with a draft must keep going through `WorkspaceEvent.conflicts`. Then the existing `ConflictDialog` (FileConflict) shows; do not build a second dialog.
  - Every emit goes through `windows::emit`/`emit_to` (the per-app lock). Never emit to a stored label for a moving target.
  - Git commands for the `git-*` window only work if listed in its capability. A command missing there fails silently in the window (apidesign precedent: mock commands are apidesign-only).
  - The `.seg` Mine/Theirs must be kit `Segmented` (ui-consistency guard). The textarea needs a kit component: no raw `<textarea class="input">` outside `lib/ui`.
  - The em dash in the artboard's absent cells is banned in `.ftl`.
  - `crates/engine/src/git.rs` already shells out to `git` (`GIT`, `available`). Reuse `available` for `git.not_installed`, and keep `gix` behind the engine (AR-133, licence check AR-112 via `cargo deny`; plan for new `Cargo.lock` names).
  - Sidebar rows are virtual (`ROW_PX` 28). The badge must stay on the row's single line and ellipsize the name, not itself.
