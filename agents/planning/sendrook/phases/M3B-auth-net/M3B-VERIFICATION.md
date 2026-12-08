# M3B-VERIFICATION — auth-net

> Nghiệm thu phase M3B bám AC. Nguồn chân lý: REQUIREMENTS.md (UC12, UC13, UC14, UC42, UC43, UC44) + M3B-CONTEXT.md (không có đặc tả ngoài).
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). Còn ≥1 FAIL → phase CHƯA done.
> Vòng 0 (2026-12-08): 3 reviewer read-only (security/correctness/convention) + 3 tester ở worktree riêng (`ship/m3b-{a,b,c}`, mutation từng AC) trên `e5193df..8f7846c`. Test bổ sung đã cherry-pick: `2e3a763` (AC-21.c), `cd7a6da` (AC-04.e UI, AC-16.b). Cross-model review: không có model khác (`~/.config/ckit/models.toml` không gán model nhà cung cấp khác).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| UC12 | AC-01 | REQUIREMENTS, AR-12, AR-22, AR-24, AR-80, AR-102 | PASS | acceptance_m3b `ac01_a..f`, workspace `secrets_auth` 14, `roundtrip_prop`. mutation: `workspace/src/lib.rs:350` bỏ `uses_secrets` → `ac01_c` FAIL ✓; `:1268` `on_disk` không xoá giá trị → `ac01_f` FAIL ✓ |
| UC12 | AC-02 | REQUIREMENTS, AR-80, AR-30 | NEEDS-CONFIRM | 02.a–h PASS: `ac02_a..h`. mutation: `engine/src/secrets.rs:347` key `globals`→`global` → `ac02_b` FAIL ✓; `:376` bỏ `&& v.secret` → `ac02_c` FAIL ✓. 02.i keychain OS thật = [manual] |
| UC12 | AC-03 | REQUIREMENTS, AR-80, AR-32 | PASS | `ac03_a..f` (mutation `vars.rs:364`, `secrets.rs:125` → FAIL ✓). Vòng 1 T29 (0b95981): `secret_store` mode `os` không passphrase → chỉ keychain, không có → `UnavailableStore`; `ac03_os_mode_without_keychain_or_passphrase_reads_unavailable_not_locked` (FAIL trước sửa: `Locked`); e2e `ac03_e_os_store_without_keychain_or_passphrase_behaves_like_none` chỉ chạy trên Linux CI |
| UC12 | AC-04 | REQUIREMENTS, AR-33, AR-72, AR-83, AR-62 | PASS | `ac04_a..g`, `secrets_send`; UI `masking.test.ts` (cd7a6da). mutation: `console_redact.rs:64` → `ac04_a`/`ac04_f` FAIL ✓; `SentPanel.svelte` che giá trị → `ac04_e_sent_tab_shows_secret_value_sent` FAIL ✓ |
| UC12 | AC-05 | REQUIREMENTS, AR-04, AR-60, AR-122, AR-127 | NEEDS-CONFIRM | 05.a–f,h PASS: `secrets.test.ts` 15/15, `leaks.test.ts ac05_h_*`; 8 mutation đều FAIL ✓ (KvTable, `secret_set` 2 lần, mask, unlock Cancel, `!unlocked`…). 05.g phần nhìn = [manual] |
| UC13 | AC-06 | REQUIREMENTS, AR-11, AR-12, AR-13, AR-22, AR-24, AR-102 | PASS | `ac06a_*..ac06_f_*`, proptest `roundtrip_prop`. mutation: `workspace/src/lib.rs:350` bỏ `uses_auth` → `ac06_d` FAIL ✓ |
| UC13 | AC-07 | REQUIREMENTS, AR-11, AR-30, AR-33, AR-42, AR-72 | PASS | Kế thừa: mutation `auth.rs` `!is_inherit()` → 7 test FAIL ✓. Vòng 1 T25 (d8c6211): `ac07_f_console_masks_sigv4_query_session_token_and_signature` (token `sess/tok+en=`), `ac07_f_console_masks_encoded_api_key_under_a_custom_query_name` (`k/e+y=1`) — đảo `Secrets::hides` + `sensitive::QUERY` → FAIL ✓ |
| UC13 | AC-08 | REQUIREMENTS, AR-33, AR-34, AR-101 | PASS | `wire_auth ac08_a..f`, vector auth-int tính lại độc lập (hashlib). mutation: `http/src/lib.rs:343` `retries == 2` → `ac08_c` FAIL ✓ |
| UC13 | AC-09 | REQUIREMENTS, AR-30, AR-33, AR-34, AR-72, AR-80, AR-101 | NEEDS-CONFIRM | 09.a–m PASS: engine `oauth2` 28, auth `oauth2` 14 (mutation `REFRESH_MARGIN 0s` → FAIL ✓). Vòng 1 T26 (ba1ae5d): `oauth2::entropy` → `SystemRandom` (tĩnh; `ac09_g_system_entropy_state_and_verifier_unpredictable`), `ac09_e_invalid_grant_auth_code_drops_stored_token`, `ac09_k_preview_masks_stored_token_of_the_active_environment_only`, `ac09_g_callback_page_in_user_language` (FAIL trước sửa). 09.n trình duyệt OAuth thật = [manual] |
| UC13, UC43 | AC-10 | REQUIREMENTS, AR-04, AR-11, AR-60, AR-122, AR-127 | NEEDS-CONFIRM | 10.a–f PASS: `auth.test.ts` (6 mutation FAIL ✓). Vòng 1 T30 (374fe1e) `ac10_e_inherited_oauth2_authorizes_container_owner`, `ac10_e_container_dialog_oauth2_authorizes_container`; T31 (506fea7) `ac10_non_http_sign_in_link_is_invalid_link` (file:/smb:/custom → `app.invalid_link`); vòng 2 T34 (ad80984) `ac10_e_container_dialog_unsaved_oauth2_asks_to_save_first`, `ac10_e_container_dialog_edited_oauth2_panel_after_save` (FAIL trước sửa 2/22). 10.g phần nhìn = [manual] |
| UC12–UC43 | AC-11 | REQUIREMENTS, AR-04, AR-30, AR-32 | PASS | CLI `auth_net_cli` 19, acceptance 19. mutation: `cli/src/main.rs:315` không ghi jar → `ac11_c` FAIL ✓; `proxy.rs:115` → `ac11_d` FAIL ✓. (Đường secret mặc định: xem AC-03) |
| UC43, UC13 | AC-12 | REQUIREMENTS, AR-01, AR-02 | PASS | RFC 7616/2617, SigV4 suite, RFC 7515 A.1–A.3, RFC 5849 §1.2, RFC 7636 App. B; auth 58. mutation: `auth/src/pkce.rs:20` SHA384 → `ac12_g` FAIL ✓ |
| UC43 | AC-13 | REQUIREMENTS, AR-30, AR-33, AR-86, AR-101 | PASS | `wire_auth ac13_a/b`, engine `ac13_c..f`. mutation: `http/src/lib.rs:291` body hash rỗng → 3 test FAIL ✓; `SLOW_DOWN_STEP 0s` → `ac13_e` FAIL ✓ |
| UC14 | AC-14 | REQUIREMENTS, AR-30, AR-33, AR-72 | PASS | `ac14_a..f`, `cookie_jar` 12. mutation: `cookies.rs:63` bỏ lọc Secure → `ac14_c` FAIL ✓; `http/src/lib.rs:416` → `ac14_a..e` FAIL ✓ |
| UC14 | AC-15 | REQUIREMENTS, AR-61, AR-62, AR-72, AR-83 | PASS | `ac15_a..g`, app `cookies_ipc` 4. mutation: `engine/src/cookies.rs:231` CAS, `:141` 0644, `:82` revision → FAIL ✓ |
| UC14 | AC-16 | REQUIREMENTS, AR-04, AR-122, AR-127 | NEEDS-CONFIRM | 16.a–c PASS: `cookies.test.ts` 12/12 (+`ac16_b_clear_cancel_clears_nothing`, cd7a6da); 7 mutation FAIL ✓. 16.d phần nhìn = [manual] |
| UC42 | AC-17 | REQUIREMENTS, AR-40, AR-43, AR-72, AR-101 | NEEDS-CONFIRM | 17.a–h,j PASS: http `proxy` 35, engine `network`. mutation: `proxy.rs:151` → `ac17_b_*` FAIL ✓. 17.i proxy hệ thống thật = [manual] |
| UC42 | AC-18 | REQUIREMENTS, AR-43, AR-86, AR-101 | PASS | mutation `host_matches` → `ac18_c/d` FAIL ✓. Vòng 1 T27 (a8e30b4, `send_one`: `check_files` + `check_cert` trước `apply_auth`, `owner_config` gọi `check_cert`): `ac18_f_tree_cert_outside_root_never_reaches_the_token_endpoint` (0 request token qua `send` và `oauth2_authorize`), `ar86_jwt_key_path_outside_root_is_reported_as_written`; vòng 2 T33 (5f779e9) giữ 1 entry console Failed `workspace.path_outside` (hồi quy M2 AC-18.a/c): `body_file_outside_root_leaves_one_failed_console_entry` (bỏ `console.finish` → FAIL ✓) |
| UC42 | AC-19 | REQUIREMENTS, AR-04, AR-122, AR-126, AR-127 | NEEDS-CONFIRM | 19.a,b + phần tự động 19.c PASS: `network.test.ts`, 4 mutation FAIL ✓; vòng 1 T30 `ac19_a_proxy_password_only_for_user_without_password` (CV-5). 19.c bố cục = [manual] |
| UC44 | AC-20 | REQUIREMENTS, AR-04, AR-72 | PASS | `ac20_a..f`, `leaks` 13. mutation: `leaks.rs:20` MIN_CHARS 3 → `ac20_b` FAIL ✓; `vars.rs:649` → `ac20_c` FAIL ✓ |
| UC44, UC12 | AC-21 | REQUIREMENTS, AR-04, AR-80, AR-122 | NEEDS-CONFIRM | 21.a–e PASS: `ac21_a..d` + `ac21_c_stale_revision_keeps_value_of_existing_secret_row` (2e3a763, bắt mutation `leaks.rs:398` trước đó sống); UI `leaks.test.ts` 16/16, 6 mutation FAIL ✓. 21.f "nhìn nhất quán" = [manual] |
| ALL | AC-22 | AR-01..05, AR-60..62, AR-84, AR-100, AR-120, AR-123 | PASS | Cổng cuối TZ3 (sau `5f779e9`) 11/11 xanh: acceptance_m3b auth/engine/cli/app + UI m3b, `cargo fmt --check`, clippy `-D warnings`, `cargo test --workspace`, `cargo deny check licenses bans`, `pnpm check` + unit. Layering: mutation cli→auth → `crate_dependencies_follow_layering` FAIL ✓. Vòng 1 T28 (84db6ea) `auth_errors_render_their_detail_from_the_http_and_engine_paths`, `plaintext_warning_names_each_kind_in_words_in_en_and_vi`; T26 callback i18n; T32 (816577f) comment không còn mã id |

