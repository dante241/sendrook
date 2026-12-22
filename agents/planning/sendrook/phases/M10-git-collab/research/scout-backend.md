# M10 git-collab — scout: backend

## 1. Tóm tắt
- Đã có sẵn: `crates/engine/src/git.rs` (`GIT`, `available`, `init_repo`, `GITIGNORE_GENERAL`) chạy `git` CLI qua `std::process::Command` với PATH của tiến trình; `Engine::git_available` → lệnh Tauri `git_available` (New Workspace). `trust.rs` coi `root/.git` tồn tại = `TrustOrigin::Git`.
- `Cargo.lock` **chưa có crate gix-\*** nào. Đã có sẵn trong lock: `bstr`, `jiff`, `winnow`, `sha1`, `crc32fast`, `zlib-rs`, `hashbrown`, `parking_lot`, `smallvec`, `walkdir`, `thiserror`.
- Đề xuất: **gix cho phần đọc, git CLI cho phần ghi và mạng** (chi tiết §2). Code đặt trong crate mới `sendrook-git` (§3).
- Bẫy lớn nhất: file YAML còn marker xung đột làm `sendrook_workspace::open` hỏng **toàn bộ**; watcher `reload` nuốt lỗi → model đứng yên, không event (§4).

## 2. Thư viện: gix vs git CLI (Q1)
gix mới nhất = **0.91.0** (2026-11-22), `license = "MIT OR Apache-2.0"`, `rust-version = "1.95"` (≤ MSRV 1.98, ổn).
Nguồn: crate-status.md của gitoxide, docs.rs gix 0.91 features, docs.rs `gix_status::index_as_worktree::EntryStatus`.

| Thao tác | gix 0.91 | Chọn |
|---|---|---|
| status (index↔worktree, untracked qua dirwalk, rename) | ✓ `status` | **gix** |
| conflict / unmerged stages | ✓ `EntryStatus::Conflict` (summary + các stage); blob của stage 1/2/3 đọc từ index | **gix** |
| diff HEAD↔worktree, index↔worktree | ✓ (tree/index với worktree, blob diff) | gix đọc blob; diff text dùng `similar` (đã có trong workspace deps) |
| diff tree↔index (đã stage so với HEAD) | ✗ ("tree with index [ ]") | đọc blob HEAD:path và blob index rồi diff bằng `similar` |
| stage / unstage | gix-index ghi được ở mức plumbing, nhưng "add files with .gitignore handling [ ]" | **CLI** `git add -- <p>` / `git restore --staged -- <p>` |
| commit | "create commit from tree" ✓ nhưng tree-from-index ✗, không hooks, không ký | **CLI** `git commit -m` (tôn trọng hooks, gpg, identity) |
| branch list, HEAD, upstream, ahead/behind | ✓ refs, rev-parse upstream, merge-base | **gix** |
| branch create / checkout (switch) | ✗ ("checkout, switch … [ ]") | **CLI** `git switch [-c] <b>` |
| fetch | ✓, nhưng file:// / ssh tự chứa ✗ (vẫn gọi upload-pack) | **CLI** (cùng đường credential với push) |
| pull (merge) | merge workflow ✗ (không MERGE_HEAD) | **CLI** `git pull --no-rebase --no-edit` |
| push | ✗ | **CLI** |
| credentials | ✓ (cascade helper) nhưng không cần khi mạng đi qua CLI | **CLI** (helper của máy) |
| huỷ merge | — | **CLI** `git merge --abort` |
| ghi config | ✗ | không làm |

**Feature tối thiểu** [INFERENCE: chưa chạy cargo]:
`gix = { version = "0.91", default-features = false, features = ["sha1", "status", "revision"] }`
- `status` kéo theo blob-diff, dirwalk, index, attributes, excludes; `revision` cho merge-base / ahead-behind.
- Bỏ `credentials`, `blocking-network-client`, `interrupt` (signal-hook), `worktree-mutation`, `merge`, `blame`.

**Tăng lock** [INFERENCE]: khoảng 45–60 crate `gix-*` + khoảng 10–20 crate phụ (imara-diff, prodash, faster-hex, kstring, unicode-bom, clru, sha1-checked, filetime, home, shell-words, dunce …), tổng ~60–80 package.

