# Flow: GitHub Action

`action.yml` at the repo root is a composite action ("Sendrook run") that runs `sendrook run` on a workspace, collection, folder or request in a GitHub workflow, writes a step summary, uploads JUnit / JSON / HTML reports as an artifact and fails the job with the run's exit code. It adds no logic of its own: everything it reports comes from the CLI ([run-collection.md](run-collection.md), [modules/cli.md](../modules/cli.md)).

```mermaid
sequenceDiagram
  participant W as workflow (uses: <repo>@ref)
  participant A as action.yml (composite)
  participant C as sendrook run
  participant S as action/summary.sh
  W->>A: inputs path, env, trust, args, working-directory, sendrook-path, artifact-name
  A->>A: sendrook-path empty → dtolnay/rust-toolchain@stable + cargo install --locked --path $GITHUB_ACTION_PATH/crates/cli
  A->>C: run <path> --reporter junit,json,html --reporter-{junit,json,html}-export <dir>/{junit.xml,report.json,report.html} [--env] [--trust] [args…] (set +e)
  C-->>A: exit code → outputs exit-code, report-dir
  A->>S: if always(): summary.sh <dir>/report.json → $GITHUB_STEP_SUMMARY
  A->>A: if always(): actions/upload-artifact@v4 (name artifact-name, if-no-files-found ignore)
  A-->>W: exit "${EXIT_CODE:-1}"
```

## Steps
1. **Inputs**: `path` (required), `env` → `--env`, `trust: "true"` → `--trust` (scripts run for this invocation only), `args` (extra words split by the shell with globbing off: `set -f`), `working-directory` (reports go to `<working-directory>/sendrook-reports`), `sendrook-path` (a prebuilt binary; skips the toolchain + `cargo install`, which takes minutes and is not cached), `artifact-name` (default `sendrook-reports`).
2. **Run step** (`id: run`): inputs reach the script through `env:` (`SENDROOK_TARGET`, `SENDROOK_ENV`, `SENDROOK_TRUST`, `SENDROOK_ARGS`, `SENDROOK_BIN`), never interpolated into the script text; the command is built as a bash array; `set +e` so the exit code is captured and written to `$GITHUB_OUTPUT` as `exit-code` plus `report-dir`.
3. **Step summary** (`action/summary.sh <report.json>`): reads the `sendrook.run/1` document with `jq`; writes `## Sendrook run: <target>`, a totals table (requests, passed, failed, errors, tests passed/failed, duration), `> Error: <code>` for `report.error`, and a `### Failed` list (first failed test name, else the item error code, else the outcome) with `|` escaped. No readable report → `> Sendrook: no report (<path>)`. Writes to stdout when `$GITHUB_STEP_SUMMARY` is unset; always exits 0.
4. **Artifact**: the whole report dir, also after a failed run.
5. **Exit**: the last step exits with `exit-code` (1 when the run step never set it), so the job fails exactly as the CLI would: 1 failed tests, 2 errors, 130 cancelled.

## Self-test
- `action/selftest/` is a small workspace (`sendrook.yaml`, collection `selftest` → `Health`: `GET {{baseUrl}}/health` with an assertion row `status eq 200`, env `ci` with `baseUrl = http://127.0.0.1:8787`; `.gitignore` keeps `.sendrook/` and `.env` out).
- `.github/workflows/ci.yml` job `action`: serves `/health` with `python3 -m http.server 8787 --bind 127.0.0.1`, runs `uses: ./` with `path: action/selftest`, `env: ci`, then checks `exit-code` = 0 and `report-dir/report.html` exists.
- Local tests (`crates/cli/tests/run_cli/action.rs`): `action.yml` / `ci.yml` read as YAML values and their steps checked; `action/summary.rs` runs `summary.sh` on `run_json` of a hand-built report; `action/selftest.rs` runs the self-test workspace against a local `/health` (rewriting `CI_BASE`) and checks the `action` job.

## Want to change X → touch
| Want | Change |
|---|---|
| New input | `inputs:` in `action.yml` → `env:` of the run step → append to `cmd` → `run_cli` `action::` tests |
| New output | `outputs:` (value from `steps.run.outputs.*`) → `echo key=value >>"$GITHUB_OUTPUT"` in the run step |
| More in the summary | `jq` program in `action/summary.sh` (read only `sendrook.run/1` fields; escape `|`) → `action::summary` tests |
| New report kind | CLI `Reporter` first ([run-collection.md](run-collection.md)) → `--reporter` list + `--reporter-<kind>-export` in the run step → `report-dir` description |

## Traps
- Never put `${{ inputs.* }}` inside a `run:` script: pass it through `env:` (script injection). `args` is split on purpose; keep `set -f` around it so `*` is not globbed.
- Every step after the run uses `if: always()` (summary, artifact) or reads `exit-code`; the run step itself must not fail (`set +e`), or the summary and artifact steps lose `report-dir`.
- `summary.sh` needs `jq` (present on GitHub runners) and must stay exit 0: a summary problem must never change the job result.
- The self-test env hard-codes `http://127.0.0.1:8787`; the `ci.yml` server and the local test's `CI_BASE` must match it.

## Verify
`cargo test -p sendrook-cli --test run_cli action::` (`action::summary` is unix only); acceptance `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m6a::action::`; in GitHub, the `action` job of `ci.yml`.
