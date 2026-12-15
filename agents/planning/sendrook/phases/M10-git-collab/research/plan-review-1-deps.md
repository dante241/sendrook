# Plan-review vòng 1 — lens phụ thuộc (M10-git-collab)

Phạm vi: `[depends:]` (thừa/thiếu cạnh), `[file:]` so với việc hợp đồng thật sự phải chạm, độ rộng tầng, T0a/T0b/TZ, `[skill:]`.
Độ rộng tự tính lại từ các cạnh `[depends:]`: `3·5·2·4·2·1·1·1·1`, khớp header. Không có vòng. Cặp song song T2‖T3‖T4‖T10‖T0a, T7‖T9, T12‖T13, T8‖T9 không chung file. Mỗi file `.ftl` có đúng một task sở hữu; locale được nạp bằng glob (`crates/i18n/build.rs` `read_dir`, `app/ui/src/lib/i18n/index.ts` `import.meta.glob`), nên không có danh sách đăng ký dùng chung. `Cargo.toml`/`Cargo.lock`/`crates/*/Cargo.toml` chỉ T1 sửa. `[skill:]` khớp precedent M9B (karpathy-guidelines / impeccable / ui-fidelity, repo không có skill riêng). Phần này không có lỗi.

## Findings

### F1 — T10 thiếu cạnh tới T7 (AC-19.c cần thân engine) [P1]
PLAN T10 `[red: …run_ipc/git_ipc.rs]` nói "Red của T10 = AC-19.a–c … không cần thân engine". Nhưng CONTEXT AC-19.c có thêm "lỗi IPC `git_commit("")` → `{code:"git.empty_message", message}`". Ở khung T1, `Engine::git_commit` chỉ có `todo!()` (PLAN T1: "khung `git/{status,ops,sync,conflict}.rs` … (`todo!()`)"). Phép kiểm trim-rỗng → `git.empty_message` thuộc T7 (Hợp đồng T7). T10 `[depends: T1]` nên test red/verify `git_ipc::` gặp panic và không bao giờ xanh trước khi T7 merge. Lệnh mỏng ≤ 20 dòng (AR-61) không được tự kiểm thay.
Sửa (chọn 1): (a) chuyển mệnh đề lỗi IPC của AC-19.c sang `ipc.rs` của T0a, chạy ở GATE `accept-app`, giống cách đã làm với AC-20.b; (b) khung T1 của `git_commit` làm thật phép kiểm `trim().is_empty()` → `git.empty_message`. KHÔNG nên thêm T7 vào depends của T10, vì làm vậy đẩy cả chuỗi UI T11→T16 lùi 3 tầng.

### F2 — T14 thiếu cạnh tới T0b [P2]
`[verify:]` của T14 chạy `pnpm -C app/ui test:acceptance tests/acceptance/m10`, tức các file do T0b viết. Hợp đồng T0b cũng ghi "Đỏ tới khi T14 merge". Nhưng T14 `[depends: T12,T13]` không có T0b. Nếu worktree của T14 được tạo trước khi T0b merge, filter không khớp file nào: vitest báo "No test files found" và thoát 1, hoặc bộ nghiệm thu UI không được chạy như plan muốn. Precedent M9B T15 có `[depends: T13, T14, T0b]`.
Sửa: T14 `[depends: T12,T13,T0b]`. Không đổi độ rộng, vì T0b ở tầng 0.

### F3 — T6 phải sửa file "chỉ T1" (`crates/engine/src/git.rs`) mà `[file:]` không có [P2]
T6 làm "vòng làm mới gộp (một đang chạy + một chờ, `Weak<Engine>`), gửi … chỉ khi khác bản trước" và "`available` … (cache)". Ba trạng thái này phải nằm trong `GitState`: cờ chạy/chờ, `GitStatus` gửi lần trước, cache `available`. Nhưng T1 chốt `GitState {events, ops, cancels}` trong `git.rs`, và "Sở hữu" ghi `git.rs` chỉ T1. Thêm nữa, `Engine` không được giữ trong `Arc<Self>`: `watch::start(engine: &Engine, …)` (watch.rs:78) chỉ downgrade các trường `Arc` (`engine.session`, `engine.shared`), nên không lấy được `Weak<Engine>` từ `&Engine`. Watcher thread chỉ chạm tới `GitState` được nếu nó là `Arc` trên `Engine` (lib.rs, chỉ T1). `publish` mà T6 định móc vào cũng nằm ở `crates/engine/src/lib.rs:405`, không ở ops.rs.
Sửa: T1 khai `git: Arc<GitState>` có sẵn các trường làm mới/last-sent/available-cache, cùng chữ ký `pub(crate) fn request_refresh(...)` (khung). Hoặc thêm `crates/engine/src/git.rs` (+ `lib.rs` nếu cần) vào `[file:]` của T6 và sửa dòng "Sở hữu".

