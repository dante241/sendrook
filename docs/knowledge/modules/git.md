# Git (source control)

Git for the folder a workspace lives in: the main window's sidebar shows a letter per changed request or folder and a Git bar; the Git window stages, commits, diffs, switches branches, fetches / pulls / pushes and resolves merge conflicts. Reads go through `gix` and every change through the `git` command line (`sendrook-git`); the engine (`crates/engine/src/git.rs` + `git/`) owns the per-workspace state, the status refresh and the sidebar marks; the app (`commands/git.rs`, `windows.rs`) forwards it; the UI (`stores/git.ts`, `components/git/`, `GitWindow.svelte`) shows it. No CLI command. Rules: [ARCHITECTURE.md](../../../ARCHITECTURE.md) (the UI never merges or diffs; `.git` is never written by hand).

## Types (`sendrook-model`, `git.rs`)
- `GitStatus { available, repo, files, items }`: `available` = the Git program runs (the status is still read with gix without it); `repo: None` outside a repository; `files` sorted by path, relative to the **workspace root**; `items` = `GitItemMark { id, mark }` sorted by id (no `Id`-keyed map through specta).
- `GitFile { path, from, state, staged, unstaged, item }`: one entry per path (a partly staged file is one entry with both flags); `from` = old path of a staged rename; `item` = the sidebar node the file belongs to. `GitFileState::{New, Modified, Deleted, Renamed, Conflicted}`.
- `GitMark::{New, Modified, Conflicted}` (sidebar letters `A` / `M` / `!`). `GitRepo { branch (None on a detached HEAD), head (7-char sha, None before the first commit), upstream, ahead, behind, merging }`; `GitMerge { theirs (upstream name when the merged commit is its tip, else short sha), remote, commits }`.
- `GitBranch { name, current, upstream, ahead, behind }` (local branches only), `GitCommit { id, short, summary, author, mine, time_ms }` (`GIT_LOG_LIMIT` 20), `GitDiff { path, staged, binary, text }` (hunks only, 3 context lines).
- `GitConflict { path, item, base, ours, theirs, fields, ours_text, theirs_text }` (requests set only for a `.req.yaml` each side of which parses), `GitConflictField { key, ours, theirs }`, `GitResolution::{Ours, Theirs, Fields { keep: BTreeMap<key, GitSide> }}`, `GitSyncKind::{Fetch, Pull, Push}`.
- Nothing is persisted: no setting, no `format_version` change.

## `sendrook-git` (sync, no tokio)
| File | Owns |
|---|---|
| `lib.rs` | `GitError::{NotInstalled, NotARepo, CommandFailed { step, message }, AuthFailed, NoUpstream { branch }, NothingToCommit, IdentityMissing, Cancelled, Read}` + `code()` (`git.*`); the engine maps each to an `EngineError` of the same code |
| `repo.rs` | `Repo::discover(root)`: canonicalizes, `gix::discover` upwards (a workspace inside a bigger repo finds its `.git` outside the root); `None` without a work tree or when the root is not under it. Keeps paths only (`git_dir`, `workdir`, `prefix` = where the root sits, `""` or `"sub/dir/"`), so it moves between threads; each read reopens gix (`open`), dropping the `filter`, `diff` and `merge` sections that come from the repository's own config, so a read never runs a command the repository names (reads happen before the workspace is trusted; a file with a filter attribute may show as modified). `ahead_behind` |
| `status.rs` | `Repo::status` → `(GitRepo, Vec<GitFile>)`: `repo_state` (branch, head, upstream, ahead/behind, `merge_head` → `GitMerge`), `files` (gix status: tree↔index with rename detection + index↔worktree; `mark` folds both into one entry; `relative` drops paths outside the prefix) |
| `read.rs` | `Repo::{branches, log(limit, me), diff(path, staged), conflict(path)}`: `diff` is HEAD↔index when staged, index↔worktree otherwise (untracked / newly staged diff against empty; a NUL byte = `binary`, no text); `conflict` reads index stages 1/2/3 → `ConflictBlobs { base, ours, theirs }` (`None` = that side deleted or added only on the other), `None` when the path is not conflicted |
| `cli.rs` | `Cli::new(program, path, env)`; `available` (`git --version`); `run(dir, step, args, cancel)` classifies a failure from stderr+stdout (auth / no upstream / identity / nothing to commit, else `CommandFailed` with stderr, or stdout when stderr is empty, trimmed to `MESSAGE_MAX` 400 chars); `stage` (`add -A --`), `unstage` (`restore --staged`, or `rm --cached` before the first commit), `commit` / `commit_merge` (`--no-edit`), `switch [-c]`, `fetch`, `pull` (`--no-rebase --no-edit`), `push`, `merge_abort`, `take(path, side)` (`checkout --ours/--theirs` + `add`), `remove` (`rm`), `user_email` |
| `testkit.rs` | `#[cfg(test)]`: isolated env (`GIT_CONFIG_GLOBAL` empty, `GIT_CONFIG_NOSYSTEM`, identity `Ada`), `git` helper with `init.defaultBranch=main` and `core.autocrlf=false`, `repo`, `bare_remote` (a local bare repository as `origin`), `cli` |

