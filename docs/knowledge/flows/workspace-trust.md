# Flow: workspace trust — ask before scripts run, trust / deny / revoke, marks

Scripts of a workspace run only when it is trusted on this machine (AR-82). Trust is an entry of the user settings (`UserSettings.trusted_workspaces: Vec<TrustedWorkspace { id, root, trusted_unix_ms }>`, root canonical), never a key in the workspace files. Engine side: `crates/engine/src/trust.rs` ([modules/engine.md](../modules/engine.md#scripts--workspace-trust)); the send itself: [send-request.md](send-request.md).

```mermaid
sequenceDiagram
  participant UI as App.svelte (sendWithTrust, lib/trust.ts)
  participant A as request_send / workspace_trust_* (commands)
  participant E as Engine (trust.rs, send.rs run)
  participant S as settings.json (trusted_workspaces)
  UI->>A: request_send {tabId, id} (SendContext.untrusted_scripts = Ask)
  A->>E: run: chain::plan → Blocks::of each node the chain sends → gate(blocks, Ask)
  E->>E: 0 blocks → ScriptGate::None; trusted (same id AND same canonical root) → Run; session Deny → Skip
  E-->>A: Unknown + Ask → Err workspace.trust_required {total, collection, folders, requests, origin, name} (nothing sent, dependencies included)
  A-->>UI: ErrorInfo code workspace.trust_required, detail = census
  UI->>UI: trustQuestion → TrustAlert (Trust Workspace = Enter, Don't Run Scripts = Esc, Review Scripts…)
  UI->>A: Trust / Deny → workspace_trust_set {decision, path: null}
  A->>E: set_workspace_trust: Trust → trust() writes the entry (replacing id + root); Deny → Session.trust_denied; Revoke → untrust()
  E->>S: edit_recent (settings revision +1)
  A-->>UI: emit settings://changed (every window) → untrustedMarks asks workspace_trust_roots again
  UI->>A: request_send once more (Deny → sends without scripts, warning script.skipped_untrusted {count})
  UI->>UI: Review Scripts… → nothing sent, ItemConfigDialog of the collection on section scripts
```

- **Who is trusted:** `create_workspace{,_with,_blocking}` trusts the new root (a workspace made on this machine). `open_workspace` of a folder without an entry → `TrustState::Unknown`; a copied or moved root → `Unknown` (id and root must both match); `trust`/`trusted` keys in `local.yaml` / `sendrook.yaml` are ignored. `Denied` lives in `Session.trust_denied`: a new engine (reopen) is `Unknown` again.
- **Census + origin:** `census(ws)` / `census_of(collections)` count non-empty blocks (`Scripts::block_count`) and where they live (`ScriptCensus { total, collection, folders, requests, commands }`); `origin` = `git` when the root has `.git`, else `folder` (the Alert names Git only for `git`).
- **Local MCP commands:** `census.commands` counts requests with a stdio `mcp:` transport (a command that runs on this machine). Connecting an MCP request with a stdio transport goes through `Engine::command_gate` before anything starts: trusted, or `UntrustedScripts::Run` (CLI `--trust`), passes; otherwise `workspace.trust_required` with the census. The Alert adds "N local commands" (`trust-part-commands`) and `trust-hint-commands`, and drops "0 scripts". The editor (and Mod+Enter in `App.svelte`) uses `sendWithTrust(.., { denyCancels: true })`: Don't Run is a cancel, since a command cannot run without trust; nothing is recorded or started. The detail and old census records without `commands` read as 0.
- **Gate:** `Engine::gate` counts the blocks of the whole chain before any network. `ScriptGate::None` (no scripts when the gate was taken) stays `None` for the send, so scripts that appear while a dependency is on the wire do not run. Dependencies get the gate unchanged; with `Skip` only the request itself reports `script.skipped_untrusted`. `check_send_trust(id, ctx)` is the same check without sending.
- **Import drops trust:** `import_commit` of anything with ≥1 script block calls `untrust` **before** `write_vars` (nothing written when the settings write fails); the app emits `settings://changed` when the settings revision moved. An import without scripts keeps trust.
- **Callers:** the app sends with `UntrustedScripts::Ask` (`commands/request.rs`); the CLI `send` and `run` with `Skip` (warning on stderr, tests absent rather than failed), or `Run` for that one invocation with `--trust`; both read trust from `<data dir>/settings.json` (`SENDROOK_DATA_DIR` overrides; `sendrook init` trusts there). The engine default (`SendContext::default`) is `Skip`.
- **Marks:** `workspace_trust_roots(roots)` → `Engine::trusted_roots` compares `fs::canonicalize(root)` with the entries (unresolvable → not trusted) without opening workspaces. `untrustedMarks()` (`lib/trust.ts`) is the one store behind `· not trusted` in `WorkspaceSwitcher`, `Welcome` and the Workspaces window list; it re-asks when `settings.trusted_workspaces` changes and drops replies to older questions.
- **Settings › Privacy:** the trusted workspaces table lists every `trusted_workspaces` entry (folder name, root, trusted date); Revoke Trust saves the settings without that entry through `settings.update` (`settings_set`, revision-checked) — no workspace needs to be open, and every window gets `settings://changed` ([modules/ui.md](../modules/ui.md#flows)).
- **Runner window:** a run asks like a send: `run_start` runs `run_preflight` with `UntrustedScripts::Ask`, so `workspace.trust_required` comes back before any event and the runner shows the same `TrustAlert` through `sendWithTrust` ([run-collection.md](run-collection.md#gui-runner-window)).
- **Workspaces window:** `WorkspaceDetail` shows the Trust group (`Untrusted` badge / "Trusted") for every row, but `Trust…` / `Revoke Trust` act only on the row of an open workspace: they pass `path`, and `trust_engine` takes `registry.open(path)`: the live engine of that root, or one opened for it when no window has it open (the backend accepts any workspace root; the UI still offers the buttons on the open row only); a folder that does not open → `engine.no_workspace` (a live root keeps its own error). Main windows pass `path: null` (their own engine).
- **MCP server:** its tools ([../modules/mcp-server.md](../modules/mcp-server.md)) reach only a workspace in the recent list that is trusted now (`Engine::trusted_gate`: Unknown and Denied are `workspace.trust_required`, never a question); `sendrook mcp` refuses an untrusted fallback workspace with exit code 2.

## Want to change X → touch
| Want | Change |
|---|---|
| New trust decision | `TrustDecision` (model) → `set_workspace_trust` → `workspace_trust_set` (bindings) → `TrustAlert` / `WorkspaceDetail` → `trust.ftl` en + vi |
| New place that shows trust | `untrustedMarks()` (one store; never a per-component effect) + `workspace-not-trusted` key |
| Another action that brings in foreign scripts | call `Engine::untrust` before its first write, and emit `settings://changed` from the command when the settings revision moved |
| CLI trust behaviour (`--trust`) | `SendContext.untrusted_scripts` = `Run` from the flag in `send_context` (`crates/cli/src/main.rs`) and `prepare` (`crates/cli/src/run.rs`); never write the settings from it. A run with `Ask` is gated once in `Engine::plan` ([run-collection.md](run-collection.md)) |

## Traps
- Never read trust from the workspace: a cloned repo could ship `trusted: true`. Only `trusted_workspaces` counts, matched by id **and** canonical root.
- The gate must run before any network: a dependency sent before asking would run its scripts' effects (cookies, server state) for an untrusted workspace.
- Trust commands from the Workspaces window must name the root (`path`); the window's own engine is the idle one, and acting on it was the original bug (nothing changed, no event).
- A command that changes `trusted_workspaces` must emit `settings://changed`, or the marks of other windows stay stale until the next settings event. `import_commit` returning `Err` after `untrust` emits nothing (fails safe: the next send asks again).
- `TrustAlert` is a kit `Alert` (`holdModal`); answering it must go through the pending promise of `sendWithTrust` so a newer question or a closed window drops the old send.

## Verify
`cargo test -p sendrook-engine --test it trust::` (+ `--features acceptance --test acceptance ac14 ac15 ac27`), `cargo test -p sendrook-cli --test it send_scripts::`, `cargo test -p sendrook-app --test it trust_ipc::`, `pnpm -C app/ui test src/lib/components/settings/trusted.test.ts src/lib/components/runner/run-gate.test.ts src/lib/components/trust src/app-trust.test.ts src/lib/components/workspace src/lib/components/workspaces`, `pnpm -C app/ui test:acceptance tests/acceptance/m5a`.
