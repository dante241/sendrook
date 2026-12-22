# M4B ship review round 1
## security
**Security review of `d129afd..3dc6a1f` (history, masking, data folder): no blocker, but 4 P2 issues need fixing before merge.** All findings come from reading the code; I ran no tests. Two of the P2s fall under AR-83. The worst one deletes the user's data without any warning.

**Findings**

- **P2 · `crates/engine/src/data_dir.rs:396-403` (`check`) and `:164`, `:260` (`run`, `remove_old`) · AC-12, D4, D19.**
  - **Bug:** a move target inside the old folder's `cookies/` (for example `<data>/cookies` or `<data>/cookies/x`) passes every check.
  - **Why it passes:** it is not `same`, it is writable, and `occupied()` only looks for `target/history.sqlite` and `target/cookies`.
  - **What happens on restart:** the DB and jars are copied into the target and `data_dir` is switched. Then `remove_old` runs `remove_dir_all(<old>/cookies)`, which is the new data folder. All history and cookies are lost.
  - **Why nobody notices:** the notice still says `moved` with no warning, and the store then reopens an empty DB. No test covers this.
  - **Fix:** in `check`, and again in `Mover::run`, refuse any target where `root_of(target)` starts with `root_of(current)/cookies`. Return `invalid_data_dir` (`same` or a new reason).
- **P2 · `crates/engine/src/history_mask.rs:17-33` (`mask_template`) · AR-83, AC-04, D14.**
  - **Bug:** a URL typed as `https://user:p4ss@host/...` keeps its password in `request_json`.
  - **Why:** `mask_url_query` only handles the query string, and the template is never scrubbed with `Secrets`. That is true even though `console_redact::url` learns `p4ss` and strips it from `sent.url`.
  - **Impact:** a plaintext password lands in `history.sqlite`, and Save to Collection copies it into the YAML.
  - **Fix:** mask the userinfo password in the template URL (for example `user:***@`), or run `secrets.scrub_in_place` over the template's string fields after `redact_exchange`.
- **P2 · `crates/engine/src/history_mask.rs:30-34` · AR-83 ("history masks secret values and auth tokens"), AC-04 ("literal Auth fields in the template become `***`").**
  - **Bug:** `leaks::AUTH_KEYS` (reused under D14) has no entries for these auth fields: JWT `secret` and `private_key` (PEM), OAuth1 `consumer_secret`, `token` and `token_secret`, AWS SigV4 `session_token`, and the OAuth2 password-grant `password`.
  - **Impact:** typed literal values for those fields are stored as-is in `request_json`.
  - **Fix:** mask those fields in `mask_template`, and list them in `masked_fields`. No test covers these auth kinds.
- **P2 · `crates/engine/src/history_mask.rs:205-219` and `crates/store/src/history.rs:425-431` · AC-05 ("Raw/Form body text stored ≤ limit"), AR-85.**
  - **Bug:** form fields are never cut to `max_body_bytes`, unlike Raw text and multipart text.
  - **Impact:** `search_text` also indexes every form value in full instead of passing it through `leading()`. A large form value is stored and indexed without a cap.
  - **Fix:** cut the values (and mark them truncated), and pass them through `leading()` when indexing.
- **P3 · `crates/store/src/history.rs:81` and `backup_to`/`VACUUM INTO` (line 378).** `history.sqlite`, `-wal` and the moved copy are created with the default umask, usually 0644. Cookie jars in the same folder are explicitly 0600 (`cookies.rs:158-165`). History bodies still hold PII and unlisted tokens. No AC requires this. **Fix:** set 0600 after open/backup on Unix.
- **P3 · `crates/engine/src/data_dir.rs:407-418` (`writable`).** The probe opens `.sendrook-write-test` with `create + truncate`. That follows an existing symlink and truncates the file it points to. **Fix:** use `create_new(true)` and treat `AlreadyExists` as writable after removing the link.

