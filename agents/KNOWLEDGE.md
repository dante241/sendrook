<!-- 8sync:harness:begin -->
## 🧠 8sync harness

- **Always-on (đọc theo thứ tự; CORE đọc body ngay, SPECIALIST đọc khi task khớp):** codegraph → karpathy → ponytail → assp → impeccable → taste → 8sync-cli → image-routing.
- **Cách tận dụng:** codegraph = explore code (query/callers/callees, không grep) · karpathy + ponytail = YAGNI, làm ít nhất, xoá > thêm · impeccable = design CHUẨN, BẮT BUỘC khi UI/design (đọc body lúc đó) + taste chống slop.
- **Output lớn (>~300 dòng) → tóm tắt phần liên quan**, không dump thô vào context.
- **Sau mỗi thay đổi:** cập nhật `CHANGELOG.md` (Unreleased) + ghi học được vào file này (prefix `validated:` nếu test/build xác nhận, `hypothesis:` nếu chưa).
<!-- 8sync:harness:end -->

# KNOWLEDGE (8sync managed — append-only)

_empty_
- failure: 2026-11-15 engine task T4 "T4: `sendrook-http` transport: `send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>`; DNS hickory (+ `dns_servers` override, D14) → TCP → TLS (tokio-rustls, provider ring qua `builder_with_provider`, rustls-platform-verifier, ALPN h2/http1.1) → **HTTP/1.1 codec tự viết*" blocked (no progress — 3 identical failures). Diagnosis: Orchestrator ran `cargo fmt` on the audited test files after engine_red (formatting-only change; the red output itself was a fmt diff). The red-first guard then refused every verify. Fix: always run `cargo fmt -p <crate>` on test files BEFORE engine_red, never after. Retry: re-run red on the formatted tests with src stashed, then verify. → retry.
- failure: 2026-11-15 engine task T3 "T3: `sendrook-workspace`: `create(dir, name)`, `open(dir) -> Opened { workspace, file_index, read_only, warnings }`, `save(&Workspace, dir, &mut FileIndex)` theo layout ARCHITECTURE §4; tên file ổn định theo id + slug an toàn đa OS (D4); `order:` (D4) + file thiếu/thừa/trùng id; ghi atomic (tempfile cùn" blocked (no progress — 3 identical failures). Diagnosis: Two audited tests were genuinely wrong after red: broken-YAML fixture used an invalid ULID so the parser failed on line 1 before the intended line-3 syntax error; `.err().expect()` tripped clippy::err_expect. Fixed tests (approved), re-run red with src stashed. → retry.
- validated: ckit engine red-first với Rust — chạy `cargo fmt -p <crate>` trên file test TRƯỚC `engine_red`; spec của task phải nhúng public API (tên/kiểu) thì reviewer fairness mới chấp nhận test; test chỉ assert hành vi AC nêu (không label/casing/blank-line không được nêu). Sửa test sau red → block → `engine_unblock retry` → stash src → `engine_red` → khôi phục src → verify. (2026-11-15, M0)
- validated: lint `unwrap_used/expect_used/panic` đặt ở `#![deny]` trong `src/lib.rs` (chỉ target thư viện), KHÔNG ở `[workspace.lints]` — vì `allow-unwrap-in-tests` của clippy không phủ helper ngoài `#[test]` trong integration test. (2026-11-15, M0)
- validated: `phase_gate.py --check plan` (bản hiện tại) đòi: CONTEXT có mục `## Luật trích` chép nguyên văn mọi luật AR-xx mà cột Nguồn của AC trích; task `[red:]` có dòng `Hợp đồng:` nêu API test được bám (chữ ký, mã lỗi, layout file) — thiếu là nguyên nhân reviewer fairness từ chối test ở M0; AC must-test nên có task `[acceptance]` T0 (viết bộ test nghiệm thu) + TZ (chạy). Áp từ M1. (2026-11-16)