**Licence** [INFERENCE]: gix-\* đều MIT OR Apache-2.0; phụ thuộc phụ thuộc nhóm MIT / Apache-2.0 / Zlib / CC0 / Unlicense-OR-MIT, đều có trong `deny.toml [licenses].allow`. Phải chạy `cargo deny check licenses bans` (có test `ac22b_cargo_deny_licenses_and_bans_pass`, `ac23_b_cargo_deny_licenses_and_bans`). Không kéo `aws-lc-rs`, vì không bật transport http.

**Phương án toàn CLI** (`git status --porcelain=v2 -z --branch --untracked-files=all`, `git show :1:/:2:/:3:<p>`):

| Tiêu chí | gix (đọc) | toàn CLI |
|---|---|---|
| Kiểm thử | dựng repo trong test, gọi thẳng; không spawn | parser porcelain v2 test bằng chuỗi; vẫn cần git trong test |
| Tốc độ (mở < 1s) | in-process, không spawn | spawn ~5–10 ms (mac), ~30–50 ms (Windows) mỗi lệnh; vẫn đạt nếu status chạy sau khi mở, không chặn `open_workspace` |
| `.app` PATH | không phụ thuộc PATH | cần PATH đăng nhập (D77) |
| Win/mac | thuần Rust | Git for Windows có trong PATH; macOS `/usr/bin/git` là shim, chưa có CLT thì bật hộp thoại cài |
| Chi phí dep | +60–80 crate | 0 |

AR-133 bắt "ưu tiên gix". Chọn **lai** như bảng trên: CLI là bắt buộc cho push/pull/switch/commit nên phải có sẵn; phần đọc dùng gix vì nhanh, test được và không phụ thuộc PATH. Không viết parser porcelain song song: một nguồn sự thật cho status.

## 3. Đặt code ở đâu (Q2)
Đề xuất crate mới **`crates/git` = `sendrook-git`** (infra, sync, không tokio), phụ thuộc `sendrook-model` (+ `gix`, `thiserror`, `similar`). Chỉ `sendrook-engine` được dùng nó.
- Lý do:
  - cô lập gix (thời gian biên dịch, test kiểu "chỉ sendrook-git phụ thuộc gix", như `ac32_c_boon_is_a_direct_dependency_of_the_engine_and_spec_only`);
  - unit test không cần engine;
  - giống workspace / store (infra có IO).
- Ranh giới:
  - `sendrook-git` mở repo, đọc status / blob / branch bằng gix, **dựng** lệnh CLI (`GitCommand { args, env }`) và **parse** kết quả / stderr thành mã lỗi.
  - **Engine spawn**: tái dùng `transform::SPAWN` (mutex spawn toàn tiến trình), `SharedOptions.command_path` / `command_path_fn` (PATH đăng nhập D77), mẫu `mcp/process.rs::spawn` (tokio `Command`, `kill_on_drop`, `process_group(0)`, `killpg` khi huỷ). Crate dưới không chạm được `SPAWN` của engine, nên không để crate tự spawn.
- Precedent thêm crate (M9A `sendrook-spec`), những chỗ phải sửa:
  1. `Cargo.toml [workspace.dependencies]`: `sendrook-git = { path = "crates/git", version = "0.1.0" }` + `gix`. Members tự nhận qua `crates/*`.
  2. `crates/engine/tests/layering.rs::allowed()`: thêm `("sendrook-git", {model})` và thêm vào tập của engine; test mới "chỉ sendrook-git phụ thuộc gix". Có thể thêm `("sendrook-git","tokio")` vào `FORBIDDEN_IN_PURE` cho chắc.
  3. `crates/engine/tests/acceptance_m1/layering.rs::ac23_a_layering_matrix` (ma trận `expected`); kiểm tra luôn ma trận ở `acceptance_m3/`, `acceptance_m3b/`, `acceptance_m4b/layering.rs`.
  4. `app/src-tauri/tests/acceptance_m2/contract.rs::LATER_RUST_DEPS`: thêm `"gix"`, `"sendrook-git"` (test `new_dependencies_are_only_the_planned_crates_and_npm_packages`; dep mới phải khai `workspace = true`).
  5. `ARCHITECTURE.md` §1 / §2: dòng M10 mô tả `sendrook-git` (cần quyết định user nếu coi là đổi AR).
- Phương án B: module `crates/engine/src/git/` (mở rộng `git.rs`). Ít test phải sửa hơn nhưng gix vào thẳng engine. Không chọn.

