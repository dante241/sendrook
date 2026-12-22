# M10 ship: security lens

Scope: `git diff c1c5700a..HEAD`. I read: `crates/git/src/{cli,repo,status,read}.rs`, `crates/engine/src/git.rs` and `git/{ops,conflict,sync,init,status}.rs`, `crates/engine/src/watch.rs` (diff), `crates/workspace/src/{conflict.rs,lib.rs}` (diff), `app/src-tauri/src/commands/git.rs`, `windows.rs` (diff), `capabilities/{git,default}.json`, `app/ui/src/lib/stores/git.ts`, `GitSidebar.svelte`.
Probes: throwaway repos under `$TMPDIR` using the real `git` CLI, plus one scratch crate `/tmp/m10-sec-probe` that calls the real `sendrook_git::Repo::status()`. I did not change any tracked file.

## AC verdicts (only where they differ from PASS or need a note)

- AC-07: PASS as written. FIXED_ENV, removing `SSH_ASKPASS`, null stdin, `setsid` and killing the process group are all in place (`cli.rs:17-22, 80-91, 315-345`). F2 and F7 below are gaps in that env, but no AC-07 clause covers them.
- AC-12.d: PASS for the listed inputs (`../x`, `/etc/passwd` → `workspace.path_outside`). Git pathspec magic gets around the guard (F3), and so does an empty path list (F5). Both are against the intent of the clause and of AR-86 ("ở trong root").
- AC-17.b/c: PASS for slug file names. For file names with glob characters, data is lost (F2).
- AC-18: PASS for the scenario. It fails for an existing workspace whose `.gitignore` ignores a workspace file (F6).
- AC-19.b: PASS. `default.json` adds exactly `allow-git-status`, `allow-git-init` and `allow-window-open-git`. `git.json` (window `git-*`) has the 25 listed permissions and no `spec-*`/`mock-*`/`env-*`/`workspace-*`. The main window has no git write command beyond init.
- AR-82 (workspace trust): FAIL. Reading git status runs commands from the repo config of an untrusted folder, automatically (F1).

## Findings

### F1 · P1 · `crates/git/src/repo.rs:67` (`open`) + `crates/git/src/status.rs:79-84` + `crates/engine/src/watch.rs:134`. Git status runs repo-configured filter drivers before trust
`Repo::open` uses `gix::open` with default options. Its status (`repo.status()` → `index_worktree_status` → `diff::resource_cache` → `filter::Pipeline::options` → `extract_drivers`) builds a filter pipeline from the `filter.<name>.clean`/`process` drivers in the repository config. For any repository the current user owns, gix trusts it fully and lets repo-local sections through. When a tracked file's stat changed, gix runs the clean command to hash it.

Status is read automatically:
- by the watcher on every batch (`git.request_refresh()`),
- by the main window when a workspace is opened or focused (D33),
- after every engine save.

No workspace-trust check comes first. So opening a folder that arrived with its own `.git/` (zip, shared drive, a copied root, which the trust flow treats as `Unknown` precisely because it is untrusted) runs arbitrary commands with no prompt. The app's own rule (AR-82) and its precedent for local commands (`Engine::command_gate` for stdio MCP, AR-132) say: nothing from an untrusted workspace runs on this machine. Before M10, opening a workspace never ran git.

Probe (`/tmp/m10-sec-probe`, real `sendrook_git::Repo::status()`): a repo with `filter.evil.clean = "touch PWNED; cat"` and `.gitattributes` `* filter=evil`, and a workspace file rewritten after the commit. Result: `status ok=true files=Ok(1)` / `filter driver executed by gix status: true`.

Same family, but user-initiated: `git commit`/`pull` run `.git/hooks/*` of that folder.

Fix, either:
- open read repos with `gix::open_opts(git_dir, gix::open::Options::default().filter_config_section(|m| m.source.kind() != gix::config::source::Kind::Repository))`, or a reduced-trust equivalent, so repo-local drivers are ignored for status and diff; or
- gate `git_status`, the watcher refresh and the git write commands on workspace trust (`trusted` / `origin == git`), the same way `command_gate` does for MCP.