### F4 — T10 `[file:]` thiếu ba file pin số quyền / tập file capability [P2]
Thêm `allow-git-status`, `allow-git-init`, `allow-window-open-git` vào `default.json` và tạo `capabilities/git.json` sẽ làm đỏ các pin sau. Không file nào nằm trong `[file:]` của T10, và verify của T10 (`--test run_ipc git_ipc::`) không chạy chúng, nên chỉ lộ ra ở TZ `test-workspace`:
- `app/src-tauri/tests/run_ipc/mock_ipc.rs:296` (`perms.len() == 174`), `:310-317` (tập file capability không có `git.json`)
- `app/src-tauri/tests/run_ipc/spec_ipc.rs:279` (174), `:311` (tập file)
- `app/src-tauri/tests/acceptance_m5a/m9b/ipc.rs:158` (174), `:170-180` ("no new capability file")
Sửa: thêm ba file này vào `[file:]` của T10 và vào danh sách pin ở "Kiểm tra phủ".

### F5 — T12 `[file:]` thiếu các pin danh sách lệnh/phím tắt UI [P2]
Thêm `'git-open'` vào `COMMAND_IDS` + `DEFAULTS['git-open']='Ctrl+Shift+KeyG'` làm đỏ:
- `app/ui/src/lib/commands.test.ts:41` `EXPECTED_IDS` (assert ở :285, :291)
- `app/ui/tests/acceptance/m2/palette.test.ts:268-295` `planned` (`COMMAND_IDS` sorted toEqual)
- `app/ui/src/lib/components/shortcuts/cheatsheet.test.ts:40` "lists every command with a default shortcut". Muốn qua phải thêm `'git-open'` vào nhóm trong `app/ui/src/lib/components/shortcuts/CheatSheet.svelte` (danh sách cứng :30-60).
T12 chỉ ghi chung chung "+ test ghim danh sách lệnh/phím có sẵn", không liệt kê file nào. Verify của T12 không chạy các test này, nên chúng chỉ đỏ ở GATE `ui-test`/`ui-acceptance`.
Sửa: thêm `src/lib/commands.test.ts`, `tests/acceptance/m2/palette.test.ts`, `src/lib/components/shortcuts/CheatSheet.svelte` vào `[file:]` của T12 (cân nhắc thêm vào verify).

### F6 — T14 `[file:]` thiếu `app/ui/src/lib/menu-bridge.ts` (+ `menu-bridge.test.ts`) [P3]
"`startGitMenuBridge` chép `startApiDesignMenuBridge`": hàm gốc nằm ở `app/ui/src/lib/menu-bridge.ts:118`, cạnh `APP_COMMANDS` (:75) mà AC-26.a dùng ("lệnh app → `window_run_command`"), và `main.ts:7` import từ đó. Bridge mới thuộc về file này, nhưng file không có trong `[file:]` của T14 nên commit theo `[file:]` sẽ bỏ sót nó.
Sửa: thêm `app/ui/src/lib/menu-bridge.ts`, `app/ui/src/lib/menu-bridge.test.ts` vào T14.