## 4. Giải quyết xung đột YAML từng request (Q3)
- **Layout** (workspace.md): 1 request = `*.req.yaml`; folder = thư mục + `_folder.yaml`; `_collection.yaml`; `sendrook.yaml` (manifest + `order`); `environments/*.env.yaml`; `*.example.yaml` + `.example.body`. `order:` liệt kê slug con, nên xung đột hay gặp nhất ngoài request là `order:` của file cha.
- **Loader khi gặp marker** (`Loader::items`):
  - Request đọc bằng `self.read`; lỗi `WorkspaceError::Parse` chỉ bị bỏ qua (`unparsed`) khi `bad_scripts` / `bad_protocol`. Cả hai yêu cầu text là YAML hợp lệ (`from_yaml::<IgnoredAny>` ok). File có `<<<<<<<` không phải YAML hợp lệ [INFERENCE, cần test], nên rơi vào `Err(err) => return Err(err)`: **cả `open` hỏng** với `workspace.parse {path,line,column}`.
  - Tương tự `_folder.yaml`, `_collection.yaml`, manifest, `*.example.yaml` (dùng `?`).
  - Riêng `Loader::environments`: lỗi parse → cảnh báo `workspace.parse`, các env khác vẫn mở.
- **Watcher**: `watch::reload` có `let Ok(opened) = sendrook_workspace::open(root) else { return; }`. Sau một pull có xung đột: không event, model cũ, UI không biết.
- **Đã có**:
  - Xung đột draft↔disk: `ConflictKind {ChangedOnDisk, DeletedOnDisk}`, `ConflictChoice {KeepMine, TakeDisk}`, `RequestConflict {file, base, disk, mine}` (model `tree.rs`), `Drafts::resolve_conflict`, `request_conflict` → lệnh `request_conflict_versions`.
  - UI: `ConflictDialog.svelte` + `conflict-fields.ts` (`changedFields`, `fieldText`: tên field theo khoá file, settings bỏ `_ms`, header theo tên).
  - Artboard `FileConflict.dc.html` = luồng AR-25 (git pull đè tab chưa lưu): Keep My Edits / Use Version on Disk / Compare. Không phải git merge.
- **Artboard Git** (`Git.dc.html`): mục Conflicts theo đường dẫn; nút Use Mine / Use Theirs / Mark Resolved; bảng **field by field**, cột "Mine (branch)" / "Theirs (origin/main)", seg Mine|Theirs mỗi dòng.
- **Mô hình đề xuất (tối thiểu, khớp artboard)**:
  1. `*.req.yaml`: đọc 3 blob stage :1 base / :2 ours / :3 theirs (gix index), parse mỗi blob thành `Request`.
     - Engine trả `GitConflict { path, base, ours, theirs: Option<Request>, kind }`. UI dùng lại `changedFields(ours, theirs)`.
     - Resolve `Fields(map field → Ours|Theirs)`: **engine** dựng Request = ours + các field theirs được chọn (AR-04: không merge ở UI), ghi file bằng writer deterministic của workspace (AR-22/23), rồi `git add`.
     - `Ours` / `Theirs` cả file = `git checkout --ours|--theirs -- p && git add -- p`.
  2. File khác (manifest, `_collection`, `_folder`, env, example, file lạ): chỉ Ours / Theirs cả file, hoặc `Text(String)` = người dùng sửa text rồi Mark Resolved. Engine kiểm tra hết marker và parse được (request: `read_request_file`) trước khi `git add`.
  3. modify/delete (thiếu stage 2 hoặc 3): Keep (`git add`) / Delete (`git rm`). add/add (không có stage 1, 2 ULID khác nhau): Ours / Theirs; "giữ cả hai" để sau.
  4. Hết xung đột → nút Commit (`git commit --no-edit`); Abort = `git merge --abort`.
  - Pull luôn `--no-rebase`: khi rebase, ours/theirs đảo nghĩa, nhãn Mine/Theirs sai.
- **Loader** (phải sửa trong M10):
  - Phát hiện marker (dòng bắt đầu `<<<<<<< `, `=======`, `>>>>>>> `, cả kiểu diff3 `|||||||`). Với request / env / example: nạp **phía ours** (dòng giữa `<<<<<<<` và `|||||||` hoặc `=======`) nếu parse được, kèm cảnh báo mới `workspace.merge_conflict {path}`; file không owned (như `unparsed`), nên `save` không ghi đè.
  - Container / manifest còn marker: `open` trả lỗi `workspace.merge_conflict` (mã ổn định), UI mời mở Git để giải quyết; thao tác git chạy theo `root`, không cần model.
  - Như vậy item vẫn có trên sidebar với dấu Conflict (UC59). Engine từ chối sửa/lưu id đang xung đột: lỗi mới `git.unresolved`.