- **Environment of every process:** `PATH` = the given one (else the process `PATH`), then `FIXED_ENV` (`GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`, `LC_ALL=C` because errors are classified by English text, `GIT_ASKPASS=` empty, `GIT_LITERAL_PATHSPECS=1` so a path is never a glob or `:(magic)`), `REMOVED_ENV` (`SSH_ASKPASS`, `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, … inherited from the parent) removed, then the injected env; stdin closed. `switch` refuses a branch name starting with `-` and passes it after `--`.
- **Spawning through a port (`ports.rs`):** the crate never builds a `Command`. `Cli::new` takes an `Arc<dyn GitSpawner>` (`spawn`, `status`, `kill_tree`) and describes each process as a `GitCommand { program, args, dir, env: Vec<GitEnv>, piped, detach }` (stdin always null, env applied in order). The engine implements the port as `ProcessGitSpawner` (`crates/engine/src/git.rs`, over `sendrook_process::Spec`: `detach` → `Group::NewSession`, `piped` → `Io::Piped`); tests use `testkit.rs` (dev-dependency `sendrook-process`). See [process.md](process.md).
- **Process control:** Unix: `detach` = a session of its own (`setsid`, done by `sendrook_process` `Group::NewSession`: no controlling terminal, own process group); cancel / drop → `kill_tree` = `SIGKILL` to the whole group. Windows: `CREATE_NO_WINDOW`, cancel kills `git.exe` only. Pipes are drained on their own threads (`drain` / `collect`) and the child is polled every `POLL` (10 ms) for exit or `cancel`.

## Engine (`crates/engine/src/git.rs`, `git/`)
| File | Owns |
|---|---|
| `git.rs` | `GitState` (per engine: `events` broadcast of `GitStatus`, `ops` mutex = one Git change at a time, `cancels` by op id, `refresh: RefreshState`, `last` status sent, `available` asked once, `paths`, weak `shared`); `Engine::{git_cli, git_repo, subscribe_git}`; `rel_path` (normalizes, `workspace.path_outside` for absolute / `..` / link-escaping paths); `program` (`SharedOptions.git_program`, else `git` found in the child `PATH` = `command_path`, else plain `git`), `cli`, `available`, `init_repo` (New Workspace) |
| `git/status.rs` | `Engine::git_status`; `GitState::{request_refresh, send_if_changed, read}`; `status` (marks) with `Ids` (`item`, `container`, `own`), `own_mark`, `fold` |
| `git/ops.rs` | `git_branches`, `git_log` (`mine` = `GIT_AUTHOR_EMAIL` of `git_env`, else `user.email`), `git_diff`, `git_stage` / `git_unstage` (an empty list does nothing), `git_commit`, `git_switch`, `git_op` (lock `ops`, blocking pool, then `request_refresh`) |
| `git/sync.rs` | `git_sync(kind, op)` (registers a cancel flag, `sync_locked`), `git_cancel(op)` |
| `git/conflict.rs` | `git_conflict`, `git_resolve` (a kept `name` that moves the request stages the old and new paths, the container meta file and the moved examples; a gone path git never knew is skipped), `git_merge_abort`; field compare `diffs` / `merge` |
| `git/init.rs` | `git_init` (under the `ops` lock): refuses (`git.command_failed` step `init`) inside a repository; else adds `.sendrook/` and `.env` to `.gitignore` (`KEPT_OUT`), `git init`, then `first_commit` stages `add -A -- .` from the workspace root (so `.gitignore` rules apply) and commits; on a failure it deletes `.git` only if this call created it. `run_git` (also used by workspace creation) applies `FIXED_ENV` and drops `REMOVED_ENV` like `Cli` |

- **Marks:** a changed file maps to the node whose id it holds, read from the file and kept only when the loaded `FileIndex` has that id at that path: a request or container its own file (`_folder.yaml` / `_collection.yaml` = the container), an example and its body the request. Folders and collections above each file under `collections/` fold the child marks, `Conflicted` > `Modified` > `New`. A deleted file (or one no loaded node owns) has no row and gives its parents `M`; a rename is `M`.
- **Refresh:** `request_refresh` runs at most one read with at most one more queued, on its own thread, holding the engine weakly; `send_if_changed` emits only when the status differs from `last`. A direct `git_status` call also sets `last`, so the next refresh compares against what the caller saw. Callers: `git_op` / `sync_locked` / `git_resolve` / `git_merge_abort` / `git_init`, `Engine::write` (every save of the app), and every watcher batch.
- **Watcher:** `watch::start` splits each batch: paths with a `.git` component (relative to the canonical root) only refresh the status; any other path reloads the workspace (`reload` → `merge`), then refreshes. `sendrook_workspace::watch::ignored` does not skip `.git/`; the split is the engine's.
- **Commit:** blank message outside a merge → `git.empty_message` before Git runs; during a merge a blank message commits with Git's prepared message (`commit_merge`) and a typed one is used as typed, even with nothing newly staged. Returns the new HEAD as `GitCommit` (`git.read_failed` when HEAD is not that sha).
- **Switch:** after `git switch` the session is reloaded (`Engine::refresh`) before the command returns, so the next edit starts from the new branch.
- **Pull:** always merges (`--no-rebase`: during a rebase ours/theirs swap meaning). A pull that stops on conflicts is `Ok(())`: the merge shows in `GitStatus.repo.merging` and the `Conflicted` files. A pull refused without conflicts (dirty tree) is `git.command_failed {step: "pull"}`. Drafts overwritten by a pull go through the existing watcher → `merge` → `WorkspaceEvent.conflicts` path (the app's `ConflictDialog`), nothing Git-specific.
- **Resolve:** `Ours` / `Theirs` → `Cli::take`, or `Cli::remove` when that side deleted the file. `Fields { keep }` (requests only): `merge` builds the request from ours with each kept theirs field, `git.resolve_incomplete` when a differing field has no choice; saved through `commit` like any edit (the id must be loaded at that path, else `engine.not_found`), then staged. Field keys: top-level keys of `Request` in order (not `id` / `headers` / `settings`), each setting (`settings.timeout` ↔ `timeout_ms`), each header entry by name and position (`headers.<Name>#2`), compared whole, `enabled` included.
- **Errors:** `git.not_installed`, `git.not_a_repo`, `git.command_failed {step, message}`, `git.auth_failed`, `git.no_upstream {branch}`, `git.nothing_to_commit`, `git.empty_message`, `git.identity_missing`, `git.cancelled`, `git.read_failed`, `git.not_conflicted {path}`, `git.resolve_incomplete` (`errors.ftl`, en + vi).

## Loader with conflict markers (`sendrook-workspace`)
`Loader::read`: a file that fails to parse but has a complete conflict block is read from `conflict::ours(text)` (lines of each block up to `|||||||` or `=======`, outside lines kept) with a `workspace.git_conflict {path}` warning; the next save rewrites it without markers. Every file the loader reads goes through it (requests, containers, manifest, environments, examples), so a conflicted workspace still opens and the watcher still reloads it.

## App (`app/src-tauri`)
- `commands/git.rs`: one ≤ 20-line wrapper per engine method (`git_status`, `git_init`, `git_branches`, `git_log`, `git_diff`, `git_stage`, `git_unstage`, `git_commit`, `git_switch`, `git_sync`, `git_cancel`, `git_conflict`, `git_resolve`, `git_merge_abort`); `git_available` (New Workspace) is in `commands/workspace.rs`.
- `windows.rs`: `WindowSpec::git` (`index.html?view=git`), `GIT_PREFIX` / `is_git`, `open_git` (one `git-<ULID>` window per engine; opening again focuses it; the idle engine → `engine.no_workspace`), `forward_git_events` (each status → `git://changed` via `emit_to` to every main and Git window bound to the engine), `companions_left_by` closes the Git window with the last main window of its workspace. `commands/window.rs` `window_open_git`.
- Capabilities: `capabilities/git.json` (windows `git-*`: every `allow-git-*` it uses, plus window/app basics); `default.json` holds only `allow-git-available`, `allow-git-status`, `allow-git-init`, `allow-window-open-git`.
- Menu: Window › Git (`Command("git-open", "menu-window-git")`).

## UI (`app/ui`)
- `stores/git.ts`: `gitStatus`, `gitMarks` (node id → mark), `gitError` (shown by the Git views, no toast), `gitBusy` (op id of the running sync); `loadGit`, `followGit` (`git://changed` via `listenWindow`), `resetGit` (new generation: late answers of the old workspace dropped; of two status reads the later wins); `stage`, `unstage`, `switchBranch`, `resolve`, `abortMerge`, `initRepo`, `commit`, `sync` (one at a time), `cancelSync`. Every operation reloads the status after it.
- Main window: `App.svelte` loads on each workspace change and on focus, follows `git://changed`; `Sidebar.svelte` row span `tree-row-git` (letter from `git-letter-*`, title / label from `git-mark-*`); `GitBar` at the sidebar foot (branch or short sha, `↑n ↓m`, changed count, Commit… → `git-open`, Initialize outside a repository, "Git is not installed" without Git).
- Git window: `GitWindow.svelte` (`?view=git`, mounted by `main.ts`, which also starts `startGitMenuBridge` from `lib/menu-bridge.ts`: Close, app commands to the main window through `runInGit`, Undo / Redo in the message) = `GitSidebar` (branch pop-up + New Branch… through kit `PromptDialog`, Conflicts, Changes with a stage checkbox per row, context menu Stage All / Unstage All, selected row with a `--sel-mark` ring) + `CommitBox` (message, Commit N Files, Commit Merge, Push / Pull / Fetch + Cancel) beside `DiffView` or `ConflictView` (Mine / Theirs per field via kit `Segmented`, Mark Resolved once each field has a side, Use Mine / Use Theirs, Abort Merge while merging; non-request files show both texts) with `CommitList` under it.
- Command `git-open` (palette "Open Git", Ctrl+Shift+G, cheat sheet group `requests` after `api-design`). Strings: `locales/{en,vi}/git.ftl`, `git-bar.ftl`, `git-conflict.ftl`.

## Call flow
```mermaid
sequenceDiagram
  participant U as UI (stores/git.ts)
  participant A as App (commands/git.rs)
  participant E as Engine (git/*)
  participant G as sendrook-git
  participant W as watch::start
  U->>A: git_stage / git_commit / git_sync / git_resolve …
  A->>E: Engine::git_*
  E->>E: lock git.ops, git_repo (Repo::discover)
  E->>G: Cli::* on the blocking pool (setsid, FIXED_ENV, cancel)
  E->>E: request_refresh
  E->>G: Repo::status (gix) → marks via FileIndex
  E-->>A: subscribe_git (only when changed)
  A-->>U: git://changed (main + Git windows)
  U->>A: git_status (after each op, on focus)
  W->>E: batch: .git/ paths → refresh only; workspace paths → reload, then refresh
```

## Want to change X → touch
| Want | Change |
|---|---|
| New Git operation | `Cli` method (or a `Repo` read) in `sendrook-git` + lib test → `Engine::git_*` through `git_op` (writes) or `git_repo` + `blocking` (reads) → wrapper in `commands/git.rs` → handler list in `lib.rs` → command list in `build.rs` → `allow-git-*` in `capabilities/git.json` (+ `default.json` if the main window calls it) → pin in `tests/contract.rs` → regenerate `bindings.ts` → store function in `stores/git.ts` |
| New error classification | needle list at the top of `cli.rs` → `GitError` variant + `code()` → `EngineError` variant + `ERROR_CODES` → `errors.ftl` en + vi |
| New mark / file state | `GitMark` / `GitFileState` (model) → `own_mark` / `fold` → `git-letter-*` / `git-mark-*` in `locales` |
| New conflict field rule | `diffs` / `merge` in `git/conflict.rs` (keys must match between display and merge) |

## Traps
- Never write `.git` by hand and never change the index or refs through gix: gix only reads, every change runs the CLI.
- Never hold `session()` while Git runs: the watcher's `reload` takes `session.blocking_lock()`, and a checkout's file events would wait on it. `git_op` holds only `git.ops`.
- A subprocess in the same process group still reaches `/dev/tty` (ssh opens it directly and prompts): `setsid`, not `process_group(0)`. Without it a cancel also leaves helpers holding the pipes.
- `GIT_TERMINAL_PROMPT=0` alone does not stop askpass helpers: keep `GIT_ASKPASS=` empty and `SSH_ASKPASS` removed. `LC_ALL=C` is required for the stderr classification.
- `core.autocrlf=true` (the Windows default) makes LF files look modified: test repositories pass `-c core.autocrlf=false`; tests also need the isolated identity / config of `testkit::env` (or `git_support`), never the machine's.
- `git --version` on a Mac without the Command Line Tools opens an install dialog: availability is asked once per engine (`GitState.available`) after the login `PATH` is resolved.
- `trust::origin` checks `root/.git` only: a workspace in a subfolder of a repository has no origin there even though Git works.
- A pull must stay `--no-rebase`: with a rebase the `--ours` / `--theirs` of `take` swap meaning.
- A Git window command missing from `capabilities/git.json` fails silently in that window.

## Verify
`cargo test -p sendrook-git`; `cargo test -p sendrook-engine --test runner git_` (status, ops, sync, conflict, init); `cargo test -p sendrook-workspace --lib conflict::`; `cargo test -p sendrook-app --test run_ipc git_ipc::` and `--test it contract::`; acceptance `cargo test -p sendrook-engine --features acceptance --test acceptance m10::` (same for `sendrook-app`); UI `pnpm -C app/ui test src/lib/stores/git.test.ts src/lib/components/git`, `pnpm -C app/ui test:acceptance tests/acceptance/m10`.
