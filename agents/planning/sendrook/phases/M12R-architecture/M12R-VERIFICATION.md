# M12R-VERIFICATION — architecture

> Nghiệm thu phase M12R bám AC. Nguồn chân lý: `M12R-CONTEXT.md` (Goal, AC-01…AC-07, Mệnh đề, Decisions D1–D37) + brief M12R. Phase kỹ thuật: không UC (`— (kỹ thuật)`), không đặc tả ngoài (R12: không COVERAGE).
> Phạm vi code: `b685a00a..913d1d1e` (go: `34be38c8..6aeac4af`; converge round 1: `13a3aa51..913d1d1e`).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| — (kỹ thuật) | AC-01 | brief AC-1, quyết định 1, 2, 7; AR-01, AR-03 | PASS | `layering arch::` 13 pass (`ac01_a…ac01_i`), gate `ac01-doc-at-root`, `ac01-new-rules`, `ac01-rules-text`, `ac01-no-old-links`, `ac01-no-interim-sentence`, `ac01-index-and-ttsr-scopes` pass. mutation: `ARCHITECTURE.md:79` hàng load thêm `sendrook-http` → `ac01_b_crate_table_equals_allowed` FAIL ✓; `allowed()` load thêm http → FAIL ✓; `crates/proto-mqtt/Cargo.toml` thêm `sendrook-storage` → `ac01_e_l3_crates_reach_no_other_l3_engine_or_storage` FAIL ✓. Converge: cạnh thừa `storage → workspace` bỏ (D33, `be80e58d`), `ai → storage` bỏ (`0bb38fb5`/`913d1d1e`), tài liệu §1/seam khớp code (`17bb8e1e`) |
| — (kỹ thuật) | AC-02 | brief AC-2 (D3), quyết định 3, 4 | PASS | `layering m12r::ac02_*` + `acceptance_m5a m12r::ac02_e/f/g` pass. mutation: tạo `crates/engine/src/schedule.rs` → `ac02_a_feature_modules_left_the_engine` FAIL ✓; engine thêm `croner` → `ac02_c_…` FAIL ✓; `pub(crate) struct MemoryStore` trong engine → `ac02_d_…` FAIL ✓; `storage/src/secrets.rs:128` `/globals/`→`/global/` → `ac02_f_injected_memory_store_receives_the_global_secret` FAIL ✓; `storage/src/secrets.rs:27` mã → `secret.backend` → `ac02_g_unavailable_store_fails_with_store_unavailable` FAIL ✓. Converge: app nhận store qua `AppOptions::secret_stores`, test app dùng `memory_stores()` (D35, `6f1e0518`, 425 test app pass) |
| — (kỹ thuật) | AC-03 | brief AC-3, quyết định 6 | PASS | `layering spawns::` + `m12r::ac03_*` pass, gate `clippy` pass. mutation: `crates/git/src/cli.rs:112` thêm `std::process::Command::new("x")` → `ac03_a_command_new_only_in_process` FAIL ✓; bỏ mục tokio ở `clippy.toml:8` → `ac03_b_clippy_bans_command_new` FAIL ✓; `crates/git/src/lib.rs:5` allow không gate → `ac03_c_…` FAIL ✓; app thêm dep `sendrook-process` → `ac03_e_platform_not_the_app_depends_on_process` FAIL ✓. Converge: quét bắt cả `expect(clippy::disallowed_methods)` và attribute nhiều dòng (`0bb38fb5`) |
| — (kỹ thuật) | AC-04 | brief AC-4, quyết định 5 | PASS | `layering statics::` + `acceptance_m5a m12r::ac04_c/d` pass. mutation: `crates/http/src/lib.rs:3` `static X: Mutex<u8>` → `ac04_a_no_mutable_statics_outside_the_allowlist` FAIL ✓; mục allowlist giả → FAIL ✓; `crates/engine/src/undo.rs:199` `fetch_add(0)` → `ac04_c_two_sessions_of_one_shared_engine_get_distinct_undo_ids` FAIL ✓; `crates/model/src/ids.rs:12` `next()` trả `Ulid::nil()` → `ac04_d_monotonic_ids_strictly_increase` FAIL ✓. Converge: bỏ comment không cắt sau chuỗi `"…//"` (`0bb38fb5`) |
| — (kỹ thuật) | AC-05 | brief AC-5, S5 (D32) | PASS | `layering cycles::` pass (`PIN_LARGEST_SCC` = 24, base 26). mutation: `history.rs` gọi `crate::send::percent_encode` → `ac05_a_named_back_edges_are_gone` FAIL ✓ "[(history, send)]"; `session.rs` gọi `crate::paths::default_data_dir` → `ac05_a_session_edges_did_not_grow` FAIL ✓. Giới hạn đã biết: chỉ thấy `crate::<m>` có đường (D36) |
| — (kỹ thuật) | AC-06 | brief AC-6, S6 | PASS | `layering ratchet::` + `m12r::ac06_*` + `acceptance_m5a m12r::` + `m8b::` (148) pass. mutation: thêm `RequestKind::Http` ở `session.rs` → `ac06_g_request_kind_ratchet` FAIL ✓ "10 > pin 9"; `session.rs:1516` registry rỗng trả mã khác → `ac06_f_empty_registry_refuses_mqtt` FAIL ✓; `protocol_api.rs:41` `one_shot_send` gồm Mqtt → `ac06_a_kind_capabilities` + `m8b::skip::ac16_b_…` FAIL ✓; `protocol_api.rs:146` register giữ mục đầu → `ac06_b_…` FAIL ✓; engine thêm dep proto-mqtt → `ac06_d_…` FAIL ✓; platform đăng ký 2 lần → `ac06_e_…` FAIL ✓. Converge: ratchet không đếm comment/chuỗi (`0bb38fb5`) |
| — (kỹ thuật) | AC-07 | brief AC-7, Ràng buộc; AR-60, AR-62, AR-100 | PASS | Cổng `M12R-GATE.steps` 28/28 xanh sau converge: bước 1–19 (gồm fmt, clippy `-D warnings`, `test-workspace` runner 1079/1079, msrv, deny, `i18n_codes`) ở lần chạy chính; bước 20–28 (`test-release` 793s, ui-check/test/acceptance/build, `bindings-unchanged`, `no-phase-codes-in-comments` với regex đã sửa, không binary test/`[[test]]` mới) chạy lại riêng vì lần chính bị hết giờ khi máy chạy nền. Lần chạy đầu `runner mqtt_lifecycle::ac13_i_…` hết `WAIT` 5s một lần khi máy tải nặng; chạy riêng 5/5 và cả `runner` 3×1079 xanh → chập chờn theo tải, không hồi quy. Converge: cổng `no-phase-codes-in-comments` sai regex (bỏ sót `+//! AC-…`) → sửa (D37), 24 comment mã AC trong test thêm ở phase được viết lại (`0bb38fb5`, `913d1d1e`); `i18n_codes` phủ mã lỗi `sendrook-proto-mqtt` (34 pass) |

