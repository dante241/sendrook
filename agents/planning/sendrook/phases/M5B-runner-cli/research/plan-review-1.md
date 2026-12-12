# M5B plan-review vòng 1 (Step 3.5)

Người soát: reviewer subagent, 2026-12-12. Đầu vào: `M5B-CONTEXT.md`, `M5B-01-PLAN.md`, `research/scout-engine.md`, ROADMAP (dòng 26, 75–76), REQUIREMENTS (UC20/21/48/49 dòng 91–95), ARCHITECTURE (AR-33/72/80/83/131), checklist `feature/references/plan.md` Step 3.5.
`phase_gate.py --check plan` → exit 0 (định dạng ổn). Verdict: **NEEDS-FIX** (3 lỗi P1, 5 lỗi P2, vài P3).

## Đã đối chiếu code (12 anchor, đều khớp trừ chỗ ghi)

| Anchor CONTEXT/scout | Thực tế |
|---|---|
| `Engine::run` pub(crate), có `tab`, `&mut Ran` | `send.rs:233` ✓ |
| `discard` private | `send.rs:966` `async fn discard` ✓ |
| `requests_under` private | `ops.rs:399` ✓ |
| `open_item_path` không nhận gốc workspace | `export_collection.rs:75` ✓ (`container_ids` private ở dòng 219 → T4 nên gọi lại `open_item_path` + map `export.not_an_item` → `run.not_a_target`, không chép) |
| `find_environment_blocking` | `config.rs:740` ✓ |
| `vars.rs scopes()` điền `data: Variables::new()` | `vars.rs:323` ✓; env id không có → `EnvNotFound` (`vars.rs:294-298`) |
| `prelude.js` `iteration: 0` | `prelude.js:206` ✓ |
| `ScriptInfo {request_name, request_id}`, `ScriptVars` không có `data` | `script/src/lib.rs:89-102` ✓ |
| gate/Blocks/ancestry dùng được từ `run.rs` | `trust.rs:102`, `scripts.rs:27/33`, `vars.rs:224`, `drafts.rs:50` đều `pub(crate)` ✓ |
| CLI exit 0/1/130 qua `Failure` trong `main()` | `cli/src/main.rs:126-156` ✓ (mapping chung cho mọi lệnh) |
| CLI `send` không dùng tokio, ctrlc sau khi mở engine | `main.rs:274` `block_on` tự viết, `main.rs:531-535` ✓ |
| Danh sách struct literal `SendContext`/`ScriptInfo`/`ScriptVars` ở `[file:]` T1 | khớp đủ 21 + 5 file (rg) ✓ |
| `SendContext` không có trong `bindings.ts` | 0 lần ✓ |
| Engine đã che `script_logs`/`tests`/`warnings` trả về | `send.rs:474-476` (pre), `send.rs:601-602` `scripts::redact(&mut out, &known)` (post) ✓ — chỉ `sent` là wire thật |

## P1 — phải sửa trước khi code

