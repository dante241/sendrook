## M4B-history: engine and persistence facts

Everything below comes from reading code and docs. I ran no builds or tests. Line numbers are approximate where marked "~".

**1. Where a send completes and the best hook**
- **One send path.** Both `Engine::execute` (CLI, `crates/engine/src/send.rs:175`) and `send_for_tab` (`response.rs:513`) go through `run` (`send.rs:~188`). `run` sends each chained dependency, then the request, all through `send_one` (`send.rs:247`).
- **Data at the `Outcome::Completed` arm** (`send.rs:~341-388`):
  - `response: Response` and `sent: SentRequest` (`model/src/response.rs:55,101`). `SentRequest` has method, final URL, version, wire headers with `origin`, and only `body_size` (no request body).
  - The `Origin` (`console.rs:61`): `workspace_id`, `workspace_name`, `request_id`, `request_name`, `tab_id`.
  - `secrets: Vec<String>` (env, prompt answers and auth values this send inserted), the effective environment (`plan.env`), and the `warnings`.
- **Body:** `ResponseBody::Memory` or `File(tmp)`. The spill threshold is `spill_bytes`, default 10 MiB (`model/src/settings.rs:97`); `wire_body` is the raw copy when the body was decoded. The arm already reads a prefix of a `File` body on the blocking pool for the console. Extend that one read to the first 1 MiB instead of opening the file twice.
- **Who deletes spill files:** the app's `ResponseSnapshot` deletes them (registered in `ResponseFiles`, `response.rs:~108`); the CLI deletes them itself; `run` deletes dependency bodies via `discard`. History must therefore copy at most 1 MiB before the `Response` is moved into `ExecutionResult`.
- **Masking to reuse:** `ConsoleStore::finish` (`console.rs:160-230`) redacts the exchange with `console_redact::headers`/`url` plus `Secrets::scrub_in_place`, on a `Secrets` filled by `begin` (`console.rs:104`) and stored in the `Recording`.
  - Further helpers: `Secrets::of(values)` (`console_redact.rs:91`), `scrub_bytes` (`:100`, used for bodies), and the name list in `sensitive::HEADERS`/`QUERY`.
  - `ResponseSnapshot.secrets` (`response.rs:140`, set at `:544`) already carries these values so examples can be masked.
- **Best hook:** call `history.record` in `send_one`'s Completed arm, next to `console.finish`.
  - Factor the redaction in `finish` into a shared `redact_exchange(&mut Secrets, &SentRequest, &Response)` used by both the console and history. Do not record from inside `ConsoleStore`: OAuth2 token requests (`oauth2.rs:358`) also produce console entries, and their bodies contain tokens.
  - Decide whether to record failed or cancelled sends; the console keeps them.
  - Decide whether to record dependency sends; today they reach `send_one` with `tab = None`.

**2. Existing response store, N-recent, and diff (M2)**
- `ResponseStore` (`response.rs:31`) keeps only the `current` and `previous` snapshot per tab (`rotate`, `:52`), in memory only. Nothing keeps N responses per request yet. `ResponseSnapshot.request_id` is `#[expect(dead_code)]` (`:130`).
- **Diff can be reused unchanged:** `response_diff(job, current: ResponseRef, baseline: ResponseRef)` (`transform.rs:251`). Inputs come from `resolve_source` (`source.rs`), and its lease closure picks `Lease::Snapshot` or `Lease::Held`.
  - Adding `ResponseRef::History { id }` means: `resolve_source` builds a snapshot from the history row, then `Lease::Held`. Use the memory body or `ResponseSnapshot::borrowing` (`response.rs:~201`), whose temp file needs an owner — use `new(..., &response_files)` so `remove_response_files` cleans it up.
- **"Open from history" can copy `example_open`** (`examples.rs:316`): it builds a `ResponseView` and calls `responses.install(view_id, …)` (`response.rs:88`). Add a `ResponseSource::History { entry_id }` variant (`model/src/response_tools.rs:11`). `ResponseView.sent` can hold the masked `SentRequest`.
- **"Save to collection":** `create_item(parent, kind, name, index)` (`ops.rs:593`) only creates an empty GET. Precedent for filling a request: `import_curl` (`send.rs:498`) writes into a draft. For reopen/save, store the templated request from `drafts::current(s, id)` (`drafts.rs:28`), with `{{var}}` kept. Mask typed sensitive values with `export_mask`-style rules; `export_mask` itself works on `ResolvedRequest` (`export.rs:81`).

