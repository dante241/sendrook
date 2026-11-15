# M0-VERIFICATION — Foundation

> Nghiệm thu phase M0 bám AC. Nguồn chân lý: REQUIREMENTS.md (UC1–UC5) + M0-CONTEXT.md (AC-01…AC-14).
> Phase done ⇔ MỌI AC = PASS.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC1 | AC-01 | REQUIREMENTS, AR-20, AR-21, AR-103 | PASS | `cargo test -p sendrook-workspace` (workspace_fs 17/17) · mutation: `workspace/src/lib.rs` GITIGNORE_LINE → FAIL ✓ |
| UC1 | AC-02 | AR-12, AR-13, AR-22, AR-23, AR-24, AR-102 | PASS | model_serde 7/7 (`nested_unknown_keys_survive_round_trip`), proptest 256/256, `hand_added_file_with_case_only_slug_difference_is_renamed`, `rename_chain_keeps_every_request_content` · mutation: save guard `format_version` → FAIL ✓ |
| UC1 | AC-03 | AR-20, AR-21, AR-71 | PASS | workspace_fs + acceptance_extra 3/3 (`ac03_parse_error_reports_path_line_and_column`, `ac03_hand_added_files_append_sorted_by_name`) · mutation: column 0 → FAIL ✓, duplicate-id claim → FAIL ✓ |
| UC2 | AC-04 | REQUIREMENTS, AR-42 | PASS | send_transport 17/17 + `execute::disabled_params_and_headers_are_not_sent` · mutation: auto-header override `http/src/lib.rs` → FAIL ✓ |
| UC3 | AC-05 | REQUIREMENTS, AR-33, AR-41 | PASS | send_transport + send_hardening keep-alive (`keep_alive_content_length_body_completes`, `…_chunked_…`, `…_head_with_content_length_completes`) + acceptance_extra (`ac05_extra_sent_request_is_the_final_hop`) · mutation: chunked branch → FAIL ✓ |
| UC4 | AC-06 | REQUIREMENTS, AR-34, AR-43, AR-101 | PASS | send_transport (timeout 200 ms → `http.timeout` < 1 s, timeout 0, cancel < 500 ms, `http.connect`, `http.dns`) · mutation: cancel arm → FAIL ✓ |
| UC4 | AC-07 | REQUIREMENTS, AR-43, AR-80 | PASS | send_options 18/18 + acceptance_extra (4 test) + `send_hardening::cross_origin_redirect_drops_user_host_header` · mutation: origin compare → FAIL ✓, 303/HEAD → FAIL ✓ |
| UC4 | AC-08 | REQUIREMENTS, AR-43 | PASS | send_options (self-signed → `http.tls`, verify off → 200 + tls > 0, ALPN h2, mTLS có/không cert) · mutation: verify flag → FAIL ✓, ALPN list → FAIL ✓ |
| UC4 | AC-09 | REQUIREMENTS | PASS | send_options (absolute-form, CONNECT, SOCKS5, `http.proxy`) + `ac09_extra_unreachable_socks5_proxy_is_proxy_error` + `absolute_form_target_omits_userinfo` · mutation: absolute-form flag → FAIL ✓, socks branch → FAIL ✓ |
| UC1, UC4 | AC-10 | AR-03, AR-26, AR-30, AR-43, AR-50, AR-53, AR-71 | PASS | execute 19/19 + acceptance_extra 4/4 (collection > workspace, spill 10 MiB, warnings) · mutation: request overlay → FAIL ✓, workspace/collection overlay → FAIL ✓ |
| UC5 | AC-11 | REQUIREMENTS, AR-03 | PASS | cli 9/9 + acceptance_extra 6/6 (file trong workspace, timing, mặc định) + `send_same_id_copy_hits_the_copy_url`, `execute::copy_of_workspace_request_file_sends_the_copy`, `request_file_outside_collections_uses_default_settings`, `request_file_through_symlinked_collection_uses_workspace_settings` · smoke tay: `sendrook send` trong workspace thật + `https://example.com` qua HTTP/2 · mutation: tìm workspace → FAIL ✓, exit code → FAIL ✓ |
| UC1–UC5 | AC-12 | AR-01, AR-02, AR-03, AR-05, AR-71, AR-100, AR-112 | PASS | layering 1/1, `cargo clippy --workspace --all-targets -D warnings` sạch, `cargo deny check licenses bans` ok, `cargo tree -i aws-lc-rs` rỗng · mutation: `http → workspace` → FAIL ✓, tokio trong model → FAIL ✓, `.unwrap()` trong lib → FAIL ✓, bỏ MIT khỏi deny → FAIL ✓ |
| UC2 | AC-13 | REQUIREMENTS | PASS | send_body 10/10 + `ac13_extra_user_content_type_wins_for_xml_and_text` · mutation: content-type xml → FAIL ✓, POST Content-Length 0 → FAIL ✓ |
| UC3 | AC-14 | AR-43, AR-44 | PASS | send_body + send_hardening (body rỗng gzip/br) + send_stream 5/5 + send_stream_cancel 2/2 (body lên đĩa trước khi kết thúc = giới hạn RAM; huỷ lúc giải nén xoá file) · mutation: spill threshold → FAIL ✓, br name → FAIL ✓, bỏ cờ dừng giải nén → FAIL ✓ |