## 5. Credential, chống treo, kiểm thử (Q4)
- **Env cho mọi lệnh git**:
  - stdin null; `GIT_TERMINAL_PROMPT=0`.
  - `GIT_OPTIONAL_LOCKS=0` (lệnh đọc); `-c color.ui=never`; `-c core.quotepath=off`.
  - Không đặt `LC_ALL` (stderr để người đọc); không phụ thuộc chữ.
- **Unix: `setsid` qua `pre_exec`** (không chỉ `process_group(0)`): ssh mở `/dev/tty` trực tiếp. Từ terminal (dev, test), một tiến trình nền đọc tty bị SIGTTIN, nên **treo**. App mở từ Dock thì không có tty, ssh fail nhanh.
- **Credential** (AR-133): app không lưu gì. HTTPS dùng helper của máy (osxkeychain mặc định với Apple git; GCM trên Windows, cho phép hộp thoại GUI của GCM). SSH dùng ssh-agent. Nhận diện auth fail từ stderr thành `git.auth_failed` + gợi ý.
- **Timeout / huỷ**: fetch / pull / push nhận `CancellationToken` → `killpg` như `mcp/process.rs::Server::signal`.
- **Windows**: thêm `creation_flags(CREATE_NO_WINDOW)` (repo chưa có precedent; MCP spawn cũng thiếu). Git for Windows mặc định `core.autocrlf=true`, trong khi workspace ghi LF (AR-22). Fixture test phải `-c core.autocrlf=false`; cân nhắc `.gitattributes` `*.yaml text eol=lf`.
- **Test không mạng**:
  - Remote = `git init --bare <tmp>/remote.git`, `git remote add origin <đường dẫn>`, clone thứ hai làm "đồng đội" để tạo xung đột thật.
  - Fixture dựng bằng git CLI, theo precedent `git.rs::tests::{git, needs_git}`.
  - Hermetic: `GIT_CONFIG_GLOBAL=<file rỗng>`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_AUTHOR_NAME/EMAIL`, `GIT_COMMITTER_NAME/EMAIL`, `init.defaultBranch=main`.
- **CI** (`.github/workflows/ci.yml`): matrix ubuntu / macos / windows-latest, các runner GitHub có sẵn git (`actions/checkout`). Không cần bước cài. Test `needs_git()` assert, không skip.

## 6. Spawn + PATH đăng nhập (Q5)
- `app/src-tauri/src/shell_path.rs`:
  - `prefetch()` (gọi lúc start), `command_path()` (OnceLock), `login_path` / `path_of` = `$SHELL -ilc 'printf %s "$PATH"'`, dòng cuối, 3 s, kill group.
  - D77 (M7B-CONTEXT): giữ đúng lệnh hợp đồng này, lấy dòng cuối, chờ shell thoát.
- Truyền vào engine: `SharedOptions.command_path: Option<String>` / `command_path_fn: Option<CommandPathFn>` (`app lib.rs`: `command_path_fn: Some(Arc::new(shell_path::command_path))`). Engine giải trong `mcp.rs` (`match (&options.command_path, &options.command_path_fn)` + `spawn_blocking`). Tách thành helper chung `Engine::command_path()` cho cả MCP lẫn git.
- `git::available` / `init_repo` hiện dùng PATH tiến trình: chuyển sang PATH đăng nhập để Homebrew git thắng shim `/usr/bin/git` (shim chưa có CLT bật hộp thoại cài).
- jq worker (`transform.rs`): `SPAWN` mutex, env rỗng, kill khi deadline. Mẫu khóa spawn dùng lại cho git.
- tokio của engine đã bật `process` (`crates/engine/Cargo.toml`); `libc` đã có.

## 7. Kiểu model / settings (Q6)
- Kiểu mới trong `crates/model/src/git.rs`, mỗi kiểu `#[cfg_attr(feature = "specta", derive(specta::Type))]`, Serialize / Deserialize, như `RequestConflict`:
  - `GitStatus { repo_root, workspace_prefix, branch: Option<String>, detached, upstream: Option<String>, ahead, behind, merging: bool, entries: Vec<GitEntry> }`
  - `GitEntry { path, staged: Option<GitChange>, unstaged: Option<GitChange>, conflict: Option<GitConflictKind>, item: Option<Id> }`
  - `GitChange { Added, Modified, Deleted, Renamed{from}, Untracked }`
  - `GitMark { New, Modified, Staged, Conflict }` + `marks: BTreeMap<Id, GitMark>` cho sidebar (folder = gộp con + `_folder.yaml`)
  - `GitBranch { name, remote, current }`, `GitCommitInfo`, `GitConflict`, `GitResolution { Ours, Theirs, Fields(BTreeMap<String, Side>), Text(String), Delete }`
