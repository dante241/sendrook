# M11B-VERIFICATION — wasm-plugins

> Nghiệm thu bám AC. Nguồn chân lý: REQUIREMENTS.md (UC56, UC60) + M11B-CONTEXT.md (AC-01…AC-38, D1–D17, 4 NEEDS-CONFIRM dự kiến) + USER-REVIEW.md mục "M11B (plan)". Không có đặc tả ngoài.
> Môi trường: `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_BUILD_DIR=$PWD/target/build-dir`. Ký hiệu lệnh: `EA` = `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m11b::<mod>` (109 pass); `RT` = `cargo test -p sendrook-engine --features fixture --test runner plugins_<mod>::` (91 pass); `PL` = `cargo test -p sendrook-plugin --lib <mod>::` (manifest 23, module 21, runtime 18, grants 13, examples_tests 3); `ML` = `cargo test -p sendrook-model --all-features --lib plugin::` (13); `IC` = `cargo test -p sendrook-engine --test i18n_codes m11b::` (5); `LY` = `cargo test -p sendrook-engine --test layering m11b::` (9); `SA` = `cargo test -p sendrook-workspace --test secrets_auth plugin_auth::` (8); `TF` = `cargo test -p sendrook-template --test template functions::` (5); `CA` = `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m11b::` (3); `AI` = `cargo test -p sendrook-app --test run_ipc plugins_ipc::` (11); `AA` = `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m11b::` (6); `UA` = `pnpm -C app/ui test:acceptance tests/acceptance/m11b/<file>` (m11b + m11a/themes + m11a/window: 7 file, 94/94). Đường dẫn mutation tính từ `crates/` nếu không ghi khác; mỗi mutation khôi phục bằng `git checkout -- <file>`, `git diff --quiet` sạch sau mỗi lần.
> GATE `M11B-GATE.steps` 40/40 xanh ở `ffe4ef13` (TZ). Ma trận test + mutation chạy ở HEAD `ffe4ef13` (ShipTestEngine, ShipTestUI).
> GATE sau converge (vòng 1+2, HEAD 315eb672): `M11B-GATE.steps` 40/40 xanh (2026-12-16)

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC56, UC60 | AC-01 | AR-12, AR-13, AR-60 | PASS | `ML` + `EA model::`; mutation `model/src/plugin.rs:23` `PluginAuth.extra` flatten→default → KILLED (ac01_a); `model/src/user.rs:68` bỏ `skip_serializing_if` của `plugins` → KILLED (ac01_c) |
| UC56 | AC-02 | AR-62, AR-120, AR-121, AR-122, AR-123 | PASS | `IC` + `EA codes::`; mutation `engine/src/error.rs:1167` mã `plugin.timeout`→`plugin.time_out` → KILLED; `error.rs:1251` bỏ arg `ms` → KILLED; `locales/vi/errors.ftl:511` vi = en → KILLED (ac02_c) |
| UC56 | AC-03 | AR-01, AR-02, AR-03, AR-05, AR-130 | NEEDS-CONFIRM | Phần code PASS: `LY` + GATE `wasmtime-only-in-plugin`, `plugin-crate-users`, `plugin-no-tokio`, `plugin-no-wasi`, `deny`; mutation `plugin/Cargo.toml` thêm `tokio` → KILLED (ac03_c/d); `cli/Cargo.toml` thêm `sendrook-plugin` → KILLED (ac03_a). Chờ user: NEEDS-CONFIRM 1 (Cranelift JIT, entitlement ký M13) + NEEDS-CONFIRM 2 (chữ AR-130 "không WASI") |
| UC56 | AC-04 | AR-12, AR-71 | PASS | `PL manifest::` + `EA`; mutation `plugin/src/manifest.rs:29` tắt kiểm `abi` → KILLED (ac04_b/c); `plugin/src/grants.rs:35` `i < fixed_tail`→`<=` → KILLED; AR-71 lint crate thêm ở T24 |
| UC56 | AC-05 | AR-130, AR-84 | PASS | `PL module::` + `EA`; mutation `plugin/src/module.rs:37` kiểm chữ ký import → `signature.is_none()` → KILLED (ac05_c); `module.rs:48` bỏ `sr_auth` khỏi export bắt buộc → KILLED (ac05_d) |
| UC56 | AC-06 | AR-22, AR-23, AR-86 | PASS | `RT store` + `EA store::`; mutation `engine/src/plugins/store.rs:111` tắt kiểm `plugin.exists` → KILLED (ac06_d); `store.rs:232` + `store.rs:315` cùng tắt kiểm symlink → KILLED (ac06_e, ac07_c). Riêng `store.rs:232` sống vì `open_regular` O_NOFOLLOW (`store.rs:315`) vẫn trả `path_unsafe` (lớp phòng thủ trùng, không phải lỗ test) |
| UC56 | AC-07 | AR-86 | PASS | `RT store` + `EA`; mutation `store.rs:238` bỏ qua `plugin.json` của thư mục → KILLED (ac07_a/b/c); `store.rs:315` tắt ELOOP → `path_unsafe` → KILLED (ac07_c) |
| UC56 | AC-08 | AR-23 | NEEDS-CONFIRM | Phần code PASS: `RT store` + `EA`; mutation `store.rs:209` widens bỏ `new_host` → KILLED (ac08_b); `engine/src/plugins.rs:175` tắt kiểm sha đổi → KILLED (ac08_c); `store.rs:117` thay hẹp hơn giữ grants cũ → KILLED (ac08_a); T23 thêm re-hash `plugin.wasm` khi gọi (`RT store`). Chờ user: NEEDS-CONFIRM 3 (cập nhật không mở rộng quyền giữ duyệt) |
| UC56 | AC-09 | AR-130 | PASS | `RT lifecycle` + `EA store::`; mutation `engine/src/plugins/lifecycle.rs:60` `(New,true)`→`(Disabled,true)` → KILLED (ac09_c/e); `lifecycle.rs:45` approve không giao `within` → KILLED (ac09_b); T23: Don't Enable → `disabled`, bật lại chạy với grants rỗng (`RT lifecycle`) |
| UC56, UC60 | AC-10 | AR-23 | PASS | `RT lifecycle` + `EA`; mutation `lifecycle.rs:129` bỏ `color_theme = None` khi remove → KILLED (ac10_b) |
| UC56 | AC-11 | AR-03 | PASS | `RT store` + `EA`; mutation `store.rs:107` no-store → `unwrap_or_default()` → KILLED (ac11_b); `plugin/src/lib.rs:47` `timeout_ms` 5000→5001 → KILLED (ac11_a) |
| UC56 | AC-12 | AR-130, AR-71 | PASS | `PL runtime::` + `RT call` + `EA`; mutation `plugin/src/runtime.rs:446` `object.get("error")`→`"error_"` → KILLED (ac12_b/c/d) |
| UC56 | AC-13 | AR-51, AR-130 | PASS | `PL runtime::` + `RT call`/`host` + `EA`; mutation `runtime.rs:186` tính cả thời gian chờ host → KILLED (ac13_b); `runtime.rs:199` `ms` +1 → KILLED (ac13_a) |
| UC56 | AC-14 | AR-51 | PASS | `PL runtime::` + `RT call` + `EA`; mutation `runtime.rs:202` tắt nhánh `memory_exceeded` → KILLED (3 test crate + ac14_a runner) |
| UC56 | AC-15 | AR-34 | PASS | `PL runtime::` + `RT call` + `EA`; mutation `runtime.rs:182` tắt kiểm `cancelled()` → KILLED (ac15_a/b) |
| UC56 | AC-16 | AR-130 | PASS | `PL grants::` + `EA`; mutation `plugin/src/grants.rs:49` `*` khớp 0 nhãn → KILLED (ac16_a/b); `grants.rs:11` bỏ kiểm scheme http/https → KILLED (ac16_d); T24: IP chỉ khớp glob chính xác (`grants/tests.rs`) |
| UC56 | AC-17 | AR-30, AR-81, AR-130 | PASS | `RT host` + `EA host::`; mutation `engine/src/plugins/net.rs:80` bỏ `!ctx.grants.network` → KILLED (ac17_b); `net.rs:230` `follow_redirects = true` → KILLED (ac17_d) |
| UC56 | AC-18 | AR-130, AR-83 | PASS | `RT host` + `EA`; mutation `plugins/vars.rs:71` `var_set` bỏ grant variables → KILLED (ac18_d); `vars.rs:33` `var_get` bỏ grant secrets → KILLED (ac18_e) |
| UC56 | AC-19 | AR-83, AR-72 | PASS | `RT host` + `EA`; mutation `vars.rs:41` giá trị `var_get` không vào danh sách che → KILLED (ac19_a); T22 che cả console entry request riêng của plugin (`RT host`) |
| UC56 | AC-20 | AR-72 | PASS | `RT call`/`host` + `EA`; mutation `call.rs:85` + `plugins.rs:363` cùng bỏ cắt 500 dòng → KILLED (ac20_b); `plugins.rs:370` bỏ cắt 4096 byte → KILLED; `call.rs:174` bỏ che trước khi cắt → KILLED (ac20_d). Từng chỗ cắt 500 dòng riêng lẻ sống (hai lớp trùng). T22: che bằng secret của lần gửi trước khi cắt (`RT call`) |
| UC56 | AC-21 | AR-22, AR-110, AR-13 | PASS | `SA` + `EA auth::`; mutation `workspace/src/lib.rs:485` đảo `uses_plugin_auth` → KILLED (ac21_d) |
| UC56 | AC-22 | AR-30, AR-83, AR-04 | NEEDS-CONFIRM | Phần code PASS: `RT call` + `EA auth::` (gồm 22.e workspace chưa trust vẫn áp plugin auth); mutation `plugins/auth.rs:93` giá trị header/query sinh ra không che → KILLED (ac22_d); `engine/src/auth.rs:300` bỏ hàng query plugin → KILLED (ac22_a). Chờ user: NEEDS-CONFIRM 4 (workspace chưa trust vẫn chạy plugin auth) |
| UC56 | AC-23 | AR-30 | PASS | `RT missing` + `EA`; mutation `plugins/call.rs:110` tắt kiểm enabled → KILLED (ac23_b); `plugins/auth.rs:45` kiểm auth_type → `types.is_empty()` → KILLED (ac23_c) |
| UC56 | AC-24 | AR-03, AR-04 | PASS | `CA`; mutation `call.rs:107` not_installed → `PluginDisabled` → KILLED (ac24_b/c) |
| UC56 | AC-25 | AR-83 | PASS | `RT export` + `EA kinds::`; mutation `engine/src/export.rs:76` không phát `export.auth_unsupported` → KILLED (ac25_a); `engine/src/templates.rs:98` blank khi chưa cài → `is_some_and` → KILLED (ac25_c); T24 Postman `noauth` (`cargo test -p sendrook-import --test export_hardening`) |
| UC56 | AC-26 | AR-04, AR-02 | PASS | `TF` + `RT functions` + `EA`; mutation `template/src/lib.rs:498` bỏ `refs.functions.push` → KILLED (ac26_a, ac26_d); `plugins/functions.rs:90` viết thường giá trị → KILLED (ac26_d); T22 `Computed::next` bỏ hàng lệch tên |
| UC56 | AC-27 | AR-04 | PASS | `RT functions` + `EA`; mutation `functions.rs:64` bỏ cảnh báo một lần mỗi tên → KILLED (ac27_a/b); `store.rs:173` tắt kiểm `function_taken` → KILLED (ac27_d) |
| UC56 | AC-28 | AR-04, AR-12 | PASS | `RT import` + `EA`; mutation `plugins/import.rs:60` `score > 0`→`> 80` → KILLED (4 runner + 3 acc); `import.rs:19` importer gồm plugin tắt → KILLED (ac28_d) |
| UC60 | AC-29 | AR-04 | PASS | `RT lifecycle` + `EA kinds::`; mutation `lifecycle.rs:166` `== Enabled`→`!= Enabled` → KILLED (ac29_b/c); `engine/src/plugins.rs:216` tắt đăng ký theme lúc khởi động → KILLED (ac29_d). `== Enabled`→`!= Disabled` tương đương trên mọi đường AC-29 (chỉ khác khi cập nhật plugin `new`); T23 id theme không trùng (D17) |
| UC56, UC60 | AC-30 | AR-03, AR-60, AR-61, AR-62, AR-84 | PASS | `AI` + `AA` + GATE `ipc-commands-thin`, `plugin-commands-registered`; mutation `app/src-tauri/src/commands/plugins.rs:131` đổi tên event `plugins://changed` → KILLED (ac30_d); `app/src-tauri/capabilities/extensions.json:32` bỏ `allow-plugin-preview` → KILLED (ac30_b); T24 `themes://changed` khi cài đè (`AI`) |
| UC56 | AC-31 | AR-04, AR-127 | PASS | `UA plugins.test.ts` (18) + m11a/themes, m11a/window; mutation `app/ui/src/lib/stores/extensions.ts:102` `firstPlugin(p)`→`undefined` → KILLED (ac31_f) |
| UC56 | AC-32 | AR-130 | NEEDS-CONFIRM | Phần code PASS: `UA approval.test.ts` (13); mutation `PluginPermissions.svelte:32` `if (!isNew)`→`if (isNew)` → KILLED (ac32_b, ac32_e); T23 engine: Don't Enable → `disabled` không grants (`RT lifecycle`). Chờ user: plugin đã từ chối chỉ lấy lại quyền bằng cài lại (UI chỉ hiện Approve khi `new`) |
| UC56 | AC-33 | AR-84 | NEEDS-CONFIRM | Phần code PASS: `UA install.test.ts` (10); mutation `stores/extensions.ts:288` `if (preview.replaces)`→`if (!…)` → KILLED (ac33_b, ac33_c ×3). Còn 33.a/b/d [manual]: menu native `ext-install` + hộp mở file (lọc `wasm`, `sendrook-theme.json`) / thư mục; test chỉ kiểm payload IPC với fake |
| UC56 | AC-34 | AR-04 | PASS | `UA auth-editor.test.ts` (13); mutation `auth-fields.ts` `plugin:${p}:${t}`→`plugin:${p}/${t}` → KILLED (ac34_a/b/d) |
| UC56 | AC-35 | AR-121, AR-122, AR-123, AR-126 | PASS | `cargo test -p sendrook-i18n` (19) + `vitest run src/lib/i18n` + `UA i18n.test.ts` (10); mutation chèn `<span>Remove plugin</span>` vào `PluginDetail.svelte` → KILLED (ac35_c) |
| UC56, UC60 | AC-36 | AR-126 | NEEDS-CONFIRM | Phần code PASS: `evidence/fidelity/REPORT.md` `extensions-light` 99.14 %/0.981, `extensions-dark` 99.15 %/0.983, 4 vùng PASS, không exempt; `auth-types-light` 98.60/0.967; hồi quy 8 màn PASS; responsive 30 hàng 0 finding; hash 7f40e1b9 khớp; mutation `app/ui/src/dev/fixture-data.ts:101` `cognitoPlugin('new')`→`('enabled')` → KILLED (AC-36.a). Còn 36.f [manual] chrome native + Switch/checkbox native |
| UC56 | AC-37 | REQUIREMENTS | NEEDS-CONFIRM | Phần code PASS: `EA demo::` + `PL examples_tests::`; mutation `examples/plugins/token-auth.wat:15` `"Bearer `→`"Bearxr ` → KILLED (ac37_a); T22 `ac37_b` kiểm mọi console entry của request (`tok-1` che cả ở entry `/token`). Còn 37.c [manual] app thật |
| UC56 | AC-38 | AR-03, AR-110, AR-05 | PASS | GATE `format-version-11`, `only-plugin-crate-new`, `npm-unchanged`, `no-new-test-binaries`, `no-test-targets`, `clippy`, `test-workspace`, `ui-test` xanh ở `ffe4ef13`; mutation `model/src/lib.rs` `CURRENT_FORMAT_VERSION` 11→12 → KILLED (ac38_a + gate exit 1) |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Bằng chứng đã có |
|----|-------------|-------------|-----------------|------------------|
| AC-03 | NEEDS-CONFIRM 1: Cranelift JIT (+8–12 MB, +60–120 s build `[INFERENCE]`), ký/notarize cần `allow-unsigned-executable-memory` (+ `allow-jit`) hoặc đổi Pulley; NEEDS-CONFIRM 2: đổi chữ AR-130 "WASI tối thiểu" → "không WASI" cần Key Decision | user | M13 (bản build ký hardened runtime); ARCHITECTURE.md khi user duyệt | `LY` 9/9, GATE `plugin-no-wasi`/`deny`; `Runtime::new` là chỗ duy nhất đặt `Config`; USER-REVIEW M11B mục 1–2 |
| AC-08 | NEEDS-CONFIRM 3: bản cập nhật không mở rộng quyền giữ nguyên duyệt (kiểu Chrome) | user | đọc USER-REVIEW M11B mục 3 | `RT store` ac08_a–d, 3 mutation KILLED; re-hash khi gọi (T23) |
| AC-22 | NEEDS-CONFIRM 4: workspace chưa trust vẫn chạy plugin auth (như auth có sẵn) | user | đọc USER-REVIEW M11B mục 4 | `EA auth::` ac22_e (SendContext mặc định vẫn áp `X-Const: c-1`) |
| AC-32 | Plugin đã bấm Don't Enable chỉ lấy lại quyền bằng cài lại (UI chỉ hiện Approve khi `new`; bật lại chạy với grants rỗng) | user | app thật: Window › Extensions, plugin đã từ chối | `UA approval.test.ts` 13/13; `RT lifecycle` (T23) |
| AC-33 | 33.a/b/d: menu native `ext-install` và hộp mở file/thư mục của OS (lọc `wasm` + `sendrook-theme.json`) | user | bản build `pnpm -C app tauri build` (hoặc `tauri dev`) của HEAD | `UA install.test.ts` 10/10 (payload IPC với fake) |
| AC-36 | 36.f: chrome native cửa sổ Extensions (đèn giao thông, vibrancy) + Switch/checkbox native look; script không chụp được | user | app thật: Window › Extensions, Light + Dark | fidelity 99.14 %/99.15 %, responsive 30/30 |
| AC-37 | 37.c: demo ROADMAP trên app thật, cửa sổ native + hộp thoại OS | user | app thật với workspace demo + server `/token`, `/echo` | `EA demo::` (`Authorization: Bearer tok-1`, `tok-1` che mọi entry) + `PL examples_tests::` |