**Checked and found clean**
- **SQL:** every query is parameterised. The `format!` calls only splice in constant column lists or `delete_where` conditions.
- **FTS5:** search text is wrapped as a phrase with `"` doubled, and the short-text `LIKE` path escapes `%`, `_` and `\`. AC-07.f input is treated as literal text.
- **Header masking:** `Set-Cookie`, `Cookie` and `Authorization` are fully masked in sent and response headers, the FTS text and the header diff (D41).
- **JSON masking:** sensitive JSON keys are masked in request and response bodies, including a value cut off at the end, and `{{var}}` is kept (D14).
- **Response cap:** the response body is read to `max + longest secret` before scrubbing, so a secret cut at the 1 MiB boundary is not stored. `truncated` is set from `body_len`.
- **Failed sends:** the URL is masked and the warnings (message and args) are scrubbed.
- **Data-folder cleanup:** `remove_old` and `Created::remove` only touch `history.sqlite*` and `cookies/` and never follow symlinks. `jars()` skips symlinks, and the target is re-checked with `occupied` at startup.
- **IPC:** `history_view`/`history_open` check tab ownership, `workspaces_history_clear` only accepts known recent workspace paths, and `limit` is capped at 200.
- **UI:** no `{@html}`, `innerHTML` or `href` sinks in history, compare, diff or settings. Stored data is rendered as escaped text.
- **Leak test:** `history_record.rs::leak` scans `history.sqlite`, `-wal` and `-shm` for all 3 AC-04 secrets. `tests/secrets.rs` not covering history matches the plan (plan review round 1, item #5). That test does not cover the gaps above (URL userinfo, JWT/OAuth1 auth fields).

**Verdict:** incorrect, because of the silent data loss in the data-folder move and two AR-83 masking gaps; the rest of the history pipeline holds up. Confidence 0.8.## correctness
Phase M4B **chưa đạt** về correctness. Có 5 lỗi P2 thật trên đường chạy và 4 nit P3. Các test hiện tại không bắt được lỗi nào trong số này: hai test còn chốt cứng hành vi sai (ac18_a, ac17_c). Tôi chỉ đọc code và test, không chạy lệnh test nào.

**AC nào code KHÔNG thỏa hoặc test không thực sự đo?** AC-06 với settings sửa tay, AC-09.c và D17 (tham chiếu chain trong bản nháp), AC-17.c và AC-21 (số Headers ở chế độ Body), AC-18.a/c (chưa loại bản đang hiện), và D9 (SQLite chạy trên thread async).

**P2 (nên sửa)**
- **P2 · `crates/engine/src/lib.rs:173-181` + `crates/engine/src/history.rs:229` · AC-06, D15, AR-12.**
  - **Lỗi:** giới hạn `history` đọc từ `settings.json` không được `validate()` (`load_user_settings` ở `settings.rs:223`). Nếu `settings.json` có `max_entries: 0` (hoặc `max_days: 0`), lúc khởi động `prune_in` chạy `LIMIT -1 OFFSET 0` (hoặc `cutoff = now`) và **xoá toàn bộ history**. Mỗi lần chèn sau đó cũng xoá luôn bản vừa chèn.
  - **Hệ quả thêm:** mọi `settings_set` khác (theme, ngôn ngữ…) đều bị từ chối với `settings.invalid_history_limit`.
  - **Sửa:** lúc load, nếu không hợp lệ thì về `HistorySettings::default()` kèm cảnh báo, hoặc clamp.
- **P2 · `crates/engine/src/settings.rs:287-296` · D9 ("engine chỉ gọi store qua `Engine::blocking`").**
  - **Lỗi:** `set_user_settings_checked` là hàm sync và gọi `store.prune` (chiếm `Mutex<Connection>` và xoá cả FTS). Lệnh Tauri `settings_set` (async, `commands/settings.rs:56`) gọi thẳng hàm này, nên SQLite IO chạy trên worker async. Hạ từ 50 000 xuống 100 bản là một lần xoá lớn.
  - **Sửa:** tách phần prune ra một hàm async chạy qua `blocking` (như `set_data_dir` đang làm).
- **P2 · `crates/engine/src/chain.rs:235` (không được sửa trong diff; liên quan `vars.rs` `ancestry_of`) · AC-09.c, D17.**
  - **Lỗi:** `target()` lấy `home` bằng cách tìm `from` trong cây. Bản nháp chưa lưu không có trong cây nên `home = None`, và tham chiếu theo tên trong cùng collection (`{{response("Login")…}}`, ví dụ ở AC-02) không còn phân giải được. Bản nháp vì vậy chạy khác request gốc. D17 yêu cầu `chain::plan` tra id qua `Unsaved`.
  - **Sửa:** khi không thấy trong cây, lấy collection qua `parent_of(session, from)` → `container_ancestry`.
- **P2 · `crates/engine/src/drafts.rs:104` ↔ `app/ui/src/lib/components/editor/RequestEditor.svelte:304`.**
  - **Lỗi:** với id chưa lưu, `discard_draft` giờ **xoá hẳn request**. Nhưng chức năng hoàn tác sau khi dán cURL vẫn gọi `request_discard` để "trở về bản đã lưu" khi `!wasDirty`, mà tab mới mở từ history thì có `dirty=false`. Kết quả: engine mất request, tab vẫn mở, `edit_request` và gửi đều ra `NotFound`.
  - **Sửa:** với tab có `draft`, hoàn tác bằng các `request_edit` (nhánh dirty); hoặc tách riêng "revert" và "drop" ở engine.
- **P2 · `crates/engine/src/transform.rs:268` + `app/ui/src/dev/fixture-data.ts:830` · AC-17.c, AC-21.**
  - **Lỗi:** engine chỉ tính `changed_headers` khi `part = Headers`. Ở chế độ Body (mặc định, đúng trạng thái artboard "Body … Headers 1"), app thật không hiện `compare-headers-count`. Mock của fixture lại trả `changed_headers: 1` cho cả diff Body, nên cổng fidelity đo một trạng thái engine không bao giờ tạo ra.
  - **Test:** `compare.test.ts` chỉ kiểm số này sau khi đã chuyển sang Headers.
  - **Sửa:** engine luôn tính `changed_headers` (rẻ), hoặc mock trả `null` khi part là Body.

**P2/P3**
- **`app/ui/src/lib/components/viewer/DiffView.svelte:70` · AC-18.a ("trừ bản đang hiện"), AC-18.c.**
  - **Lỗi:** chỉ loại bản đang hiện khi `source.type === 'history'`. Với response live, bản history mới nhất chính là lần gửi đang hiện (vừa được ghi nền). Ở lần gửi đầu tiên của tab, `compare-previous` lấy `history[0]` làm mốc nên so response với chính nó.
  - **Test:** `ac18_a` chốt cứng việc liệt kê bản mới nhất.
  - **Sửa:** khi `previous_snapshot_id` là null thì bỏ bản mới nhất, hoặc engine trả history id của lần gửi trong `ResponseView`.

**P3 (nit)**
- `crates/engine/src/send.rs:339`: `limits` được chụp lúc bắt đầu gửi. Nếu đang có một lần gửi chạy dở mà người dùng hạ `max_entries`, lần ghi sau có thể để tổng = mới + 1, sai mệnh đề "sau mỗi lần ghi ≤ `max_entries`". Nên đọc giới hạn hiện tại ngay trong `write()`.
- `crates/engine/src/history/api.rs:64-75`: khi `text` ≥ 3 ký tự, mỗi dòng của trang gọi `get` và `body` (tới 1 MiB), tức khoảng 50 MiB đọc cho mỗi lần tìm sau debounce. Nên lấy preview trong một truy vấn, hoặc chỉ đọc 64 KiB đầu.
- `app/ui/src/lib/windows.ts:68` (ngoài diff) ↔ `stores/tabs.ts:21`: chuyển một tab chưa lưu sang cửa sổ mới làm mất `Tab.draft`. Tab bị ghi vào `local.yaml` (sai yêu cầu "tab chưa lưu không được persist"), và ⌘S gọi `request_save` nên ra `NotFound`.
- `historySelected` không được reset khi đổi workspace (`workspace.open` → `switchTo`) hoặc sau `history_clear`. Màn History có thể vẫn hiện hoặc Open bản ghi của workspace khác, vì `store.get` không lọc theo workspace.

**Test không thực sự đo**
- `ac13_a`: kiểm `"history://changed"` bằng so chuỗi trong mã nguồn (`||`). `ac13_d` mới là test đo thật.
- `ac15_l`: kiểm chữ ký của `VirtualList` bằng regex trên mã nguồn; `scrollToIndex` chỉ được đo trong `virtual-list.test.ts`.
- `acceptance_m4b/write_failed.rs`: AC-03.a không kiểm event `response://<tab>` khi store lỗi.
- AC-09.c: chỉ đo với `{{token}}`, không đo tham chiếu `response(...)` (che mất lỗi chain ở trên).