- **Không lưu gì**: không đổi file workspace nên không đổi `CURRENT_FORMAT_VERSION` (vẫn 10); không cần `UserSettings`.
- **Lỗi** (AR-62 / AR-70): `EngineError::Git` với mã `git.not_installed`, `git.not_a_repo`, `git.failed {step, reason}`, `git.auth_failed`, `git.dirty_tree`, `git.unresolved`, `git.cancelled`; cảnh báo `workspace.merge_conflict`. Mỗi mã thêm vào `WARNING_CODES` / `errors.ftl` (en + vi), xem i18n.md; có test `crates/engine/tests/i18n_codes.rs`.

## Bổ sung bản đồ
- **Thêm lệnh git cho UI**:
  1. engine `Engine::git_*` (file work qua `Engine::blocking`, mạng qua tokio process);
  2. `app/src-tauri/src/commands/git.rs` (wrapper ≤ 20 dòng, tên `git_status`, `git_stage`, `git_unstage`, `git_commit`, `git_pull`, `git_push`, `git_fetch`, `git_branches`, `git_switch`, `git_conflict`, `git_resolve`, `git_merge_abort`);
  3. `src/lib.rs` invoke handler;
  4. danh sách lệnh trong `app/src-tauri/build.rs`;
  5. `capabilities/default.json` `allow-git-*`;
  6. `tests/contract.rs` (danh sách lệnh + chữ ký);
  7. bindings sinh lại (AR-60).
- **Làm mới status khi `.git` đổi**: `sendrook_workspace::watch::ignored` hiện **không** bỏ qua `.git/`, nên mỗi thao tác git gây một `open` toàn bộ. Tách batch trong engine `watch.rs` như nhánh `specs/` (`SpecChanged` trên `spec_events`): path dưới `<repo>/.git/` (HEAD, index, refs, MERGE_HEAD) → `GitChanged` trên kênh riêng, không reload. Path workspace vẫn reload rồi refresh status. Workspace nằm trong repo lớn hơn thì `.git` ở ngoài root: gix `discover` từ root, watch thêm git dir (gix 0.91 có `notify::InvalidationPath`, nhưng dùng `notify` sẵn có là đủ).
- **Map path → id cho sidebar**: `FileIndex::path(id)` / `files()`, đổi sang path tương đối repo (`workspace_prefix`). File `unparsed` / xung đột bị gỡ khỏi index: lấy id từ phần ours được nạp (§4) hoặc từ blob stage 2.
- **Sửa loader cho marker**: `Loader::items` (nhánh request), `Loader::environments`, `Loader::examples`, đọc container trong `items`; thêm hàm thuần `conflict_ours(text)` + test round-trip. Watcher: `watch::reload` nên phát lỗi mở (vd `WorkspaceEvent` mang `Diagnostic`) thay vì `return` im lặng.
- **Ghi file đã gộp field**: workspace chỉ có `read_request_file` công khai; cần `write_request_file(path, &Request)` dùng `to_yaml` + `write_atomic` (deterministic, AR-22/23), không đi qua `save` (file đang bị gỡ khỏi `FileIndex`).
- **Bẫy**:
  - Pull khi tab có draft là luồng AR-25 sẵn có (watcher → `merge` → `conflicts`), giữ nguyên.
  - `write` của engine phải từ chối path đang xung đột, nếu không `save` sẽ đè file có marker.
  - Pull phải `--no-rebase` (ours / theirs).
  - Không ghi `.git` bằng tay (AR-133): gix chỉ đọc; mọi thay đổi index / ref đi qua CLI.
  - Mặc định `core.autocrlf=true` trên Windows làm file LF bị coi là đổi.
  - Test CI cần identity git hermetic.
  - `git_available` (`git --version`) trên mac chưa có CLT bật hộp thoại cài: hỏi sau PATH đăng nhập.
- **Verify**: `cargo test -p sendrook-git`, `cargo test -p sendrook-engine --test layering`, `cargo test -p sendrook-engine git::`, `cargo test -p sendrook-app --test contract`, `cargo deny check licenses bans`, `cargo check` với toolchain 1.98.
```
