# Ship review M9B, lens: security

Range `61b63245..HEAD`. I checked the code and ran probes against `target/debug/sendrook` (rebuilt at HEAD) in a throwaway workspace under `/tmp`, with HOME and the data dirs isolated.

Counts: **P1 1 · P2 0 · P3 3**

## P1

### S1. Saved example body files are read from outside the workspace: absolute paths, `..` and symlinks (AR-86)
- **Evidence:** `crates/engine/src/mock/examples.rs::body` does `root.join(path)`, then `fs::metadata` and `fs::read`. It never canonicalizes the path and never checks that it stays under the root. The engine already has the checked helper, `crate::examples::body_file`, in `crates/engine/src/examples.rs:41`. It canonicalizes the path, resolves symlinks, rejects anything outside the root with `workspace.path_outside`, and requires `is_file()`. The mock does not use it. The workspace loader only warns when a body file is missing and accepts any path, so a collection file shared through git controls this path.
- **Probe (CLI, `sendrook mock --collection a --port 0`):** I edited the example YAML `body.path` and then requested `GET /leak`.
  - `../secret.txt` returned 200 and served the file from outside the root (`TOP-SECRET-OUTSIDE-ROOT`).
  - `/etc/hosts` returned 200 and served `/etc/hosts`. The reply had `access-control-allow-origin: *` even for `Origin: https://evil.example`.
  - `collections/a/api-test/link.body`, a symlink inside the root pointing outside it, served the target file.
  - `collections/a/api-test/fifo.body`, a FIFO, never got to `listening`: `timeout 8` killed it with exit 124. `fs::metadata().len()` is 0 for a FIFO or `/dev/zero`, so it passes the 16 MiB cap, and then `fs::read` blocks forever or keeps allocating. I did not run `/dev/zero` because of the OOM risk; that case is [INFERENCE] from the same code path.
- **Impact:** A shared or cloned workspace can make the mock serve any file the user can read, for example `~/.ssh/id_rsa` or token files. The file goes out over localhost with CORS `*` (D7), so any web page open in the user's browser while the mock runs can read it. The app path is affected too, because `mock_start_saved` and every reload call `examples::collect` for linked collections. A FIFO path hangs `mock_start`, and each reload ties up a blocking-pool thread forever.
- **ACs:** AC-19 (example sources) and AC-19.e (skip reasons), plus AR-86.
- **Fix:** In `examples::body`, resolve the path with `crate::examples::body_file(root, e)` (`root` is `Session.root`, already canonical via `root_of`). Map `PathOutside` and `ExampleAssetMissing` to the existing reason `"unreadable"`. Then read from the opened handle with `File::open(&p)?.take(MOCK_EXAMPLE_LIMIT + 1).read_to_end(..)` and return `too_large` when the length is over the limit. That also removes the gap between `metadata` and `read`. Add one runner test: an example whose `body.path` is `../x` and one that is an outside symlink must both give `mock.example_skipped {reason: "unreadable"}`, and `examples` must not count them.

## P3

### S2. Percent-encoded sensitive query names are not masked in the traffic log, events or CLI lines
- **Evidence:** `crates/engine/src/mock/live.rs::mask_query` (line 85) compares the raw key with `sensitive::QUERY`. The existing `console_redact::is_secret_param` (`console_redact.rs:310`) decodes the key first.
- **Probe:** `GET /leak?token=abc&api%5Fkey=SECRET1&Access%5FToken=SECRET2` produced this CLI line: `GET /leak?token=***&api%5Fkey=SECRET1&Access%5FToken=SECRET2 200 …`.
- **AC:** D20 and AC-15.d. The literal cases in the AC pass; only encoded names leak.
- **Fix:** In `mask_query`, use `crate::console_redact::is_secret_param(key)` instead of the inline check. That reuses the one decode-aware rule.