**3. Settings and the data directory**
- `UserSettings` (`model/src/user.rs:11-42`) uses `#[serde(default)]` plus `extra: Extra`. It has `display_limit_bytes` (2 MiB, `:23,57`) but no history fields and no `data_dir`. Writes go through `set_user_settings_checked(settings, expected_revision)` (`engine/src/settings.rs:256`), which compares and swaps on the revision.
- **How `data_dir` is resolved today:**
  - The app computes it by hand in `app_data_dir(identifier)` (`app/src-tauri/src/lib.rs:399`): macOS `~/Library/Application Support/<id>`, Windows `APPDATA`, Linux `XDG_DATA_HOME` or `~/.local/share`.
  - `app_state` (`lib.rs:327-345`) sets `settings_path = data_dir/settings.json` and `SharedOptions.data_dir = Some(data_dir)` (`engine/src/lib.rs:82`). `SharedOptions` is immutable inside `EngineShared.options`.
  - `AppState::data_dir()` is derived from the parent of `settings_path` (`lib.rs:42`) and feeds `app_info.data_dir` and `app_reveal_data_dir` (`commands/app.rs:59,70`). The UI shows it in `SettingsScreen.svelte` (`:92-97,157,393`).
- **Files in `data_dir` today:** `settings.json` and `cookies/<workspace_id>.json` (`cookies.rs:103`, saved 0600). Nothing else:
  - Secrets live in the OS keychain or in the workspace's own `.sendrook/secrets.age`.
  - Spill files go to the OS temp dir (`http/src/spill.rs:63`).
  - The file logs AR-72 asks for do not exist yet (no `tracing_appender` found).
- **What a move needs:**
  - `settings.json` must stay at the OS default path, because it is the pointer. Only `history.db` and `cookies/` move.
  - `options.data_dir` is read at `cookies.rs:183,218,242,273,379,388` and `workspaces.rs:244`. It must become mutable (e.g. `RwLock<Option<PathBuf>>` on `EngineShared`), or the app must restart after a move.
  - The open SQLite connection must be closed, the files moved or copied, and the store reopened.
  - `AppState::data_dir()` must stop being derived from `settings_path`.
- The design (`Settings.dc.html:129-133`) shows: Data folder with "Show in Finder" and "Change…"; History "30 days or 5000 entries"; "Responses kept per request" 10; "Clear history".

**4. Dependency policy**
- `Cargo.lock` contains no SQLite crate (`rusqlite`, `libsqlite3-sys`, `sqlx`); `ulid` is already present.
- `deny.toml` license allow-list: MIT, Apache-2.0 (incl. WITH LLVM-exception), ISC, BSD-2/3-Clause, Unicode-3.0, Zlib, CDLA-Permissive-2.0, MPL-2.0, CC0-1.0. Bans: `wildcards = "deny"`, `aws-lc-rs` denied, `multiple-versions = "allow"`.
  - `rusqlite` and `libsqlite3-sys` are MIT; the bundled SQLite source is public domain under the MIT-declared crate. [INFERENCE] I believe `rusqlite` with `bundled` compiles SQLite with FTS5 enabled; confirm with `cargo deny check` and an FTS5 smoke test.
- The new dependency must be declared under `[workspace.dependencies]` (AR-05), with an exact version, never `*`.
- `rust-version = "1.98"` (`Cargo.toml:8`).
- The CLI links the engine, so it would also link bundled SQLite (about 1–2 MB) against the "CLI binary < 20 MB" budget.

**Rules that constrain M4B (verbatim, `agents/planning/sendrook/ARCHITECTURE.md`)**
- :41 `| AR-01 | Phụ thuộc chỉ đi **xuống**: adapter → engine → infra/domain → model. Không crate nào dưới được import crate trên. Không vòng. |`
- :43 `| AR-03 | `app` và `cli` **chỉ** phụ thuộc `sendrook-engine` (+ `model` cho type). Không gọi thẳng `http`/`workspace`/`store`. |`
- :45 `| AR-05 | Một Cargo workspace, một `Cargo.lock`, `edition = "2024"`, MSRV = Rust stable mới nhất − 2 bản, khai `rust-version`. Dependency chung khai ở `[workspace.dependencies]`. |`
- :65 `| AR-10 | Mọi thực thể có `id` là **ULID** sinh khi tạo, không đổi khi rename/move. History, runner, tab GUI tham chiếu bằng id, không bằng đường dẫn. |`
- :119 `  E->>St: ghi history (đã che secret)`
- :125 `| AR-30 | Thứ tự trên là **duy nhất** và dùng chung cho GUI, CLI, runner. Không đường gửi nào bỏ qua engine. |`
- :139 `| AR-44 | Body response stream ra disk khi > 10 MB; GUI nhận preview (tối đa 2 MB) + đường dẫn file. Không bao giờ đẩy 50 MB qua IPC. |`
- :145 `| AR-50 | `engine` sở hữu một `tokio` runtime multi-thread. API công khai của engine là `async`. |`
- :162 `| AR-70 | Crate thư viện: lỗi bằng `thiserror`, enum riêng từng crate. `anyhow` chỉ được dùng trong `cli` và `app`. |`
- :163 `| AR-71 | Crate thư viện cấm `unwrap`/`expect`/`panic!` ngoài test (`clippy::unwrap_used`, `expect_used` = deny). Lỗi parse file chỉ rõ file + dòng + cột. |`
- :173 `| AR-85 | History lưu request đầy đủ + response body tối đa 1 MB (phần dư cắt, ghi cờ `truncated`), giữ 30 ngày hoặc 5.000 bản ghi (cái nào tới trước), cấu hình được trong settings. |`
- :175 `| AR-83 | History và export tự che giá trị secret và token auth (`***`). …`
- :211 `| AR-112 | License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI. |`
- :220 AR-120: errors carry a `code()` plus args, translated by the UI.
- ROADMAP:67 (M4B export contract): `sendrook_store::{Store::open(dir), History::{record, search, get, list_for_request, prune}}`, and `HistoryEntry {id: Ulid, request_id, sent: SentRequest (đã che), response_head, body ≤ 1 MB, truncated}`.