## Review findings (per dimension) — đã fix / còn lại

**security** — SEC-1 P1 (AC-07) SigV4 query lộ token; SEC-2 P1 (AC-09) fastrand cho state/PKCE; SEC-3 P2 (AC-10) opener không kiểm scheme; SEC-4 P2 (AC-18) token request bỏ qua AR-86; SEC-5 P2 (AC-07) API key encode lộ; SEC-6 P3 lỗi `key_path` JWT mang giá trị đã nội suy; SEC-7 P3 `--cookie-jar` CLI ghi quyền umask; SEC-8 P3 nonce OAuth1 fastrand.

**correctness** — F1 P1 (AC-10) OAuth2 kế thừa không có panel lấy token; F2 P2 (AC-03) CLI mặc định không keychain → `secret.locked`; F3 = SEC-2; F4 P3 `invalid_grant` không xoá store; F5 = SEC-4; F6 P3 (09.k) `has_cached_token`; F7 P3 tên entry console "OAuth 2.0 token" cứng; T1 P3 test Digest server dùng chung `respond` (đã bù bằng vector độc lập — không sửa).

**convention** — CV-1 P2 `{$reason}`; CV-2 P2 callback page không i18n; CV-3 P3 `$kind` id thô + bản vi sai nghĩa; CV-4 P3 19 comment production mang mã phase/D/UC/AR; CV-5 P3 UI tự suy host mật khẩu proxy.