### F2 · P2 · `crates/git/src/cli.rs:284-296` (`take`, `remove`), `:205-209` (`stage`), `:212-226` (`unstage`). Paths are passed as glob pathspecs, so a resolve can destroy work in other files
Paths go after `--` but are still pathspecs, and git expands `*`, `?` and `[...]` in them. `git_resolve(path, Ours|Theirs)` runs `git checkout --ours|--theirs -- <path>` and then `git add -- <path>`. For a side that was deleted it runs `git rm -- <path>`. `repo.conflict()` checks the literal path, but the CLI expands it.

Probe: conflicted `c[1].req.yaml`, and an unrelated `c1.req.yaml` with uncommitted edits ("UNSAVED WORK").
- "Use Mine" (`checkout --ours -- 'c[1].req.yaml'` + `add`) silently put `c1.req.yaml` back to its index content (`keep`). The unsaved work is lost and the file is staged.
- `git rm -q -- 'c[1].req.yaml'` deleted both files.
- `git add -A -- 'a[1].txt'` also staged `a1.txt`.

Sendrook writes slug names, but AC-03 lists every file under the workspace (README, docs, teammates' files), so such names reach these commands from the status list.

Fix: add `("GIT_LITERAL_PATHSPECS", "1")` to `FIXED_ENV` (`cli.rs:17-22`). This covers stage, unstage, take, remove and the `rm --cached` fallback in one place, and also closes F3. Update the AC-07.a env-dump test to expect the extra variable.

### F3 · P3 · `crates/engine/src/git.rs:120-143` (`rel_path`). Pathspec magic gets past the workspace guard
`rel_path` accepts `:/outside.txt` (components `":"`, `"outside.txt"`) and `:(top)outside.txt`, because neither is `..`, absolute or an existing symlink. Git reads both relative to the top of the repository. When the workspace is a subfolder of the repo (supported, AC-03), `git_stage`, `git_unstage` and `git_resolve` act on files outside the workspace.

Probe from `api/`: `git add -A -- ':/outside.txt'` and `':(top)outside.txt'` both staged the top-level `outside.txt`.

Only reachable through crafted IPC: the UI sends status paths. But it defeats the AC-12.d/AR-86 guard the function exists for. A real file whose name starts with `:` is also mis-addressed.

Fix: `GIT_LITERAL_PATHSPECS=1` (F2) closes this. Optionally, `rel_path` can also reject a leading `:`.

### F4 · P3 · `crates/git/src/cli.rs:241-248` (`switch`). The branch name can be read as an option
`git switch -q <branch>` has no `--`. `git_switch("--orphan=x", false)` creates an orphan branch and empties the work tree (probe: `rc=0`, current branch `x`, `ls` empty). `"-"` switches to the previous branch, and `"--detach"` detaches HEAD.

The create path (`-c <branch>`) is safe: git takes the next argument as the value and rejects a leading `-` ("'-bad' is not a valid branch name"). The UI only offers branches from `git_branches`, so only IPC can reach this. `git switch -q -- main` works (probe), so the fix is free.

Fix: `&["switch", "-q", "--", branch]`.

### F5 · P3 · `crates/engine/src/git/ops.rs:37-43` + `crates/git/src/cli.rs:205-209`. `git_stage([])` stages the whole repository
With no paths, `git add -A --` falls back to git's "whole tree" default. Probe from subfolder `api/`: it staged `api/a` and the top-level `outside.txt`. During a merge it would also mark every conflicted file resolved with its markers in place.

`git_unstage([])` fails with a git usage error instead of a clean result. The UI's Stage All only shows on a change row, so paths is never empty there. IPC input is not validated, though.

Fix: return `Ok(())`, or reject, when `paths` is empty in `git_stage`/`git_unstage`.

### F6 · P2 · `crates/engine/src/git/init.rs:15-36` → `crates/engine/src/git.rs:236-247` (`init_repo`). A workspace `.gitignore` that ignores a workspace file leaves a half-made repository
`git_init` adds every `FileIndex` file by name (`git add -- <files> .gitignore`). For a path the user's `.gitignore` ignores, git exits 1 ("The following paths are ignored… Use -f"). Probe: `rc=1`; the other files stay staged. Ignoring an environment file is a common way to keep secrets out of git, e.g. `environments/` or `*.env.yaml`. Not force-adding it is the right call, but:
- `init_repo` stops at the `add` step, leaving `.git` with a staged index and no commit, and returns `git.command_failed {step:"init"}`.
- The next `git_init` then fails with "is already in a Git repository".
- The status shows a repo with no commit and everything staged.

Applies to `git_init` on an existing workspace (UC59 "Not a Git repository" → Initialize). Before M10 this path only ran on a fresh folder, where the `.gitignore` was generated.

Fix: add with `git add -A -- .` (honours `.gitignore`, never force-adds), or filter the list through `git check-ignore`, or treat that warning as non-fatal. Remove `.git` when a later step fails.

### F7 · P3 · `crates/git/src/cli.rs:80-91` (`Cli::command`). An inherited `GIT_DIR` / `GIT_WORK_TREE` / `GIT_INDEX_FILE` splits reads from writes
`gix::discover` ignores `GIT_DIR` (gix `discover.rs`: only `discover_with_environment_overrides` reads it). The CLI inherits the app's environment and does honour these variables. If the app is started from an environment that exports them (a shell inside a hook or rebase `-x`, an IDE terminal), stage, commit and switch hit a different repository or index than the one gix shows. FIXED_ENV only removes `SSH_ASKPASS`.

Fix: also `.env_remove` `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_COMMON_DIR` and `GIT_NAMESPACE`, then add `self.env` so tests can still inject.

## Checked, no defect
- **Prompts and hangs:** `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS=` (git's `prompt.c` treats set-but-empty as "no askpass", which skips `core.askPass` and `SSH_ASKPASS`), `SSH_ASKPASS` removed, `stdin(null)`. `setsid` takes away the controlling tty, so ssh passphrase and host-key prompts fail instead of blocking. Credential helpers still run, by design (AR-133).
- **Cancel:** `setsid` makes the child the group leader, and `kill(-pid, SIGKILL)` is sent before reaping, so the pid cannot be reused. A queued sync can be cancelled before it starts, because `exec` checks the flag first. One leftover risk: SIGKILL skips git's lockfile cleanup, so a cancel during the ref-update step can leave a stale `*.lock`. That is accepted by AC-07.f / D37 (kill the group), so it is not a finding.
- **Secrets in errors:** `message` is stderr capped at 400 chars. Git anonymizes credentials in remote URLs in its own messages ("Authentication failed for", "unable to access", "failed to push some refs to" all go through `transport_anonymize_url`). `GitMerge.remote`/`theirs` and `upstream` are remote and branch names, never URLs. Nothing in the git code logs.
- **Secret values:** secret rows are still blanked on save, and Fields resolve saves through `Engine::commit` at the id's own index path (`conflict.rs:116-121`), so no arbitrary path is written. The ours-side loader goes through the normal `Loader::read` + scrub. `.env` and `.sendrook/` stay ignored, and explicit adds of ignored paths are never forced.
- **Paths:** `rel_path` rejects `..`, absolute, prefix, empty and symlink-escaping existing targets (AC-12.d). `diff` reads the work-tree file only after that check. Git itself refuses paths beyond a symlink or outside the work tree.
- **Other arguments:** the commit message is the value of `-m` (a leading `-` is safe). A NUL in any argument fails at spawn with `command_failed{step:"spawn"}`.
- **IPC and UI:** commands are thin wrappers, and the window decides the engine (`windows::engine`). `git_log` is clamped to `GIT_LOG_LIMIT`. Git output is rendered as text: no `{@html}` or `innerHTML` in `components/git/*`, `GitWindow.svelte`, `PromptDialog.svelte` or `TextField.svelte`. Main calls only `git_status`, `git_init`, `window_open_git` (and the older `git_available`). Everything else lives in the Git window, which `git.json` covers.