Checklist thủ công, kiểm một lần trên bản build của HEAD:

| Mệnh đề | Thao tác | Kết quả mong đợi |
|---------|----------|------------------|
| AC-03 (NC 1, 2) | Đọc USER-REVIEW M11B mục 1–2; ở M13 build ký hardened runtime và mở plugin | Chấp nhận Cranelift + entitlement (hoặc chọn Pulley); chấp nhận chữ AR-130 "không WASI"; plugin chạy trên bản ký |
| AC-08 (NC 3) | Đọc USER-REVIEW M11B mục 3 | Chấp nhận: cập nhật không mở rộng quyền giữ duyệt |
| AC-22 (NC 4) | Đọc USER-REVIEW M11B mục 4 | Chấp nhận: plugin auth chạy ở workspace chưa trust |
| AC-32 | Cài plugin, bấm Don't Enable, rồi bật lại | Hàng thành `off`, mất badge `new`; bật lại không có quyền; muốn cấp lại phải Remove rồi cài lại → thẻ quyền + Approve hiện lại |
| AC-33.a/b/d | Extensions › Install from File… › Files… rồi Folder… | Menu native có hai mục; hộp mở file chỉ lọc `.wasm` + `.sendrook-theme.json`; Folder… mở chọn thư mục; chọn xong hàng plugin mới được chọn |
| AC-36.f | Mở Window › Extensions ở Light và Dark | Đèn giao thông, vibrancy sidebar, kéo cửa sổ đúng; Switch/checkbox thẻ quyền trông native |
| AC-37.c | Install from File… `examples/plugins/token-auth.wasm` → Approve and Enable → auth editor chọn "Token from URL (Plugin)", `token_url` = server demo → Send | Server nhận `/token` rồi `/echo` có `Authorization: Bearer tok-1`; console + history chỉ thấy `***` |