**Đã kiểm, không thấy lỗi**
- Các AC còn lại khớp code:
  - ghi lỗi transport mà không ghi lần huỷ, chain, OAuth2 hay CLI;
  - che dữ liệu kể cả body bị cắt ngang secret;
  - dọn khi mở DB và khi chèn;
  - giới hạn và con trỏ trang của `history_list`;
  - `parent` của `history_open` lấy từ request đang sống;
  - `Lease::Held` khi so với `ResponseRef::History`;
  - dời thư mục dữ liệu: rollback, cờ pending, D40;
  - trash chỉ xoá history sau khi `bin.trash` thành công, kèm kiểm id dùng chung;
  - `history_idle` và `Notify`;
  - đủ key i18n `en`/`vi`.
- Các test record, retention, write_failed, data_dir (engine) và CLI đều đo thật đúng mệnh đề của chúng.## convention
**Convention review of M4B-history (`d129afd..3dc6a1f`)**

Verdict: the code follows the conventions with no P0 or P1. Two documents are still owed and there are a few rule slips. I read the code and grepped the diff only; I ran no tests or gates.

**Findings**
1. **P2** · `CHANGELOG.md` and `docs/knowledge/**` are not touched by the range · AR-111, plus the "update CHANGELOG after every change" rule in `crates/engine/src/AGENTS.md`. `[Unreleased]` has no entry for any of the user-visible work: the History sidebar and search, the History view, Open and Save to Collection, Compare, the Settings › Data section (moving the data folder, history limits, Clear history), the workspace history row, Mod+Y / Ctrl+H, and the data-folder row and its Open button leaving Settings › Network (`settings-open-data-dir` removed). The knowledge map has no `sendrook-store` crate, no `history.rs`, `history_mask.rs` or `data_dir.rs`, no `history_*` / `app_data_dir_*` / `window_run_command` commands and no `history://changed` event. In INDEX the engine and app rows and `modules/{engine,app,ui}.md` never mention history. Earlier phases did this in their docs-close commit (M4 T18, M3B). **Fix:** do it in the M4B docs-close commit, before the phase is marked closed.
2. **P2** · `app/ui/src/lib/components/history/SaveToCollectionSheet.svelte` (new sheet) · breaks `.omp/rules/ui-contrast-layout.md` "New screens: every new screen or sheet MUST get a dev fixture and an entry in the responsive gate". `src/dev/screens/` only gains `history` and `settings-data`, and `tools/fidelity/responsive.js` only gains those two. The sheet (with its own 200 px field column, `width: calc(var(--s1) * 50)`) is never rendered at 1024/1285/1600 or in `vi`. Earlier sheets all got a fixture (new-workspace, prompt-vars, file-conflict, import, cookies). **Fix:** add a `save-to-collection` fixture plus a responsive entry. No artboard exists, so no fidelity pair is needed.
3. **P2** · `app/ui/src/lib/components/history/HistoryView.svelte:17-21` · breaks AR-121 (no hand-built strings). `when()` builds `${t('history-today')} ${time}` and `${day} ${time}`, although Fluent patterns for this already exist (`viewer-history-today = Today { $time }`, `viewer-history-yesterday`).
   - The same logic is copied three ways (`DAY_MS`, `startOfDay`, the Today/Yesterday/date label): here, in `HistoryList.svelte:19-39` and in `viewer/history-label.ts:6-23`. Each copy formats time differently (`hourCycle: 'h23'` vs `timeStyle: 'short'`).
   - **Fix:** one helper in `history-label.ts` that uses the Fluent keys. Keep the h23/Intl split that AC-15 and AC-17.b ask for as a parameter.