Gate cuối (2026-11-16, HEAD `9de62d2`): `cargo fmt --all --check` ✓ · `cargo clippy --workspace --all-targets -- -D warnings` ✓ · `cargo test --workspace` 145 passed, 0 failed ✓ · `cargo deny check licenses bans` ✓ · không `aws-lc-rs` ✓ · không mã kế hoạch trong `crates/**/*.rs` ✓.

## NEEDS-CONFIRM

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| — | — | — | — | — |

## Review findings (per dimension)

- **security:** vòng 1 — CR/LF injection, Host khác origin, body không giới hạn RAM, file spill không xoá, userinfo gửi proxy/lộ trong lỗi, head không giới hạn → đã sửa (T11, T12, T15); vòng 2 — rò file tạm khi huỷ lúc giải nén → đã sửa (T17). Hoãn M1: chặn đường dẫn body ra ngoài root (đi cùng workspace trust AR-82).
- **correctness:** body rỗng nén, `open_request_file`, test keep-alive, tên file hoa/thường, quyền 0600, engine giữ `file_index`/`read_only` → đã sửa (T11, T13, T14); umask, chuỗi đổi tên, symlink → đã sửa (T18, T19).
- **convention:** field lạ lồng (T10), mã kế hoạch trong comment (T16), mã lỗi có cấu trúc `http.invalid_url`/`http.read_file`/`http.invalid_request` (T11), `Engine::new` trả `Result` (T14), `workspace.serialize` + args `supported` (T13), AGENTS.md Stack (T16). Commit message giữ dạng `M0 - Tn` theo skill feature (user chốt 2026-11-16). Hoãn M1: engine API async cho Tauri (AR-50).
- **cross-model review:** không có model khác nhà cung cấp (`~/.config/ckit/models.toml` roles trống) — chỉ dùng model hiện tại.
- **Follow-up P3 (không chặn, ghi STATE):** hoán đổi tên 2 request (vòng) vẫn có thể mất file nếu save lỗi giữa chừng; vòng dọn nguồn bị chặn để lại bản trùng trên Linux với file tay viết hoa; test N5 chưa ép save lỗi giữa chừng; test umask phụ thuộc umask máy; chưa có test `http.body` cho gzip hỏng; symlink trỏ ra ngoài workspace dùng setting mặc định.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | AC-02, AC-04, AC-05, AC-07, AC-11, AC-14 + 3 lens P2 | T10–T16 | 6 AC PASS; mọi finding P2 đã sửa; re-review: NEEDS-FIX (N1 P2) |
| 2 | N1 (P2) + N2–N6 (P3) | T17–T19 | N1–N6 đã sửa; re-review READY (chỉ còn P3 follow-up, ghi STATE Blockers/Concerns) |

## Kết luận

14/14 AC PASS, 0 NEEDS-CONFIRM. Phase done? **YES** — `phase_gate.py --check verification`: `M0: PASS 14 · FAIL 0 · NEEDS-CONFIRM 0 → DONE`