### S3. No header-read or idle timeout and no connection cap on mock connections
- **Evidence:** `crates/engine/src/mock/serve.rs::run` (line 69) uses `http1::Builder::new()` with no `.timer(..)`. In hyper 1.12, `common/time.rs::check` turns the default 30 s `header_read_timeout` into `None` when no timer is set. The accept loop spawns one task per connection with no limit.
- **Probe:** A connection that sent only the request line was still open after 35 s. Every such connection holds a file descriptor and a task in the app process until `mock_stop`.
- **Impact:** Only local processes can do this, because the mock binds `127.0.0.1` and browsers cap connections per host. It is local resource exhaustion (slowloris), not remote.
- **Fix:** Add `.timer(hyper_util::rt::TokioTimer::new()).header_read_timeout(Duration::from_secs(30))`. Both are already in the dependency set, so no new name goes into `Cargo.lock`. Optionally cap concurrent connections with a `tokio::sync::Semaphore` permit held by each connection task.

### S4. The pluralization in the `cli-mock-listening` en line is wrong
- **Evidence:** The probe printed `(0 operations, 1 examples)`. This is a display nit and not a security issue; it is noted only because the probe surfaced it. Check `locales/*/cli.ftl` `cli-mock-listening` for a plural selector. AC-21 only pins the presence of the url, so the AC is not broken.

## Verified OK (no finding)
- **Bind:** `serve::bind` always binds `(Ipv4Addr::LOCALHOST, port)`. `MockDef` and `SavedMock` have no host field. `MockArgs` has no `--host`. Grep finds no `0.0.0.0` or `UNSPECIFIED` in `mock/`, the CLI or the commands (AR-132).
- **Malformed and oversized requests:** binary garbage gets `400 Bad Request`. `Prefer` values of 600 KB and 1.2 MB get `431` from hyper's default buffer cap, and the process stays up. `parse_prefer` is linear. The request body is drained frame by frame and never buffered (D21). `Resolver::generate` is bounded by `MAX_DEPTH`/`budget`. `StatusCode::from_u16` falls back to 500, and no new `unwrap` or indexing in `answer` can panic on input.
- **CORS:** The mock sets `Allow-Origin: *` and `Expose-Headers: *` with `insert`, which replaces any same-named header from an example. It never emits `Allow-Credentials`, and browsers reject `*` with credentials anyway. Open CORS is the deliberate D7 decision (NEEDS-CONFIRM 1); it is what turns S1 into a browser-reachable leak.
- **Spec paths** from the CLI, `mock_server_create` IPC, or saved `SavedMock.source` all go through `sendrook_workspace::read_spec` → `resolve`. That requires the `specs/` prefix, rejects `.`, `..` and `\`, canonicalizes, checks the result is under the root, and enforces the 50 MiB cap.
- **Secrets:** `MockHit` carries method and path (masked) only, with no headers or body. `Authorization` and the other `sensitive::HEADERS` are excluded from example constraints in `examples::mock_example`, and the CLI hit line prints only method, path, status, source and ms.
- **Settings:** `mock_server_create`, `mock_server_delete` and `save_mock_knobs` go through `edit_settings`, a revision compare-and-swap retry that only touches `mock_servers`. The field is `serde(default, skip_serializing_if)`, with `extra` flattened, so other keys are preserved. Entries are scoped by `(workspace_id, root)`.
- **IPC:** The 8 `allow-mock-*` permissions are only in `capabilities/apidesign.json` (`windows: ["apidesign-*"]`), and `default.json` is unchanged. Each command resolves the engine from the calling window's binding.
- **Reload task:** It holds `Weak<MockState>` and `Weak<session>` and exits when the channels close or the upgrade fails. `ensure` respawns it if the receiver is gone. Serve tasks exit when the stop token is cancelled, which happens in `MockState::drop`, `mock_stop_all`, and when the last API Design window closes. I found no strong `Engine` cycle.
- **`watch.rs` seed:** `spec_revisions` runs inside `blocking` (all 4 callers). It reads each spec through `open_nonblocking` (`O_NONBLOCK | O_NOFOLLOW`) and `take(SPEC_FILE_LIMIT + 1)`, checks the canonical path is under the root, and holds one file at a time. The extra cost at open is bounded and is not a security issue.