4. **P3** · `app/ui/src/lib/ui/PopUp.svelte:48-51` · the rule says to add every new text/background pair to `contrast.test.ts`. The new tag tones bring two pairs, `--bg` on `--m-post` and `--fg-on-accent` on `--accent`, but only `--err` on `--sel-bg` was added. The comment says "4.5:1 on both fills"; by my own calculation light is about 5.4:1, but no test checks it. **Fix:** add both pairs to `textPairs`.
5. **P3** · `locales/{en,vi}/history.ftl:52-53 / 46-47` · `app-data-dir-moved` and `app-data-dir-warning` sit in `history.ftl`. Every other `app-*` key lives in `app.ftl`, which has 29 of them. **Fix:** move both keys there.
6. **P3** · `HistoryCompare.svelte:329-337` · the `.error` rule is declared twice in a row. **Fix:** merge into one block.

**Checked and clean**
- **Plan ids in product code:** none (no `M4B`, `T<n>`, `AC-`, `D<n>`, AI mentions, TODO or debug output) in `crates/**/src`, `app/src-tauri/src`, `app/ui/src` (non-test) or `locales`.
- **Test naming:** matches the existing suites (`ac02_a_*`, `ac16_a_*`, `M4B_COMMANDS` like `M2_SIGNATURES`). No `.only`, `.skip` or `#[ignore]`.
- **Translations:** en and vi have the same keys in all 8 touched `.ftl` files, with no em dashes. All 14 new codes are in `ERROR_CODES` / `WARNING_CODES` with en and vi keys.
- **Hard-coded UI:** no literal UI strings, raw colours, px values, `opacity` or inline styles in the new Svelte code. Kit components are used throughout.
- **Selection and contrast:** the selected history row uses the shared selected style, and the error colour on it has a contrast test (`--err` changed to `#b52114`, recorded as D42).
- **Store crate:** `sendrook-store` uses `thiserror`, denies unwrap/expect/panic, and takes edition, rust-version and dependencies from the workspace (`rusqlite` is a workspace dependency).
- **Layering (AR-03):** guarded by `layering.rs` and the app contract test, which lists `sendrook-store`.
- **Lint exceptions:** the `#[allow]` and `let _ =` additions are commented best-effort cases.
- **Tauri commands:** named `<domain>_<verb>` and kept thin.
- **New screens:** `history` and `settings-data` have fixture, responsive and fidelity entries.
- **Cleanup:** the stray `.pyc` was removed and `__pycache__/` is now ignored.## tester
AC-07 and AC-23 fail; the other 21 ACs pass. The full matrix is in /tmp/m4b-ac-matrix.md and the logs are in /tmp/m4bt/. All 23 ACs are must-test, and every one has a mutation that made its own test fail. Each mutation was restored, and the tree is clean apart from your AGENTS.md change.

