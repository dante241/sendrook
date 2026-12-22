# M12T-test-binaries — brief từ user (2026-12-18)

> Phase kỹ thuật, **không đổi hành vi**. User yêu cầu 2026-12-18 sau khi máy dev (Mac M4 10 nhân, 16 GB) treo mỗi lần agent build sendrook. Làm sau M12C, trước M13. Dùng file này làm đầu vào cho M12T-CONTEXT.md.

## Vấn đề (đo 2026-12-18)

`cargo test -p sendrook-engine --features acceptance --no-run -j 6` khi deps đã có sẵn:

- 109 s real / 567 s user. 82 test target của engine chiếm 354 s trên tổng 626 s thời gian unit (57%).
- Unit chậm nhất: `acceptance_m5a` (test) 54 s, `runner` (test) 31 s, lib engine (test) 15 s, cranelift-codegen 13 s.
- Đỉnh RAM do build chiếm 4.3 GB (6 `rustc` + 2 `ld`). Mỗi `rustc` và mỗi `ld` ~0.8–1 GB. Swap tăng 1.6 → 3.2 GB, load 17.
- Mỗi file `tests/*.rs` và mỗi thư mục `tests/<x>/main.rs` là **một binary riêng, link lại toàn bộ engine + ~960 crate**. Workspace hiện có khoảng 190 binary test: engine 70 file + 24 thư mục, import 26 + 12, http 14 + 3, cli 11 + 11, app/src-tauri 12 + 12, workspace 11 + 4, model 9 + 3, script 7 + 3, auth 6 + 2…
- Mỗi tổ hợp feature (không feature / `acceptance` / `--all-features` / `--release` / clippy `--all-targets`) build lại toàn bộ bộ binary đó. `target/` đã lên 58–90 GB trong 1–2 ngày.

Đã làm ngoài repo (máy dev): `~/.cargo/config.toml` đặt `[build] jobs = 4`. Cách này giảm đỉnh RAM nhưng không giảm tổng khối lượng link.

## Mục tiêu

Gộp test tích hợp của mỗi crate thành **ít binary** theo mẫu `tests/<nhóm>/main.rs` + `mod …;`, ví dụ một binary `it` cho test thường và một binary `acceptance` có `required-features = ["acceptance"]`. Mỗi test giữ nguyên tên đầy đủ ở dạng `module::test`, chỉ thêm tiền tố module.

## Ràng buộc

1. **Không mất test.** Đếm `cargo test --workspace --all-features -- --list` trước và sau. Số test phải bằng nhau, trừ khi có test trùng tên được đổi tên và ghi lại.
2. **Cô lập process.** Trước đây mỗi binary là một process riêng, sau khi gộp các test chạy chung process trên nhiều thread. Phải rà:
   - `env::set_var` / `remove_var`: hiện có 2 file.
   - `static` / `OnceLock` dùng chung trong `tests/common`.
   - Cổng mạng cố định, thư mục làm việc, khoá file.

   Chỗ nào không an toàn khi chạy song song thì tách thành binary riêng, hoặc tuần tự hoá trong code. **Không** dùng `--test-threads=1` cho cả workspace.
3. **Tên `--test` đang được tham chiếu** trong `.omp/rules`, AGENTS.md, CI (`.github/workflows/ci.yml`), gate script và plan các phase: `runner` (312 lần), `acceptance_m5a` (144), `layering` (108), `bindings` (94), `run_ipc` (82), `contract` (64), `i18n_codes` (58), `acceptance_m1` (52)… Cập nhật mọi tham chiếu sang `--test <binary> <module>::` trong cùng phase. `layering` và các test gọi `cargo metadata`/`cargo tree`/`cargo deny` lồng nhau thì giữ nguyên hành vi.
4. `env!("CARGO_BIN_EXE_*")`, fixture theo `CARGO_MANIFEST_DIR`, và probe `target/acceptance-i18n-probe` phải chạy được như cũ.
5. Không đổi code sản phẩm, trừ khi test bắt buộc phải có (phải ghi lý do).

## Acceptance (đo được)

- Số binary test của `sendrook-engine` ≤ 6. Toàn workspace ≤ 30.
- Lặp lại đúng lệnh đo ở trên, cùng điều kiện deps có sẵn và `-j 6`: thời gian real và đỉnh RAM build đều giảm. Ghi số trước/sau vào evidence.
- `cargo test --workspace`, `cargo test --release --workspace --all-features` và `cargo clippy --workspace --all-targets --all-features -- -D warnings` đều xanh. Danh sách test (`--list`) khớp số lượng trước/sau.
- Mọi lệnh `--test …` trong `.omp/rules`, AGENTS.md, CI và gate script chạy được.