1. **CLI không chạy được `run_collection` có delay (CONTEXT dòng 223, D21 dòng 303; PLAN T6 dòng 66, T8 dòng 55).** CLI không có tokio, gọi API async bằng `block_on` tự viết (`main.rs:274`) — future bị poll trên thread CLI, ngoài runtime. Engine hiện tránh điều này bằng cách luôn đi qua `self.handle` (`lib.rs:536-545`, `send.rs:498/776`); `send` dùng `execute_blocking` (`send.rs:986`). T8 định dùng `tokio::select!` giữa `sleep` và `cancel.cancelled()` → `tokio::time::sleep` poll ngoài runtime sẽ panic ("no reactor running"). Test engine (`#[tokio::test]`) vẫn xanh, chỉ CLI AC-16.e vỡ — lúc đó ở T6, mà T6 không được sửa `run.rs` (T1→T4→T8). **Sửa:** thêm `Engine::run_collection_blocking(&self, target, options, progress, cancel) -> Result<RunReport, EngineError>` vào Hợp đồng chung › Engine (giống `execute_blocking`: `self.handle.block_on`, trả `BlockingInAsync` nếu đang ở trong runtime); T1 tạo thân tạm, T4 viết thân thật, T6 dùng nó. Thêm vào T8 › Hợp đồng: timer của delay chạy trên `self.handle` và một test gọi `run_collection_blocking` với `delay_ms` từ std thread.
2. **Crate `sendrook-cli` không có `serde_json` (kể cả dev-dep) — test red của T7/T6/T0 không biên dịch được.** `crates/cli/Cargo.toml` chỉ có engine, model, anyhow, clap, ctrlc + dev assert_cmd/predicates/rcgen/rustls/tempfile; engine/model không re-export `serde_json`. AC-19.b/d/e, AC-20.*, AC-15.f đòi parse stdout/file JSON. Không task nào sở hữu `crates/cli/Cargo.toml`; T0 cấm sửa Cargo.toml; `Cargo.lock` chỉ T1. **Sửa:** T1 thêm `serde_json.workspace = true` vào `[dev-dependencies]` của `crates/cli/Cargo.toml` (+ cập nhật `Cargo.lock`), thêm `crates/cli/Cargo.toml` vào `[file:]` T1 và vào danh sách sở hữu ở PLAN dòng 6. (`main.rs` in `Value` qua `Display` nên không cần dep thường.)
3. **D19: `send --format json` để secret thật trong `sent` (CONTEXT D19 dòng 301, AC-20 dòng 67, AC-20.h dòng 196; Hợp đồng `send_report` dòng 226).** Khuyến nghị: **che mặc định**, như report của `run`. Lý do:
   - Trong cùng một tài liệu, engine đã che `script_logs`/`tests`/`warnings` (send.rs:474-476, 601-602) nhưng `sent.headers` lại có giá trị thật → `console.log(token)` ra `***` còn `x-token`/`Authorization`/`Cookie` (`sensitive::HEADERS`) ra nguyên văn. Hai field mâu thuẫn nhau.
   - `send` ở chế độ người đọc hôm nay **không bao giờ in wire** (`main.rs:535-556`: chỉ body + warning + test). `--format json` vì vậy mở ra đường lộ secret mới, đúng loại AR-83 chặn ở history/export.
   - UC49 viết cho "script/AI agent": stdout bị CI log và transcript của agent giữ lại. AR-131 bắt che (AR-83) trước khi gửi cho AI, và AR-72 cấm secret/`Authorization`/`Cookie` trong log. Lý do "giống tab Sent (D92)" không đứng được: GUI là bộ nhớ trên máy, stdout thì không.
   - Cách làm: `send_report(id, &Result<ExecutionResult,_>)` không che được vì `ExecutionResult` không mang `Ran.secrets`. Đổi Hợp đồng thành API của engine tự chạy lần gửi, ví dụ `Engine::send_json_blocking(id, ctx, cancel) -> Result<serde_json::Value, EngineError>`, gọi `self.run(.., None, &mut ran)` rồi che `sent` bằng `console_redact::redact_exchange(Secrets::of(&ran.secrets), …)` giống item của runner. CLI lấy exit từ `cancelled`/`error` và vẫn xoá spill. Thêm AC-20.i (engine, env `Secure`): `sent.headers` `x-token` = `***`, văn bản không chứa `s3cret`. AC-20.h (Staging, `t-plain`) vẫn đúng vì `x-token` không nằm trong `sensitive::HEADERS`. Nếu user vẫn muốn wire thật thì làm cờ opt-in rõ ràng (`--show-secrets`) và ghi Decision. Không để mặc định lộ.
   - Hiện D19 chưa có mệnh đề nào ghim, theo hướng nào cũng vậy (AC-20.h dùng env không secret).

## P2

