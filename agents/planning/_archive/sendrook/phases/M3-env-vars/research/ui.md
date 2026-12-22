# M3 — frontend and Tauri research

## Findings

### 1. Environment selector placement and primitives
- `App` (`app/ui/src/App.svelte`) renders `WorkspaceMenu` then `Sidebar` inside the optional aside; the work area starts with `TabBar`. There is no existing cross-platform top toolbar. The macOS `titlebar` is explicitly drag-only and contains no controls.
- Recommendation: introduce a small workspace-context toolbar at the top of `.work`, above `TabBar`, containing the active environment selector and Manage action. It stays visible when the sidebar is hidden and applies to both request panes. Put global/environment management entry points in `WorkspaceMenu` too; do not put controls inside the macOS drag region.
- Reuse `.toolbar`, `.spacer`, `.pane-header`, `.data-table`, `.data-table-scroll`, `button.subtle` from `app/ui/src/lib/styles/base.css`. Use `common/Segmented.svelte` for mode switches, not an environment list of arbitrary size; use an accessible labeled select or dialog for environments. Use `common/EmptyState.svelte` for no workspace/no environments/loading/error states.
- `no-hardcoded-style.test.ts` rejects literal design values in Svelte and CM extensions; add necessary tokens in `tokens.css`, including dark equivalents. `ui-consistency.test.ts` rejects hand-made segmented groups, local empty-state implementations and tables without `data-table`. `contrast.test.ts` must cover new semantic token pairs.
- `openContextMenu`, `MenuEntry`, `disposeContextMenus` (`app/ui/src/lib/native-menu.ts`): reuse native menus for collection/folder Configure and variable-row operations; Fluent labels, stable item ids, cleanup on destroy. Tests use `setMenuBackend`, not DOM menus.

### 2. Editors and reuse
- `RequestEditor` + `RequestTabs` / `request-tabs.ts` (`app/ui/src/lib/components/editor/`) expose Params, Headers, Body, Settings, Docs, Examples. There is no Auth tab. Current generated `Auth` is only `{type:'inherit'} | {type:'none'}`; adding auth forms/types belongs to M3B, not this phase.
- `RequestEditor` sends `RequestEdit` operations via `request_edit`. Headers are editable `KvTable` rows plus a separate collapsed automatic-header section. `BodyEditor` is keyed by request revision. `holdEdits` / `commitEdits` flush URL/body changes before send/save.
- No collection/folder variables or inherited-header settings editor exists in the inspected component surfaces. `Sidebar` exposes collection documentation through `oncollectiondocs`, and `App` opens `CollectionDocs` in `Modal`; this is a useful route for a new Configure callback/dialog, not an existing configuration editor.
- `RequestSettings` (`components/request-settings/RequestSettings.svelte`) takes `{id:string}` and edits request transport settings. Backend `settings_explain(target)` / `settings_set_level(target,settings)` already support a level target, but that is not a variable/header CRUD API.
- `KvTable` (`components/kv/KvTable.svelte`) props: `rows: KeyValue_Serialize[]`, `label: string`, `onchange: (rows: KeyValue_Deserialize[]) => Promise<void> | void`, `suggest?: (field:'key'|'value', key:string, query:string) => string[]`.
- It provides enabled toggles, descriptions, add/delete/reorder, keyboard movement, native row menu, and Table/Bulk through `Segmented`; bulk conversion delegates to `request_bulk_from_text` / `request_bulk_to_text`.
- Reuse it directly for inherited-header edits and literal variables only where the model is genuinely key/value-compatible. Prompt/source metadata must not be discarded by converting arbitrary `Variable` records to plain rows. Add explicit metadata controls rather than a second table implementation. Body form/multipart currently use their own native inputs, not this table.