**Trạng thái:** đã fix vòng 1 + re-review RESOLVED: SEC-1..8, F1–F6, CV-1..5 (19/19). Re-review vòng 1 → N1 (P3, hồi quy M2 AC-18.a/c: mất entry console khi `workspace.path_outside`) fix T33; N2 (P3, AC-10.e: panel OAuth2 cho auth container chưa lưu) fix T34. Còn mở (P3, không chặn AC): F7, T1, SEC-8 chưa có test riêng.
**Cross-model review:** không có model khác nhà cung cấp (`~/.config/ckit/models.toml` không gán) — không chạy.
**Nợ đã biết (không vi phạm AC, reviewer đã đối chiếu):** OAuth1 `include_body_hash` chỉ round-trip YAML, chưa ký; PKCS#12 ở cert mặc định không có passphrase trong store; age scrypt ~1 s/lần lưu (giữ khoá phiên); store mặc định = map static theo root (`secrets.rs`); CLI `file` mode tự tìm root; `oauth2_token_clear` xoá mọi env của owner; `post_form` chờ ≤1 ms cho entry console khác ms; `NetworkCache` rebuild theo `vars_revision` (tải lại PAC khi sửa biến); `AuthEditor` prop `context` ngoài hợp đồng.
**Quyết định auto trong go (reviewer đối chiếu, giữ):** AC-13.d `oauth_version` tuỳ chọn (RFC 5849 §3.1); CookieJar gửi `Secure` chỉ qua https kể cả loopback; cookie trên host IP: `Domain` = host → host-only, khác → bỏ; tên lệnh `auth_oauth2_*` thắng M1 AC-24.b; `oauth2_authorize` hỗ trợ client_credentials/password (trực tiếp, huỷ được, single-flight).