## Review findings (per dimension)

- **security (ShipSec):** 1 major + 3 minor, đã sửa hết.
  - major · `crates/engine/src/plugins/net.rs:184` console entry request riêng của plugin đóng sớm, `tok-1` lộ (AC-37.b) → đã sửa ở T22.
  - minor · `crates/engine/src/settings.rs:289` `settings_set` của cửa sổ main ghi được `plugins[].status/grants` → đã sửa ở T23 (giữ hàng `plugins` hiện có).
  - minor · `crates/engine/src/plugins.rs:85` `wasm()` đọc lại file không re-hash → đã sửa ở T23.
  - minor · `crates/engine/src/plugins/call.rs:173` lỗi `Failed/Abi/Trap` của plugin không che → đã sửa ở T22.
- **correctness (ShipCorr):** 2 major + 7 minor, đã sửa hết.
  - major · `crates/engine/src/plugins/lifecycle.rs:65` Don't Enable no-op khi `new` → đã sửa ở T23 (quyết định: Don't Enable → `disabled` không grants; bật lại chạy với grants rỗng; cấp lại quyền = cài lại).
  - major · `crates/engine/src/plugins/auth.rs:81` + `call.rs:177` log plugin chỉ che bằng secret của call trước khi cắt → đã sửa ở T22.
  - minor · `app/src-tauri/src/commands/plugins.rs:48` không phát `themes://changed` khi cài đè → đã sửa ở T24.
  - minor · `crates/engine/src/plugins.rs:233` D17 slug theme trùng → đã sửa ở T23.
  - minor · `crates/plugin/src/grants.rs:7` glob `*` khớp IP → đã sửa ở T24 (IP chỉ khớp glob chính xác).
  - minor · `crates/engine/src/plugins.rs:85` `wasm()` không kiểm sha (trùng ShipSec #3) → đã sửa ở T23.
  - minor · `crates/engine/src/plugins/store.rs:81` `plugin_catalog` ghi lại scan cũ qua `await` → đã sửa ở T23 (khoá catalog).
  - minor · `crates/import/src/export/postman.rs:306` plugin auth xuất thành kế thừa → đã sửa ở T24 (`noauth`).
  - minor · `crates/engine/src/plugins/functions.rs:37` `Computed::next` không bỏ hàng lệch tên → đã sửa ở T22.
  - Cross-model review: không có model khác (`models.toml` không gán vai nào); ShipCorr kiêm câu hỏi "AC nào code không thỏa": không mệnh đề nào FAIL; các khe test AC-20.d, AC-32.c, AC-30.d/e đã bù test ở T22/T23/T24.
- **convention (ShipConv):** 1 major · `crates/plugin/src/lib.rs:1` thiếu `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` (AR-71) → đã sửa ở T24. Còn lại clean (layering, layout test, IPC, Fluent, styling).
- **test UI (ShipTestUI):** ghi nhận, không sửa: minor · `crates/i18n/tests/parity.rs:217` `cargo run` lồng nhau thừa hưởng `CARGO_BUILD_BUILD_DIR` (có từ M1, ngoài phase; bỏ biến thì 19/19 xanh).
- **cleanup:** ghi nhận, không sửa: cắt 500 dòng log làm hai lần (`crates/engine/src/plugins.rs:363` + `crates/engine/src/plugins/call.rs:85`), chỉ là dọn dẹp, không ảnh hưởng hành vi.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 0 (TZ) | GATE: pin `wat` + HAR export collection | `ffe4ef13` | GATE 40/40 xanh |
| 1 | security #1, #4 + correctness major #2 + `Computed::next` (AC-19/20/22/26/37) | T22 `2b6a27fe` | fixed, thêm test `RT call`/`host`, `EA demo::` |
| 1 | correctness major #1 (AC-09/32) + security #3/correctness re-hash (AC-08) + khoá catalog + D17 slug (AC-29) + security #2 `settings_set` (AC-30) | T23 `db1088f3` | fixed, thêm test `RT lifecycle`/`store` |
| 1 | convention AR-71 (AC-04/12) + IP-exact glob (AC-16) + `themes://changed` khi cài đè (AC-30) + Postman `noauth` (AC-25) | T24 `7cdf9cb2` | fixed, thêm test `PL grants::`, `AI`, `export_hardening` |
| 2 | re-review vòng 1: giá trị auth sinh ra bị cắt trước khi che (AC-20/37) + body response request riêng plugin giữ tới hết call | T25 `315eb672` | fixed, thêm test `RT call::ac20_d_generated_value_is_masked_before_cutting`, `RT host::ac17_f_big_body_entry_keeps_its_preview`; re-review vòng 1 sạch (ShipReC1: 15/15 finding đóng) |

## Kết luận

31/38 AC PASS, 7 NEEDS-CONFIRM, 0 FAIL. NEEDS-CONFIRM: AC-03, AC-08, AC-22 (quyết định NEEDS-CONFIRM 1–4 của plan, mặc định đã áp), AC-32 (cấp lại quyền = cài lại), AC-33, AC-36, AC-37 (phần [manual] cần app thật); phần tự động của cả 7 xanh. Mutation: mọi mutation có nghĩa KILLED; 3 mutation sống được giải thích (2 lớp phòng thủ trùng, 1 tương đương). Phase done? **YES có điều kiện** (NEEDS-CONFIRM như M7A…M11A, theo chế độ `--all --auto` của user).
phase_gate `--check all`: `M11B: PASS 31 · FAIL 0 · NEEDS-CONFIRM 7 → CONDITIONAL` (exit 0). Phase done: YES-có-điều-kiện (--auto; theo tiền lệ M7A–M11A).
