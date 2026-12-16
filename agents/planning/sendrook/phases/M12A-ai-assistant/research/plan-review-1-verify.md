# M12A plan-review vòng 1 — lens `verify` (verify + rủi ro)

Grounded at HEAD `e72f5acc` (= M12A_BASE). Codegraph: `send_streaming` (crates/http/src/stream.rs:33),
`ProxyRoute` (crates/http/src/proxy.rs:38), `network::send_options` (crates/engine/src/network.rs:32),
`secret_key`/`checked_key`/`default_store` (crates/engine/src/secrets.rs:343-440), `emit_to`, `on_window`,
`parse_request` (pub `sendrook_import::curl`), `REGEX_SIZE_LIMIT`, `mask_test`, `mask_json`, `leaks::PATTERNS`.

## Đã kiểm và ĐÚNG (không cần sửa)
- Crate: `sendrook-engine|app|model|script|i18n` đúng tên. Binary test: engine `acceptance_m5a` (tự phát hiện,
  `#![cfg(feature = "acceptance")]`, có `m5c/`), `runner` (mod fixture gắn `#[cfg(feature = "fixture")]`),
  `i18n_codes`, `layering`, `acceptance_m3b` ([[test]] required-features acceptance); app `acceptance_m5a`,
  `run_ipc`, `bindings`, `acceptance_m3b` — đều tồn tại, không binary mới. Feature `fixture`/`acceptance`
  có ở engine; app chỉ `acceptance` (dev-dep đã bật `sendrook-engine/fixture` → `fixture::ai` dùng được ở app).
- Filter không va test cũ: không module/fn nào ở engine/model lib chứa `ai::`, runner không có `ai_`, script lib
  không có `check::`, chưa có `m12a` ở đâu.
- pnpm: `check`, `test` (include `src/**/*.test.ts`), `test:acceptance` (`tests/acceptance/**/*.test.ts`) — có.
- `tools/fidelity/compare.py --evidence/--screens` (screen lạ → exit 2, `assistant` hợp lệ sau T11),
  `responsive.js --check/--evidence/--self-test` có. Bước GATE `responsive-*`, `*-pairs`, `ipc-commands-thin`,
  `*-commands-registered`, `test-workspace`, `test-i18n` cùng khuôn M11B-GATE (đã chạy xanh).
- `d67-masks`: hiện 25 mask `"phase": "M12"` (đúng raw `"phase": "M12"`); mask D67 có sẵn (shortcut-sheet)
  có reason "D67 the inspector…" nên không bị đếm → 25 đúng. `no-m12-phase-masks` không khớp `"M12B"`.
- `no-sdk-deps` tại base: `cargo tree --workspace -e normal` không có reqwest → bước xanh được.
- `ftl-no-em-dash` tại base: 0 dòng. `deny.toml` + `cargo-deny` có.
- `send_streaming`: header người dùng cùng tên ghi đè auto `Accept` (`auto_rows` `overridden`) → `accept:
  application/x-ndjson` cho Ollama được; chỉ HTTP/1.1 (`Flavor::Sse` → `Alpn::Http1`), timeout chỉ phủ head,
  `SendOptions.cookies: None` = không cookie, `opts.proxy` thay được → loopback Direct khả thi
  (`send_options` đặt `proxy: Some(shared.proxy_resolver ‖ built.proxy)`, AI phải thay cho loopback).
- `sendrook_script`: script chạy trong `(function () {code\n})();` (runtime.rs:186) → kiểm bằng `new Function`
  khớp ngữ nghĩa. Engine đã phụ thuộc `sendrook-script`, `sendrook-import`, `serde_json_path`, `regex`, hyper server.
- Keychain không workspace: AC-04.e/AC-27.f đã chốt `engine.no_workspace` + ô key disabled (D4).

## Findings