### F7 — T7 ‖ T9 cần chung helper nhưng không ai sở hữu [P3]
Cả T7 (`git_stage/unstage/diff`) lẫn T9 (`git_conflict/resolve`) đều phải: kiểm path tham số (`..`/tuyệt đối/ngoài root → `workspace.path_outside`), `Repo::discover` → `git.not_a_repo`, dựng `Cli` từ `SharedOptions` → `git.not_installed`. Engine hiện không có helper chung (PathOutside đang viết lặp tại chỗ ở examples.rs:45, send.rs:1611/2001). `git.rs` chỉ T1 sở hữu, mà T7 và T9 chạy song song ở hai worktree, nên sẽ viết trùng hoặc T9 sửa `git/ops.rs` của T7 (race). Ở tầng sendrook-git cũng vậy: T2 (`GitRepo.ahead/behind`, `merging.commits`) và T3 (`branches()` ahead/behind) cùng cần phép đếm ahead/behind, còn `repo.rs` chỉ T1.
Sửa: khung T1 thêm `pub(crate) fn rel_path(root, &str)`, `fn open(&self) -> Result<(Repo, Cli), EngineError>` trong `git.rs` và `fn ahead_behind(a, b)` trong `repo.rs` (thân có thể `todo!()`, giao cho task gọi đầu tiên như luật `#[expect]`).

### F8 — Nghiệm thu: T0a không có test độc lập cho AC-01–AC-07 [P2]
PLAN T0a: "mệnh đề AC-01–AC-08 thuộc lib/layering (T1–T5) nên chỉ kiểm lại AC-08.b/AC-09 qua engine". Hệ quả: với AC-03, AC-04, AC-05, AC-06, AC-07 (và AC-01.a–d), test duy nhất là của chính dev (`accept-git-lib`, `accept-model-git` chỉ chạy lại test task). Như vậy trái luật Step 3 "Mỗi mệnh đề (trừ `[manual]`) ≥1 test" do tester viết từ hợp đồng. Hiện chưa có gì ngăn T0a viết các test này: `sendrook-git` và `sendrook-model` là dependency thường của `sendrook-engine`, nên binary `acceptance_m5a` dùng thẳng `sendrook_git::{Repo, Cli}` được. Bước GATE `git-crate-users` đo `-e normal` nên không bị ảnh hưởng. Precedent M9B T0a có phủ AC thư viện (AC-03–AC-05).
Sửa: thêm `crates/engine/tests/acceptance_m5a/m10/git_lib.rs` (AC-03–AC-07) + `model.rs` (AC-01.a–d) vào T0a.

### F9 — Cạnh thừa T17 → T16 kéo dài đường găng [P3]
T17 (docs, `[trivial]`) chỉ cần code đã xong (T8, T9 và cửa sổ/IPC qua T14). Ảnh fidelity của T16 không phải đầu vào của nó. Vì TZ đã chờ T16, cạnh T17→T16 chỉ khiến T17 chạy tuần tự sau phần chụp.
Sửa: T17 `[depends: T8,T9,T14]`. Độ rộng thành `3·5·2·4·2·2·1·1` (T15‖T17 · T16 · TZ).

### F10 — `[file:]` của T1 ghi `ARCHITECTURE.md` (gốc repo không có file này) [P3]
File thật là `agents/planning/sendrook/ARCHITECTURE.md`; precedent M3B/M4 ghi đủ đường dẫn. Với path hiện tại, bản sửa hình §1 + ma trận sẽ không được commit theo `[file:]`. Lỗi này xuất hiện ở cả dòng `[file:]` và mô tả T1.

### Ghi chú độ rộng (không chặn)
- T1 là nút cổ chai tầng 0 và đang gom cả phần không thuộc đóng băng hợp đồng: `git_support.rs` dựng kịch bản G (chỉ T6–T9 cần) và refactor helper PATH trong `mcp.rs` (chỉ cần khi chạy). Tách thành T1b `[depends: T1]` song song với T2–T4 sẽ rút ngắn T1. Cần giữ quy tắc file: `runner/main.rs` vẫn của T1.
- T6 có thể tách thành `git_status`/`git_init` (T7/T9 cần cho test) và vòng làm mới + watcher (AC-09/AC-11), để T7/T9 bắt đầu sớm hơn. Điều kiện: F3 phải được sửa ở T1 (chữ ký `request_refresh` có sẵn).

## Verdict
NEEDS-FIX: F1 (T10 không thể xanh), F2, F3, F4, F5, F8. Các mục F6, F7, F9, F10 sửa rẻ, nên làm cùng lượt.