4. **Thiếu cạnh T4 → T5 (PLAN T4 dòng 51-53).** AC-14.c đòi văn bản `report::run_junit`/`run_json` không chứa `s3cret`. Nếu T5 chưa merge, T4 test trên thân tạm (chuỗi rỗng / `Value` rỗng) thì luôn xanh, còn câu "dùng thân của T5 nếu đã merge, …khi T5 chưa có" làm test của T4 thay đổi theo thời điểm chạy. T5 chỉ cần T1 và cùng tầng với T3, nên thêm `T5` vào `[depends:]` của T4 không làm giảm độ rộng; bỏ câu điều kiện.
5. **Test red của T1 cần tên biến thể không có trong Hợp đồng (CONTEXT Mã lỗi mới dòng 236; PLAN T1 dòng 24).** `run_codes.rs` phải dựng `EngineError::<biến thể>` để gọi `code()`/`args()`, nhưng tên Rust và kiểu field (`line: u32` hay `String`, `column: Option<…>`) chưa có trong hợp đồng. Reviewer của `engine_red` sẽ gắn cờ (checklist: test dùng tên ngoài hợp đồng). **Sửa:** ghi tên + field, ví dụ `RunDataUnsupported {path, extension}`, `RunDataIo {path, message}`, `RunDataInvalid {path, line: u32, column: Option<u32>, message}`, `RunDataEmpty {path}`, `RunFolderNotFound {name}`, `RunRequestNotInTarget {id: Id}`, `RunNotATarget {path}`, `RunIterationsInvalid {value: u32}`.
6. **Key Fluent trong ví dụ AC-21 sai quy ước (CONTEXT dòng 68).** Ví dụ ghi `run-data-invalid`, nhưng quy ước thật chỉ đổi `.`→`-` (`errors.ftl:154` `template-prompt_required`, `:172` `env-not_found`) → phải là `run-data_invalid`. Test viết theo ví dụ sẽ tìm sai key.
7. **UC49 với `run --format json` (CONTEXT dòng 13, 216 `RunItem`).** UC49 ghi rõ "status, header, body, timing, test, mã lỗi", nhưng `RunItem` không có header response, body hay bảng timing (chỉ `elapsed_us`). Điều này đang lệch nguyên văn đặc tả mà không có Decision hay dòng ở Chuyển phase. **Sửa:** thêm `response_headers` (đã che, `redact_exchange` trả sẵn) + `timing: Timing` vào `RunItem`; còn body thì ghi Decision bỏ có lý do (AR-83, kích thước; muốn body thì dùng `send --format json`), hoặc ghi cả phần thiếu thành Decision chờ user xem.
8. **Verify của T6 không chạy test giữ exit 1 của lệnh khác (PLAN T6 dòng 66).** T6 sở hữu cả `crates/cli/src/` và phải map exit riêng cho `run` (0/1/2/130). `main()` hiện map `Failure` chung cho mọi lệnh (`main.rs:126-156`). Nếu đổi chỗ này sang 2 thì vỡ `Some(1)` ở `cli.rs:244,254`, `lang.rs:57`, `auth_net_cli.rs:82`, `acceptance_m1/m3/m3b/m4/m4c`. Hiện chỉ `send_json` (send down → 1) chặn ở T6, import/export chỉ lộ ra ở TZ. **Sửa:** ghi vào T6 › Phạm vi "mapping exit của init/send/import/export không đổi; `run` có mapping riêng"; verify T6 (và T7) chạy `cargo test -p sendrook-cli` (mọi test không gắn feature) thay cho danh sách `--test`.

## P3

9. **Ctrl-C (AC-17.d dòng 170, AC-19.f dòng 187).** Gửi SIGINT "300 ms sau khi khởi động" dễ chập chờn: nếu handler `ctrlc` gắn sau khi dựng engine/mở workspace/unlock (như `send`, `main.rs:534`) mà binary debug khởi động > 300 ms dưới tải song song, SIGINT mặc định giết process → `code() == None`, không phải 130. **Sửa:** T6 gắn handler đầu tiên trong `run()`, trước khi dựng engine; test gửi SIGINT khi server đã ghi nhận `/slow` tới (support đã ghi thời điểm), không theo đồng hồ.
10. **AC-08.g (dòng 128) cho phép "`env.not_found` hoặc `engine.not_found`".** Code trả `env.not_found` (`vars.rs:298`) → ghim một mã. Ghi thêm vào T4 rằng `context.environment` được kiểm trước lần gửi đầu (D14). Nếu không, lỗi bật ra trong `Engine::run` của request đầu và rơi vào nhánh "item + report.error" của D14.
11. **D15 (dòng 297) "cảnh báo `script.*` phase test" quá rộng.** `WARNING_CODES` còn `script.skipped_untrusted`, `script.no_environment`, `script.body_truncated`. Nên ghim outcome `error` chỉ cho `script.error|timeout|memory` của phase test (AC-15.b đã ghim `skipped_untrusted` → passed).
12. **Mệnh đề thiếu so với THEN.** AC-20: "file spill bị xoá sau khi in" và "huỷ → exit 130" của `send --format json` chưa có mệnh đề CLI. AC-19: "report vẫn ghi khi bail" chưa có mệnh đề (chỉ có huỷ, AC-19.f).
13. **Fixture thiếu collection rỗng cho AC-02.h.** Fixture chỉ có Shop/Broken/Slow. Ghi rõ thêm collection `Empty` (có nằm trong `order` không) hoặc dựng trên bản chép, để số 13 request không bị lệch.
14. **T5 (dòng 44): định dạng ngày UTC.** Workspace chưa có crate ngày giờ (không chrono/time/jiff), còn `Cargo.toml` thuộc T1 → ghi vào T5 › Phạm vi "tự tính ngày dân sự từ unix ms, không thêm dependency".
15. **T1 sửa `app/src-tauri/tests/acceptance_m2/contract.rs` (`LATER_RUST_DEPS`) nhưng verify chỉ `--no-run`.** Nên chạy luôn test đó trong verify T1.
16. **README `## CLI` chưa nhắc `run`/`--format json`/`--trust`.** CHANGELOG do ship lo (ship.md), README thì chưa task nào phủ.