### F1 (P1) — T7 verify chắc chắn đỏ: `--test bindings` ghim số quyền 185, file ghim nằm ngoài `[file:]` của T7
PLAN:38 T7 thêm 7 `allow-ai-*` vào `default.json` (192) và 3 vào `settings.json` (20). Ghim hiện có:
`app/src-tauri/tests/bindings.rs:382,463` (`perms.len() == 185`) — nằm trong verify T7 (`--test bindings`)
nhưng không thuộc `[file:]` T7 → T7 không thể xanh. Ngoài verify nhưng cũng đỏ (chỉ lộ ở TZ, không chủ):
`run_ipc/{git_ipc.rs:305, mock_ipc.rs:297, spec_ipc.rs:280}` (185), `run_ipc/extensions_ipc.rs:420-428`
(`178 + 7`, `15 + 2` cho settings.json), `acceptance_m5a/m8b/ipc.rs:227`, `acceptance_m5a/m9b/ipc.rs:159`
(185), `acceptance_m2/contract.rs:239-262` (tập quyền `default.json` chính xác, `LATER_COMMANDS`),
`contract.rs:1686` (danh sách lệnh của cửa sổ settings). Tiền lệ: commit M11B T15 `15b040ca` sửa đúng các file này.
Sửa: thêm các file trên vào `[file:]` T7 + dòng "Pin phase cũ" (PLAN:78); verify T7 chạy cả binary đã build:
`cargo test -p sendrook-app --test run_ipc && cargo test -p sendrook-app --test contract && cargo test -p
sendrook-app --test bindings && cargo test -p sendrook-app --features acceptance --test acceptance_m5a &&
cargo test -p sendrook-app --features acceptance --test acceptance_m2`.

### F2 (P1) — T8 verify không thể xanh: phụ thuộc panel/Explain của T9 và file T8 không sở hữu
PLAN:41 verify T8 chạy `tests/acceptance/m12a/entry.test.ts` (AC-22.c/d: ⌘⇧A mở `assistant-panel`,
`resp-explain` → `assistant-question`) và `shell.test.ts` viết lại ("`toggle-assistant` mở `assistant-panel`"),
nhưng mount panel ở `App.svelte` + `ResponseViewer.svelte` thuộc T9 (PLAN:44). Thêm nữa, thêm `toggle-assistant`
vào `CommandId` làm `pnpm -C app/ui check` (lệnh đầu của verify) đỏ: `CheatSheet.svelte:84-86` có kiểm vét cạn
"a new one fails type checking until it is placed" — file không thuộc T8. Ghim catalogue cũng đỏ:
`src/lib/commands.test.ts:41,329` (`EXPECTED_IDS`), `tests/acceptance/m2/palette.test.ts:265-299` (`planned`),
và phía Rust `menu.rs` mới: `app/src-tauri/tests/menu.rs:30-61` (`COMMAND_IDS`) + `:304-345`
(`ac12_a_each_menu_has_its_items_in_order`, View chính xác 7 mục) — verify T8 không chạy Rust nào.
Sửa: chuyển AC-22.c/d + entry.test.ts sang verify T9 (T8 giữ AC-22.a/b, shell.test chỉ kiểm toolbar + lệnh có
trong catalogue); thêm `CheatSheet.svelte`, `commands.test.ts`, `tests/acceptance/m2/palette.test.ts`,
`app/src-tauri/tests/menu.rs` vào `[file:]` T8; verify T8 thêm `pnpm -C app/ui exec vitest run
src/lib/commands.test.ts src/lib/components/shortcuts` + `cargo test -p sendrook-app --test menu`.

### F3 (P2) — T10 phá ghim danh sách mục Settings, verify không chạy
PLAN:47 thêm `'assistant'` vào `SECTION_IDS`; ghim `SECTIONS` 7 mục ở `src/lib/components/settings/
settings-window.test.ts:11,96,121,148` và `tests/acceptance/m4r/settings.test.ts:19,40`. Không thuộc `[file:]`,
không trong verify T10, không ở PLAN:78. Nếu TZ sửa sau T12 thì `src_hash` (compare.py:180, băm mọi file
`app/ui/src` kể cả `*.test.ts`) đổi → capture fidelity/responsive stale → chụp lại.
Sửa: thêm 2 file vào `[file:]` + verify T10 (`vitest run src/lib/components/settings` +
`test:acceptance tests/acceptance/m4r/settings.test.ts`).

### F4 (P2) — Cổng `fidelity` cặp `settings` gần như chắc FAIL vì hàng sidebar mới, plan không có mask/exempt
GATE:99 + AC-29.c gate `settings` (D27). Artboard `docs/design/sendrook-ui/source/Settings.dc.html:155-163`
có 7 mục (không Assistant); app thêm hàng thứ 8. Khung 820×560 = 459 200 px; một hàng ~200×28 ≈ 1,2 % px,
trong khi `settings-light` ở M11B đạt 98,96 % (dư 0,96 điểm, ngưỡng 98 %) → dưới ngưỡng. `screens.json`
`settings-light/-dark` không region/exempt. T11 (PLAN:50) chỉ nói cặp assistant + mask D67.
Sửa: Decision + T11 thêm `regions`/`exempt` có `reason` cho hàng Assistant (khuôn `settings-data-*` D20),
hoặc xếp hàng cuối và ghi rõ trong T11; mệnh đề AC-29.c nêu điều này.