### 3. CodeMirror and variable feedback
- `createEditor(o: EditorOptions): EditorView` (`app/ui/src/lib/cm/index.ts`) composes `basicSetup`, token theme, `syntaxHighlightStyle`, `languageFor`, optional wrap/readOnly/onChange, then `o.extensions`. `EditorOptions.extensions?: Extension[]` is the ready insertion point; `@codemirror/autocomplete` is already installed.
- `languageFor('json')` includes JSON syntax lint with a 250 ms delay. Template-bearing JSON may not parse before resolution; distinguish unresolved-template diagnostics from genuine JSON errors rather than silently treating the document as resolved JSON.
- `BodyEditor` creates one view per request/language, owns text in the live view, schedules draft edits after 300 ms, and flushes/destroys on cleanup. Variable context changes should reconfigure extensions/dispatch a state effect, not recreate the view (selection/history and unsaved edits must survive).
- The URL control is a native `<input data-testid="url-input">` in `RequestEditor`, NOT CodeMirror. Headers, params, form fields and multipart text are native inputs too. A CM decoration extension alone cannot fulfill editor-wide highlighting.
- Suggested CM extension: viewport-aware `ViewPlugin`/`Decoration.mark` for token spans, a state effect for definition/diagnostic updates, and `CompletionSource` for `{{...}}` names plus `$uuid`, `$timestamp`, `$randomInt`. Defined/undefined styles must differ beyond color and offer a localized accessible diagnostic.
- For URL, use a deliberately single-line CM wrapper (not the body factory's full `basicSetup`) if inline token decoration is required; preserve `url-input`, paste-cURL handling, flush behavior, URL/query display composition, focus/shortcut behavior and single-line paste normalization. Native KV/body fields need token feedback via a shared template-field wrapper or explicit inline diagnostic surface, not a promise that CM covers them.
- Completion/highlighting is presentation, not send resolution. Fetch name/source/status metadata from engine; never expand dynamic values in UI, enumerate OS values into the renderer, or build a second precedence evaluator. Response expressions need parser-aware handling, not only an identifier regex.

### 4. Sent view
- `ResponseViewer` mounts `SentPanel` (`app/ui/src/lib/components/sent/SentPanel.svelte`). `SentPanel` iterates `view.sent.headers as [name,value], i`, rendering `<tr data-testid="sent-header-row">` with name and value cells. Add the origin cell/badge here, not in the response Headers tab.
- Current generated `SentRequest` has `{method,url,version,headers: [string,string][],body_size}` and no origins. Provenance must come from the backend send snapshot, not the current editor/tree (which can change after send).
- Preserve wire order and duplicate headers; name-keyed dictionaries are insufficient. Include generated/transport headers in the origin contract, not only request/folder/collection. Disabled inherited headers should be explained in the request editor; they are not sent wire rows.

### 5. Prompt-on-send
- `Modal` (`components/common/Modal.svelte`) props: `{title, onclose, testid?, children: Snippet, footer?: Snippet}`. It supplies stacked Escape handling, focus trap, inert siblings, initial content focus, and focus restoration. Reuse it for a `PromptVariablesDialog`; follow `SaveExampleDialog` for a form with footer actions.
- `bindShortcuts` suppresses application shortcuts while a modal is open. Prompt cancellation must terminate the attempt without starting HTTP or persisting answers. Collect all needed prompts before a chained send where possible; prompts discovered in dependencies must remain part of the same cancellable attempt.
- Existing `responses.send(tabId,requestId)` listens to `response://<tabId>` then calls `request_send`. Preserve this ownership/event order and `commitEdits` before any preparation. No prompt values should enter saved request drafts, global settings, window-local persistence or command-palette search.

### 6. IPC, settings, events, palette
- `settings_get(state) -> Result<SettingsSnapshot,ErrorInfo>` reads process-wide `state.idle`; `settings_set(app,state,settings,expected_revision)` invokes `set_user_settings_checked`, applies native shell settings, then broadcasts `settings://changed`. `stores/settings.ts` serializes changes and rebases stale CAS writes up to three times.
- Do not store workspace environments in `UserSettings` just to reuse this store. Apply revision protection at the owning workspace scope; a CAS conflict on a whole variable table should not silently overwrite another editor's row edits.
- Workspace commands take injected `WebviewWindow<R>` and obtain the engine through `windows::engine`; a caller-supplied workspace/window label is not authority. Tab operations additionally check ownership through the window/tab registry.
- `windows::forward_workspace_events` targets only windows bound to that engine. `workspace://changed` is consumed by `listenWindow` in `stores/workspace.ts`; `onChanged` currently refreshes tree/conflicts/request revisions. Extend its payload/store invalidation for variables/environments; do not broadcast workspace values process-wide.
- Active-environment semantics need an explicit contract: recommended workspace-wide selection shared by windows, persisted in workspace local state rather than user settings. If planning chooses per-window selection instead, thread the window key through resolve/send and target selection events to that window; do not accidentally mix the two models.
- New command registration recipe: engine method → `commands/{env,vars}.rs` thin wrapper → module export → `specta_builder` / `collect_commands!` in `app/src-tauri/src/lib.rs` → `COMMANDS` in `build.rs` → `allow-<domain>-<verb>` in `capabilities/default.json` → expected list in `tests/contract.rs` → regenerate `app/ui/src/lib/bindings.ts` via bindings test. Event-only types also need `.typ::<T>()` registration.
- `commands.ts` is the one command catalog (`CommandId`, `COMMAND_IDS`, `defineCommands`, `availability`, `executeCommand`). Add `switch-environment`, an App handler and workspace availability guard, plus `palette-cmd-switch-environment` in both palette catalogs. A default shortcut is optional; never add a parallel keydown listener.

### 7. Tests and translations
- `app/ui/package.json`: `pnpm -C app/ui check` = svelte-check; `test` = vitest run; `test:acceptance` = vitest run with `vitest.acceptance.config.ts`. Acceptance config includes `tests/acceptance/**/*.test.ts` and a separate acceptance tsconfig; regular check excludes that directory.
- Unit anchors: `components/kv/kv.test.ts`, `components/sent/sent.test.ts`, `components/editor/request-tabs.test.ts`, `cm/{highlight,theme}.test.ts`, stores/settings and command/shortcut suites, style guards and `i18n/no-hardcoded.test.ts`.
- `tests/acceptance/harness.ts` boots real components with IPC mocks, `data-testid`, Fluent lookup and native menu recording. `tests/acceptance/m2/helpers.ts` provides `find`, `gone`, `trCode`, `hasKey`, `runFromPalette`, `fakeRect`. M2 suites cover palette, windows, shortcuts, keyboard, docs, a11y, split, response-tools, console and examples.
- Add M3 suites beside M2 under `tests/acceptance/m3/`: switch environment across both panes/windows, variable scopes and undefined warnings, input highlight/completion, inherited-header overrides/disables/origins, prompt submit/cancel, and chaining fresh/missing/stale dependencies. Mock UI tests prove presentation/IPC contracts, not actual Rust interpolation or network chaining.
- `app/src-tauri/tests/{contract,bindings,ipc,windows}.rs` cover command allowlist/wrapper limits, binding drift, settings/events, ownership/targeting. `tests/acceptance_m2/{main,contract,settings,sessions,windows,transform,examples,console}.rs` is the Rust acceptance layout; add a separate M3 target and feature-gated module structure as required by Cargo configuration.
- Main-agent checks: `pnpm -C app/ui check`; `pnpm -C app/ui test`; `pnpm -C app/ui test:acceptance`; `cargo test -p sendrook-app --test contract --test bindings --test ipc --test windows`; existing `cargo test -p sendrook-app --features acceptance --test acceptance_m2`; new M3 target when registered. No checks were run in this investigation.
- Text comes from root `locales/{en,vi}/*.ftl`, imported by UI glob and Rust build. Add environment/variable area files if useful; use `editor.ftl`, `sent.ftl`, `palette.ftl`, `sidebar.ftl` for their surfaces and `errors.ftl` for coded diagnostics. Translate at render (`t`, `tCode`), not when caching a warning. Preserve en/vi key parity and do not translate user variable/environment names.

## Proposed insertion points / contracts

These are proposed APIs, not existing symbols; final Rust model naming belongs to the cross-layer M3 plan. Use generated Rust DTOs in TypeScript, not independently maintained duplicate schemas.

```rust
// commands/env.rs: generic runtime inferred from the calling webview.
pub async fn env_list<R: Runtime>(window: WebviewWindow<R>)
    -> Result<EnvironmentSnapshot, ErrorInfo>;
pub async fn env_select<R: Runtime>(window: WebviewWindow<R>,
    id: Option<Id>, expected_revision: u64) -> Result<EnvironmentSnapshot, ErrorInfo>;
pub async fn env_save<R: Runtime>(window: WebviewWindow<R>,
    environment: Environment, expected_revision: u64) -> Result<EnvironmentSnapshot, ErrorInfo>;
pub async fn env_delete<R: Runtime>(window: WebviewWindow<R>,
    id: Id, expected_revision: u64) -> Result<EnvironmentSnapshot, ErrorInfo>;
// commands/vars.rs: scope enum, not arbitrary filesystem paths.
pub enum VariableTarget { Global, Collection(Id), Environment(Id) }
pub async fn vars_get<R: Runtime>(window: WebviewWindow<R>,
    target: VariableTarget) -> Result<VariableSnapshot, ErrorInfo>;
pub async fn vars_set<R: Runtime>(window: WebviewWindow<R>, target: VariableTarget,
    variables: Vec<Variable>, expected_revision: u64) -> Result<VariableSnapshot, ErrorInfo>;
pub async fn vars_context<R: Runtime>(window: WebviewWindow<R>,
    request_id: Id) -> Result<VariableContext, ErrorInfo>;
// VariableContext: revision + definition metadata + diagnostics; no blanket OS/value dump.
// Header origin attached to each final wire header (including duplicate names).
pub enum HeaderOrigin { Collection(Id), Folder(Id), Request(Id), Generated }
pub struct SentHeader { pub name: String, pub value: String, pub origin: HeaderOrigin }
```

- `EnvironmentSnapshot`: environments, selected id and revision. `VariableSnapshot`: owning target, full editable variables and revision. Global means the workspace's global scope in this proposal; settle ownership explicitly before implementing storage.
- Container configuration needs typed read/write commands for collection/folder header lists, revision-protected like variables. Keep request headers on `request_edit`; add a resolved-header explanation DTO for the editor (effective rows, origins, disabled/overridden rows).
- Prompt boundary proposal: `request_prepare(tab_id: String, id: Id) -> PreparedSend` returns an opaque preparation id and `Vec<PromptField>`; extend `request_send` with that id and `Vec<PromptAnswer>`. Preparation binds workspace/request/env revisions and dependency plan; sending validates it before I/O. Cancellation discards preparation; answers have attempt-only lifetime. UI must not implement dependency traversal or freshness decisions. A one-shot prepare implementation must not let stale UI preparation determine what gets sent.

```ts
// Proposed cm/variables.ts; imported by body and single-line template controls.
export function variableExtensions(context: VariableContext): Extension[];
export function variableCompletions(context: VariableContext): CompletionSource;
export function updateVariableContext(view: EditorView, context: VariableContext): void;
// Proposed dialog callback contract: null means cancelled, never empty success.
export function promptVariables(fields: PromptField[]): Promise<PromptAnswer[] | null>;
```

- Engine diagnostics should carry field locations plus token spans when possible. Rust byte offsets are not JS/CodeMirror UTF-16 positions: specify the coordinate convention and test non-ASCII names/content.
- For UC40, context/completion may expose request-name candidates, but `response("Login")` binding, JSONPath/header/status reads, freshness, cycle detection and auto-resend are engine responsibilities. Surface preparation errors and dependency activity through the existing coded error/event pattern.

## Risks/traps
- Planning mismatch: `ROADMAP.md` M3 export still says global < collection < env < local, omitting data, and names future template/store crates. `ARCHITECTURE.md` AR-31 includes data and also folder variables. The assignment's scope is global/collection/environment/data/local plus inherited folder headers. Reconcile these contracts explicitly; do not quietly implement folder variables or drop data precedence.
- There is no Auth editor to interpolate today. M3 should establish the resolver contract that M3B auth will call; do not expand auth types/keychain/cookies/proxy scope.
- Native URL input cannot receive CM decorations; converting it affects paste import, queries, blur/flush, accessibility and existing tests. Native body forms and KV values must also receive undefined-variable feedback.
- Body JSON lint can flag templated JSON before interpolation. Dynamic tokens must be considered known without generating values during typing; response expressions can be valid but currently unavailable, not simply undefined variable names.
- `Tab.id` is a response/event slot; `Tab.requestId` is the model identity. Keep async context/prompt results bound to request, workspace and environment revisions; discard stale responses after switching workspace or active request.
- Missing variable behavior is preserve `{{x}}` plus warning (AR-32), not block GUI send. CLI strict is engine/CLI behavior; GUI preflight must not accidentally enforce strict on ordinary unresolved names.
- A disabled inherited header is a suppression at a scope, not a local disabled row to ignore during merge. Header names compare case-insensitively; provenance must survive wire ordering, generated headers and redirects.
- Environment changes while a send is running must not relabel its completed snapshot or alter an already captured send context. All windows sharing a workspace need coherent invalidation; unrelated workspaces must not receive its payload.
- `KvTable` suggestions return whole-cell replacements. Template completion inside text needs explicit replacement ranges; simply returning variable names would destroy surrounding URL/header/body text.
- No renderer-based secret storage or OS-environment enumeration. Prompt answers and `.env` values must not leak into command history, persisted window state or console diagnostics. Keychain work remains M3B.

## Bổ sung bản đồ
- `modules/ui.md`: add workspace-context toolbar placement in `App`; explicitly document drag-only `titlebar` and why environment selection must remain available with hidden sidebar.
- To add an environment action → `commands.ts::{CommandId,COMMAND_IDS}` → `App::defineCommands` → proposed environment store/dialog → `ipc.call('env_select')` → en/vi `palette.ftl`; use one handler for palette, toolbar and menu.
- To edit collection/folder vars/headers → `Sidebar` native Configure entry → App-owned `Modal` → `KvTable` + source/prompt controls → typed `vars_*`/container-header IPC → workspace-scoped revision event → variable context refresh.
- To highlight templates → `cm/index.ts::EditorOptions.extensions` → proposed `cm/variables.ts` → `BodyEditor` and URL template control → native KV/form diagnostic surface → `tokens.css`/contrast/guard tests. Trap: URL and form fields are not CM today.
- To show sent origins → engine resolve/transport snapshot → model `SentRequest` wire-header provenance → regenerated bindings → `SentPanel` header rows → `sent.ftl` and `sent.test.ts`; never recompute origin from the current tree.
- To prompt before send → `App` send handler / `commitEdits` → proposed prepare command → `Modal` prompt form → `responses.send` / `request_send` → engine attempt context. Preserve response listener-before-send and window/tab ownership.
- `modules/app.md`: extend existing new-command recipe for env/vars domains, revisions, selection ownership, event invalidation and event-only DTO registration; keep `emit_to` + `listenWindow` pairing explicit.
- `modules/i18n.md`: add variable/environment catalog area and diagnostic location/source labels; preserve render-time `tCode` and en/vi parity.
- `flows/send-request.md`: add preparation/prompt lifecycle, captured environment revision, dependency sends and provenance; distinguish editor presentation metadata from engine resolution.

### Delivery note
The requested repository report path is `agents/planning/sendrook/phases/M3-env-vars/research/ui.md`. This session exposes no tool capable of creating a new repository file (the directory is absent; `write` accepts only local scratch or mounted devices, and Serena replace tools require an existing file). The complete report is saved as `local://m3-env-vars-ui.md` for the main agent to copy to that destination. No repository files were modified.