## Theo từng điểm của checklist

- **Khớp nguồn:** lệch UC49 ở `run` JSON (#7). D19 làm yếu AR-83 (#3). Còn lại khớp ROADMAP 26/76 (`run_collection(target, RunOptions, progress: mpsc) -> RunReport`, run/trust/format/reporters/0-1-2-130).
- **Phủ UC/AC:** mọi UC có AC; mọi mệnh đề AC-01…AC-21 đều nằm trong `Mệnh đề:` của ≥1 task; AC-22.a/d/e ở TZ. Không có task thừa.
- **Phụ thuộc:** thiếu T4→T5 (#4) và quyền sở hữu `crates/cli/Cargo.toml` (#2). `T6→T5` thừa nhưng vô hại (đã có qua T7). Các file dùng chung còn lại (`main.rs`, `cli.ftl`, `run.rs`, `send.rs`/`vars.rs`, `errors.ftl`, `Cargo.toml`/`Cargo.lock`) đều đi theo một chuỗi. Không có vòng.
- **Độ rộng:** 2·3·2·1·1·1 đã tối đa, vì `run.rs` và `main.rs` buộc phải tuần tự.
- **Hợp đồng:** thiếu tên biến thể `EngineError` (#5) và API blocking (#1); hợp đồng `send_report` cần đổi nếu nhận #3.
- **Mệnh đề:** xem #10, #12, #13. Không có `[manual]`, không UI (D13 hợp lệ).
- **Nghiệm thu:** T0 `[acceptance]` không phụ thuộc gì; TZ phụ thuộc T0–T8 và gánh AC-01…AC-22 ✓.
- **Skill:** mọi task code đều `karpathy-guidelines`; TZ `—` không phải task code ✓.
- **Thiếu task theo ROADMAP:** không thiếu phần hợp đồng nào; chỉ có README (#16).

## Các câu hỏi riêng

- (a) D19 → che mặc định (#3).
- (b) Tách exit code: nhất quán bên trong (send 0/1/130 giữ AC-15.h M5A; run 0/1/2/130; clap của cả hai lệnh vẫn ra 2 như trước). Rủi ro còn lại là ngữ nghĩa: `1` của `send` nghĩa là lỗi, `1` của `run` nghĩa là test fail. Điều này đã có ở D10 chờ user, chấp nhận được. Nên sửa dòng 235 thành "send: như M5A (0/1/130; cờ sai = 2 do clap)". Tài liệu cho agent nên dặn đọc `error`/`tests` trong JSON thay vì exit code.
- (c) Đặt reporter trong engine là đúng. Guard `no_hardcoded.rs` quét cả `write!`/`writeln!` trong `cli/src/**` (bản sao ở `acceptance_m1` cũng vậy), M5C/M6 dùng lại được, và AR-120 vẫn giữ (chỉ token giao thức + message tiếng Anh fallback). CLI chỉ cần `println!("{}", value)`.
- (d) Không test hiện có nào bị vỡ nếu giữ mapping exit của init/send/import/export (không test nào ghim danh sách subcommand hay số lượng `ERROR_CODES`). Cần ghi rõ ràng buộc này trong T6 và mở rộng verify (#8).
- (e) Huỷ/Ctrl-C: chỗ hỏng thật là chạy async ngoài runtime (#1); handler gắn muộn làm AC-17.d chập chờn (#9). Đường token → `Finished{cancelled}` → ghi report → 130 trong plan đã đúng.