## NEEDS-CONFIRM

| AC | Chặn bởi | Ai xác nhận | Khi/ở đâu | Bằng chứng đã có |
|----|----------|-------------|-----------|------------------|
| AC-02.i | keychain OS thật (macOS Keychain/libsecret) | user | bản release, lưu 1 secret rồi mở Keychain Access | 02.a–h PASS với store tiêm |
| AC-05.g | nhìn light/dark, chữ vi dài trong dialog unlock | user | app release | 05.a–f,h PASS |
| AC-09.n | đăng nhập trình duyệt OAuth thật | user | provider thật (vd GitHub OAuth app) | 09.a–m PASS với provider giả |
| AC-10.g | nhìn tab Auth + panel OAuth2 | user | app release | 10.a–f PASS |
| AC-16.d | nhìn dialog Cookies | user | app release | 16.a–c PASS |
| AC-17.i | proxy hệ thống thật | user | macOS System Settings → Proxies | 17.a–h,j PASS |
| AC-19.c | bố cục Settings → Network | user | app release | 19.a,b PASS |
| AC-21.f | highlight leak nhìn nhất quán | user | app release | 21.e + contrast test PASS |

## Converge rounds

**Vòng 1 (2026-12-08, `374fe1e..816577f`)** — T25 console che query đã percent-encode (SEC-1/5) · T26 entropy `SystemRandom` cho state/PKCE/nonce, `invalid_grant` xoá store, preview token đúng env + đọc store ngoài khoá, trang callback i18n (SEC-2/8, F3/4/6, CV-2) · T27 kiểm root cert cây trước token request + `owner_config`, lỗi JWT `key_path` dạng template (SEC-4/6, F5) · T28 `AuthError::args` chung, Fluent select `$kind` (CV-1/3) · T29 CLI `os` không keychain/passphrase → `vars.secret_unavailable` + exit 0, `--cookie-jar` 0600 (F2, SEC-7) · T30 `OAuth2Panel` cho auth kế thừa/container, ô mật khẩu proxy khớp `user_only_host` (F1, CV-5) · T31 opener chỉ http/https (SEC-3) · T32 bỏ mã id khỏi comment (CV-4). Mỗi task có test FAIL trước sửa / PASS sau (dev đảo code xác nhận, trừ `ac09_g_system_entropy_*` — không phân biệt được fastrand, bằng chứng tĩnh `oauth2.rs` `entropy` → `SystemRandom`). TZ2: 11/11 lệnh xanh (acceptance auth/engine/cli/app + UI m3b, fmt, clippy `-D warnings`, `cargo test --workspace`, deny, UI check + unit). Re-review: 19/19 finding RESOLVED; 2 P3 mới → vòng 2: N1 hồi quy M2 AC-18 (`workspace.path_outside` trước `console.begin` → mất entry console), N2 `ItemConfigDialog` hiện panel OAuth2 cho auth chưa lưu.
Quyết định vòng 1 (auto): `warm_preview` đọc token OAuth2 từ store (chỉ-đọc, ngoài khoá, lỗi bỏ qua) để `export_curl` có `Bearer ***` sau khởi động lại (AC-09.k "đã có token cache"); AC-04 "không đọc store" áp cho biến secret — `ac04_d` vẫn đếm 0 lần đọc. Để mở (P3, không sinh task): F7 tên entry console "OAuth 2.0 token" cứng; T1 test Digest server dùng chung `respond` (có vector độc lập bù); SEC-8 nonce OAuth1 chưa có test riêng (dùng chung `oauth2::entropy`).

**Vòng 2 (2026-12-08, `ad80984..5f779e9`)** — T33 `send_one` ghi 1 entry console Failed khi `check_files`/`check_cert` lỗi (vẫn trước `apply_auth`, không có giá trị auth/secret trong entry); T34 `ItemConfigDialog` giữ `savedAuth`, panel OAuth2 chỉ khi auth đã lưu là OAuth2 và chưa sửa, ngược lại gợi ý `config-auth-oauth2-save-first`. Test FAIL trước sửa (dev đảo code). TZ3: 11/11 lệnh xanh. AC hồi quy M2 AC-18: `cargo test -p sendrook-engine --test console` xanh.

## Kết luận: sau converge 2 vòng — 14 PASS · 8 NEEDS-CONFIRM ([manual]: AC-02.i, 05.g, 09.n, 10.g, 16.d, 17.i, 19.c, 21.f) · 0 FAIL. Phase done? YES-có-điều-kiện — user chấp nhận đóng 2026-12-08, mục [manual] xác nhận sau. phase_gate `--check all`: `M3B: PASS 14 · FAIL 0 · NEEDS-CONFIRM 8 → CONDITIONAL`.