## Review findings (per dimension) — đã fix / còn lại

- **security** (reviewer, không lỗi chặn): fixed — app test chạm keychain thật (medium) → T36; trần scrypt 24 (≈16 GiB) → 22 (T34, D34); `Engine::workspace_secret` đọc mọi khoá thô → `Engine::ai_api_key` (T39). Còn lại (nit, chấp nhận): `platform/src/secrets/tests.rs` dựng handle keychain OS nhưng không đọc/ghi. Đã kiểm: keychain/age chuyển nguyên văn, env/process-group/`SPAWN_LOCK` giữ, hyper `server` chỉ ở mock/test-support, trust gate + redact không đổi.
- **correctness** (reviewer, không P0/P1): fixed — scrypt (P2) T34; `AiService` một cho app làm preview giữa các window lẫn nhau (P3) → preview gắn engine đã prepare (T39, test `a_preview_belongs_to_the_engine_that_prepared_it`); quét spawns/statics/ratchet có lỗ (P3) → T38; cạnh `storage → workspace` thừa → T35; `i18n_codes` không phủ mã proto-mqtt → T38. Chấp nhận (D36): T10 file age ở session root khi gửi request file ngoài workspace đã nạp; `SharedOptions::new` giữ chữ ký hợp đồng (registry rỗng mặc định, mọi root đặt `protocols::registry()`); bộ quét cycles chỉ thấy `crate::<m>` có đường.
- **convention** (reviewer, không P0/P1): fixed — bảng Seam platform + `rust-engine.md` thiếu ngoại lệ D14 (P2) → T37; cạnh thừa T16 → T35; mã AC trong comment + regex cổng mù (AC-07.j) → T38/D37; §1/sơ đồ/`store` cũ của ARCHITECTURE → T37; `engine.md` hàng assistant + API facade mới → T37; CHANGELOG thiếu mục → T37. Chấp nhận: T15, T19, T22, T24, T26, T33 (D36). AGENTS.md dòng stack cũ từ trước phase (không do phase gây ra).
- **cross-model review:** không có model khác — `~/.config/ckit/models.toml` mọi vai cùng một model (`cloudgo-cc/claude-opus-5-5`); thay bằng 3 lens độc lập + mutation 25/25 KILLED.
- **mutation:** 25 mutation (AC-01…AC-06), 25 FAIL ✓, 0 sống, 0 lỗi biên dịch; mọi file khôi phục (`git diff --quiet`).

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| — | — | — | — | — |

Không AC nào NEEDS-CONFIRM. Quyết định `auto` chờ user đọc (không chặn AC, mặc định đã áp): D3, D5, D9, D14, D17, D18, D25, D32 (plan, USER-REVIEW.md) + D33–D37 (ship) + các lệch go (T10, T15, T19, T22, T24, T26, T27, T30, T33) đã được review chấp nhận ở D36.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | AC-07.j (24 comment mã AC, cổng regex mù); security medium (app keychain), scrypt P2, AI preview P3, `workspace_secret` low; scanner holes P3; storage/ai cạnh thừa; doc drift P2/P3 | T34 `13a3aa51`, T35 `be80e58d`, T36 `6f1e0518`, T37 `17bb8e1e`, T38 `0bb38fb5`, T39 `913d1d1e` | mọi task verify + review PASS; cổng phase chạy lại: 28/28 xanh |

## Kết luận

7/7 AC PASS, 0 NEEDS-CONFIRM, 0 FAIL. Phase done? **YES**. `phase_gate.py --check verification`: `M12R: PASS 7 · FAIL 0 · NEEDS-CONFIRM 0 → DONE`