### F5 (P2) — T9 có thể phá M4R AC-13.b, verify T9 không chạy nó
`tests/acceptance/m4r/shell.test.ts:101-103` khẳng định KHÔNG phần tử nào trong document có testid khớp
`/assistant/i`. T9 mount `AssistantPanel` trong `App.svelte`; nếu panel đóng mà vẫn render (ẩn bằng CSS)
→ GATE `regress-m4r-shell` (GATE:50) đỏ. Verify T9 (PLAN:44) không có `tests/acceptance/m4r/shell.test.ts`
lẫn `src/lib/components/layout/shell.test.ts`; Hợp đồng › UI không nói "panel đóng = không mount".
Sửa: thêm mệnh đề/hợp đồng "đóng → không node `[data-testid*=assistant]`" và hai test đó vào verify T9.

### F6 (P2) — AC-28 do T8/T9/T10 gánh nhưng không verify nào chạy kiểm i18n
AC-28 (CONTEXT:69) "Cách verify": `cargo test -p sendrook-i18n` + `vitest run src/lib/i18n` (no-em-dash,
no-hardcoded — AC-28.c). T1/T8/T9/T10 sửa `.ftl`/`.svelte` nhưng verify của cả bốn không có
`env -u CARGO_BUILD_BUILD_DIR … touch crates/i18n/build.rs && cargo test -p sendrook-i18n` (parity en/vi,
closer) lẫn `pnpm -C app/ui exec vitest run src/lib/i18n` — trái với chính dòng "Verify scoped" (PLAN:9).
Sửa: thêm hai lệnh vào verify T8, T9, T10 (T1: phần Rust).

### F7 (P2) — T0a `quality.rs` đọc Cargo.lock dễ thành test đỏ vĩnh viễn
PLAN:14 `quality.rs (AC-32.a–b đọc Cargo.lock/Cargo.toml)`. `Cargo.lock` tại base ĐÃ có
`name = "reqwest"` 0.13.5 (phụ thuộc khai báo của `tauri`, không bật ở cây normal); AC-32.a đúng là
`cargo tree`, và "không đổi so với M12A_BASE" cần git. Test đọc file sẽ hoặc đỏ sai hoặc không kiểm được base.
Sửa: AC-32.a–b chỉ bằng các bước GATE (`lock-unchanged`, `no-sdk-deps`, `no-new-*`), bỏ `quality.rs` khỏi
T0a, hoặc hợp đồng ghi rõ "không assert vắng `reqwest` trong Cargo.lock".

### F8 (P3) — mod runner `ai_*` phải gắn `#[cfg(feature = "fixture")]`
T1 (PLAN:20) thêm `mod ai_support; mod ai_keys; …` vào `crates/engine/tests/runner/main.rs`; chúng dùng
`sendrook_engine::fixture::ai` (`#[cfg(feature = "fixture")] pub mod fixture`, lib.rs:19-20). Lệnh verify dự
án `cargo test --workspace` (AGENTS.md:35, không feature) sẽ không biên dịch nếu thiếu gate; GATE
`test-workspace` dùng `--all-features` nên không bắt. Sửa: ghi vào hợp đồng T1 theo khuôn `main.rs:7-24`.

### F9 (P3) — verify T1 lệch luật chính plan
PLAN:20 verify T1 dùng `cargo test -p sendrook-model --all-features` và `cargo clippy --workspace …`, trong khi
PLAN:9 + `.omp/rules/rust-tests.md` "Never `--workspace` or `--all-features` per task". Hợp lý vì D33 (literal
`UserSettings` ở 51 chỗ toàn workspace) nhưng nên ghi lý do ở Decisions để `phase_gate`/reviewer không bắt lại.

### F10 (P3) — "Không cần mạng" (PLAN:5) vs GATE `deny`
`cargo deny check` (GATE:87) gồm `advisories` → tải advisory-db; advisory mới không liên quan có thể làm đỏ
AC-32.b. Cùng khuôn M9B/M11B nên chấp nhận được; ghi chú NEEDS-CONFIRM hoặc giới hạn `cargo deny check
licenses bans sources` cho mệnh đề AC-32.b (như AGENTS.md:35).

## Verdict: NEEDS-FIX (F1, F2 làm verify của T7, T8 không thể xanh; F3–F7 đẩy lỗi không chủ sang TZ)