**Per-AC verdicts:**
- AC-01 PASS: store tests 28 ok, layering 14 ok, `cargo deny` licenses/bans ok. Mutating the `too_new` check (store history.rs:83) failed the test.
- AC-02 PASS: engine `record` 7 ok, CLI ac02_g ok. Mutation at send.rs:365 (record even when the send failed before the wire) failed ac02_f.
- AC-03 PASS (dropped the console warning, history.rs:180). AC-04 PASS (sensitive-key check made always-false, history_mask.rs:163). AC-05 PASS (`>` changed to `>=`, history.rs:403).
- AC-06 PASS (prune `OFFSET` +1). AC-08 PASS (clear-workspace treated as clear-all). AC-09 and AC-10 PASS (dropped the new-id line).
- AC-11 PASS (`changed_headers` −1). AC-12 PASS (`not_empty` check skipped). AC-13 PASS (removed `history_open` from the command list). AC-14 PASS (shared-id guard removed).
- AC-15 PASS: debounce set to 0 failed ac15_f. Fidelity region `history-rows` scores 100%/1.000 light and 99.76%/0.999 dark, with no WARN.
- AC-16 PASS (redacted note condition inverted). AC-18 PASS (`history:` option value renamed). AC-19 PASS (min check loosened). AC-20 PASS (vi key `history-not_found` commented out).
- AC-17 PASS: two mutations failed the tests (default B and the B filter). A third mutation (`i-1`) survived because in the test fixture A is always the newest entry, so the result doesn't change.
- AC-21 PASS: `compare.py` 41/41, no `phase: "M4B"` masks left. A source change made it fail as "stale capture"; I restored REPORT.md afterwards.
- AC-22 PASS: `responsive.js --check` PASS and `--self-test` ok. A source change made it fail on the hash mismatch.
- **AC-07 FAIL:** `ac07_d` (newest first) failed in 11 of 30 runs on its own. Two sends started in the same millisecond tie, and the tie is broken by a random ULID created when the background write runs (store history.rs:235, engine history.rs:410, model lib.rs:144). So a later send can be listed below an earlier one. Suggested fix: create the entry id with a monotonic ULID when the send starts, or break ties by send order (keep the paging cursor consistent with whichever key is used).
- **AC-23 FAIL:** fmt, clippy, `deny`, UI check/test/test:acceptance/build, `perf_response` (with and without `data_dir`) and the `$TMPDIR` count (25→25) are all green. But `cargo test --workspace --all-features` went red on the first run (the ac07_d flake). A second run with `--no-fail-fast` passed (2597 tests), so the gate is only unreliable because of AC-07.

**Gap (P3):** compare.test.ts never selects a middle entry as A, which is why the `i-1` mutation survived; one more case would cover it.

**New test files:** none. Every clause already had an executable test.

**Manual checklist (native only, written out in the matrix):** AC-13.g (app relaunches itself after Change… and moves the data) and AC-19.j (native folder picker, Show in Finder). No other manual clauses are visible in the browser, so I saved no screenshots.