**5. Workspace and request identity**
- **Workspace:** `Workspace.id` is a ULID stored in `sendrook.yaml`. It stays the same when the folder is moved (`Engine::move_root`) or renamed. A copied folder has the same id; the trash code already guards this with `manifest_id` (`workspaces.rs:~247`). A standalone request file gets a fresh `Id::new()` on every open (`ops.rs:~556`), so its history cannot be grouped by workspace.
- **Request:** `Request.id` is a ULID that survives rename and move (AR-10). Duplicate and import create new ids. A request may be deleted later while its history rows remain.
- **Trash:** `WorkspaceRegistry::trash` (`workspaces.rs:~244-262`) calls `Deleted::take` (`:441`), which deletes the workspace's secrets and its cookie jar (`cookies::take_saved`). This is skipped when another recent or open workspace has the same id, and everything is put back if the trash fails. The design says history is removed too (`WorkspaceSettings.dc.html:109`).

**6. CLI**
- `sendrook send` uses the same `execute_blocking` → `run` path (`crates/cli/src/main.rs:~424`), but sets `data_dir: None` (`:393`). It has no persistence (its cookies stay in memory too). If the store is only opened when `data_dir` is `Some`, CLI sends are not recorded, consistent with cookies.

## Bổ sung bản đồ
- **New crate:** add `crates/store` (`sendrook-store`, depending only on `sendrook-model`) to `allowed()` in `crates/engine/tests/layering.rs`, and add it to the `sendrook-engine` set there. Also add it under `[workspace.dependencies]`.
- **Record a send:**
  1. In `send.rs` `send_one`, Completed arm: read the first 1 MiB of the body once (memory or file).
  2. Run a shared `redact_exchange` (factored out of `ConsoleStore::finish`) plus `Secrets::scrub_bytes` on the body.
  3. Call `Engine::blocking(store.record(entry))`.
- **Where the store lives:** an `Option<Arc<Store>>` (or lazily opened store) on `EngineShared`, beside `console`. It is opened from `data_dir/history.db` only when `data_dir` is `Some`.
- **Settings:** add `UserSettings.history: HistorySettings {max_days, max_records, responses_per_request}` with `#[serde(default)]` and `extra`, plus `data_dir: Option<String>`. Regenerate the bindings. Run prune after each record and when settings change.
- **N recent plus compare:** `list_for_request(request_id, n)` → new `ResponseRef::History{id}` → `resolve_source` → `Lease::Held` in `response_diff`. The UI part is `DiffView.svelte` `baselineOf`.
- **Reopen:** a new `ResponseSource::History` plus an `install` like `example_open`. The masked `SentRequest` goes in `ResponseView.sent`.
- **Moving the data dir:** make `options.data_dir` mutable or restart the app; move `cookies/` and `history.db`; keep `settings.json` in place; fix `AppState::data_dir()`.
- **Trap — tests:** many engine tests set `data_dir: Some(tempdir)` (`app_prefs`, `cookies`, `secrets`, `trash`, `workspaces`, `acceptance_m3b`/`m4r`), so they would all open a database. `tests/secrets.rs:460` asserts that no file under `data_dir` contains a secret, which makes it a ready leak test for history.
- **Trap — quitting:** a quitting app drops nothing (only `on_exit` → `remove_response_files` runs). Use WAL mode with short transactions, and register any temp body files of history snapshots in `ResponseFiles`.
- **Trap — locks:** do no SQLite IO under the session lock or on async threads; use `Engine::blocking`.
- **Trap — trash:** `trash` must delete the workspace's history rows (respecting the shared-id guard) only after `bin.trash` succeeds, or put them back on failure.