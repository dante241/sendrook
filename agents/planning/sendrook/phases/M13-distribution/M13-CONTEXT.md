# M13-CONTEXT — distribution (đóng gói 3 OS, ký, auto-update, phát hành CLI)

> Hợp đồng "tại sao + nghiệm thu" của phase M13. Viết ở `/feature plan` 2026-12-21. Nguồn: `REQUIREMENTS.md` UC25 + Integration Contract "M11B → M13" (ROADMAP) + USER-REVIEW M11B NC1 + 2 báo cáo scout trong `research/`. D1–D5 do user chốt 2026-12-21; D6–D11 auto. Điểm writer phải tự chọn để viết được hợp đồng nằm ở **NEEDS-CONFIRM (writer)**: duyệt hoặc sửa ở gate 2.
> **Base của phase:** `M13_BASE=887a14926fdc14d9bbeabe48ca389edd82f6bb13` (HEAD lúc viết plan; nhánh bị rebase trước T1 → cập nhật sha ở đây và ở `M13-GATE.steps`).
> Quy ước: comment trong code không ghi mã task/phase/AC/D (tên thư mục acceptance `m13` và trường `phase` của mask fidelity là dữ liệu, được phép). Không thêm binary test mới: test mới vào gốc có sẵn (`it`, `run_ipc`, `acceptance`).

## 📌 Requirement scope

| UC | Mô tả REQUIREMENTS.md | Trong phase này làm gì | Không làm ở phase này |
|----|----------------------|------------------------|-----------------------|
| UC25 | Đóng gói macOS (dmg, ký + notarize), Windows (msi), Linux (AppImage/deb); auto-update; binary CLI riêng qua GitHub Releases / Homebrew / cargo install | Cấu hình bundle 5 đích (`app`, `dmg`, `msi`, `appimage`, `deb`) + entitlements JIT + chữ ký ad-hoc cục bộ; workflow phát hành 3 OS đọc secret GitHub (ký/notarize khi secret có); updater (`tauri-plugin-updater`, kiểm khi mở app ≤ 1 lần/24 h, công tắc trong Settings, tải chỉ khi user bấm) + sheet Update theo mockup `UpdateAbout` + lệnh "Check for Updates…"; CLI: binary theo target + `.sha256` trên GitHub Releases, formula Homebrew sinh bằng script, `cargo install --git`; tài liệu phát hành; audit secret trước lần push đầu | Ký Developer ID + notarize thật, ký Windows thật (chưa có chứng chỉ, D1) — cấu hình sẵn, chạy thật = NEEDS-CONFIRM; chạy workflow thật trên GitHub, tạo repo tap + token, cài từ asset đã phát hành = NEEDS-CONFIRM (D2, D5); publish crates.io (D5: không); cask Homebrew cho app (chưa ký → Gatekeeper chặn); thông báo OS "update available" (không trong quyết định); panel About có metadata |

## 📖 Nguồn yêu cầu đã đọc

- Đặc tả: không có đặc tả ngoài; nguồn = `REQUIREMENTS.md` (dòng UC25; dòng **Nguồn yêu cầu**: "chính file này (không có đặc tả ngoài)").
- Mã của phase: UC25 (không có BR/D/P/SCR ngoài).
- Integration Contracts nhận từ phase trước: **M11B → M13** (ROADMAP): wasmtime 51 Cranelift JIT, `sendrook-plugin` `runtime::Runtime::new` là chỗ duy nhất đặt `wasmtime::Config`; bản ký hardened runtime cần `com.apple.security.cs.allow-unsigned-executable-memory` (+ `allow-jit`), hoặc Pulley. Khớp Key Decisions mới nhất: có — D4 (user 2026-12-21) chọn giữ Cranelift + 2 entitlement; ROADMAP không cần sửa. USER-REVIEW M11B NC1: "Signing in M13 will then need the `allow-jit` entitlement, or a switch to Pulley. Default: use Cranelift now and let M13 decide." → đóng bằng D4 (AC-11). Contract "mọi phase → M13": M13 làm cuối.
- PROJECT Key Decisions dòng `user` ràng buộc phase này: Rust; Tauri 2 + Svelte 5; License MIT OR Apache-2.0 (AR-112); i18n Fluent vi + en từ đầu (AR-121..123); luật M12R (AR-01 lớp, AR-03, composition root, cấm `static` thay đổi được, `process` là nơi duy nhất gọi `Command`).
- Bản đồ kiến thức (R16): `docs/knowledge/modules/app.md` (công thức "New user setting", bẫy), `modules/plugin.md` (bẫy JIT), `flows/github-action.md` (`cargo install --locked --path`), `modules/tests.md` (gốc test, guard ≤ 30 binary); `agents/KNOWLEDGE.md` failure: contract.rs pin bị bỏ sót (2026-12-18 T4), mask fidelity của phase sau làm gãy pin phase trước (2026-12-13), capture cũ khi `app/ui/src`/`locales`/`bindings.ts` đổi (2026-12-13, M10), cổng chạy với TMPDIR riêng + `CARGO_BUILD_JOBS=4` + `--test-threads=4` (2026-12-20 M12C), app test phải là `ReleaseOnDrop` (2026-12-21), `CARGO_BUILD_BUILD_DIR` làm gãy probe i18n.
- Báo cáo scout: `research/scout-packaging.md` (cấu hình bundle/ký/updater/workflow/Homebrew/cargo install, đo build cục bộ), `research/scout-app-update.md` (mockup `UpdateAbout`, settings, menu, lệnh, test, pin).
- Thiết kế: `docs/design/sendrook-ui/screens/UpdateAbout.png` + `source/UpdateAbout.dc.html` (canvas 1440×900, chỉ light), `UI-HANDOFF.md` §7 dòng `UpdateAbout`.
- Luật: `ARCHITECTURE.md` §8/§9/§12/§14/§15/§16 (nguyên văn ở **Luật trích**), `.omp/rules/architecture-index.md`, `.omp/rules/rust-composition-root.md`.

## 🎯 Goal

Sau phase, repo build được gói app 3 OS từ một workflow phát hành (tag `vX.Y.Z` → bản nháp GitHub Release có dmg/app.tar.gz, msi, AppImage/deb, `latest.json` đã ký, binary CLI 4 target + `.sha256`, formula Homebrew sinh tự động), bản macOS cục bộ ký ad-hoc với hardened runtime + 2 entitlement JIT, và app tự kiểm cập nhật (≤ 1 lần/24 h, tắt được, chỉ gọi `latest.json` của repo, tải khi user bấm) với sheet Update khớp mockup; **chưa** ký Developer ID/notarize/ký Windows thật, **chưa** chạy workflow thật hay tạo tap (cần credential của user — NEEDS-CONFIRM), không publish crates.io.

## ✅ Acceptance Criteria (UAT)

| AC | UC | Nguồn | GIVEN / WHEN / THEN (+ ví dụ) | Cách verify | Tier | Task |
|----|----|-------|-------------------------------|-------------|------|------|
| AC-01 | UC25 | REQUIREMENTS UC25; D3; D6 | GIVEN `UpdateSettings` WHEN gọi `check_due(last_check_ms, now_ms)` / `offers(version)` THEN quyết định đúng luật D3 mà không cần mạng. Ví dụ: mặc định (`check = true`), chưa kiểm lần nào → đến hạn; kiểm 23 h trước → chưa; 24 h → đến hạn; bỏ qua `0.2.0` → không mời `0.2.0`, vẫn mời `0.2.1`. Biên: công tắc tắt → không bao giờ đến hạn; `settings.json` cũ không có khoá `updates` → `check = true`; mốc kiểm nằm ở tương lai → đến hạn | `cargo test -p sendrook-model --test it update_settings::` + acceptance `m13::settings::` | must-test | T1 |
| AC-02 | UC25 | D3; D6; AR-101 | GIVEN server local phục vụ `latest.json` (bản 9.9.9, ký bằng khoá test) và data dir mới WHEN `check_on_launch` THEN đúng 1 request, cửa sổ `main` nhận `update://available` `{version: "9.9.9", current_version: <bản đang chạy>, notes}` và `update-check.json` có `last_check_ms`. Biên: mở lại trong 24 h → 0 request; công tắc tắt → 0 request; mốc kiểm 25 h trước → 1 request; bản phát hành = bản đang chạy hoặc = bản đã bỏ qua → có request, không sự kiện; server trả 500 → không sự kiện, không lỗi hiện ra, mốc vẫn ghi; bản tìm được thành bản chờ (`update_pending()`) | `cargo test -p sendrook-app --test run_ipc update_ipc::` + acceptance `m13::launch::` | must-test | T6 |
| AC-03 | UC25 | D3; AR-72; AR-101 | GIVEN app đã cấu hình WHEN kiểm cập nhật THEN chỉ URL phát hành được gọi và không gửi dữ liệu nào: `plugins.updater.endpoints` = đúng `["https://github.com/dante241/sendrook/releases/latest/download/latest.json"]`; request server local ghi được là `GET` đúng path cấu hình, query rỗng, body rỗng, tên header ⊆ {`host`, `user-agent`, `accept`, `accept-encoding`, `connection`}. Biên: sau `update_check` không có request nào tới đường dẫn artifact (chỉ tải khi bấm cài) | acceptance `m13::privacy::` | must-test | T3, T6 |
| AC-04 | UC25 | D6; D7; AR-60; AR-61; AR-122; AR-123 | GIVEN công tắc tắt và vừa kiểm < 24 h WHEN UI gọi `update_check()` THEN vẫn kiểm ngay: bản mới → `UpdateInfo` (version, current_version, notes, date), đã mới nhất → `null`. Biên: server không chạy hoặc `latest.json` hỏng → lỗi `update.check_failed` có `detail.reason`; mọi mã `update.*` có key en + vi trong `errors.ftl`, không chuỗi rỗng; app không có `plugins.updater` → `update.check_failed`, không panic | `cargo test -p sendrook-app --test run_ipc update_ipc::` + `cargo test -p sendrook-engine --test it i18n_codes::m13::` + acceptance `m13::check::` | must-test | T2, T6 |
| AC-05 | UC25 | D6; D9; AR-101 | GIVEN `update_check` đã trả bản 9.9.9 WHEN `update_install(onProgress)` THEN tải artifact, kiểm chữ ký bằng `pubkey`, gửi tiến độ (`downloaded` tăng dần, lần cuối = `total` = Content-Length), rồi cài + khởi động lại (test: `InstallOverride` nhận đúng byte artifact, không restart). Ví dụ: artifact 300 000 byte → hook nhận 300 000 byte bằng đúng file phục vụ. Biên: chưa kiểm → `update.not_pending`; artifact ký bằng khoá khác → `update.signature_invalid`, hook không được gọi; artifact 404 → `update.install_failed`; cấu hình phát hành không có `dangerousInsecureTransportProtocol`; sau lần kiểm khi mở app, cài được mà không cần `update_check` | `cargo test -p sendrook-app --test run_ipc update_ipc::` + acceptance `m13::install::` | must-test | T4, T6 |
| AC-06 | UC25 | D7; AR-121; AR-122 | GIVEN cửa sổ main nhận `update://available` (9.9.9, notes) WHEN sheet Update mở THEN có tiêu đề, câu "Sendrook 9.9.9 is available. You have 0.1.0.", ghi chú phát hành, ô "Check for updates automatically" phản ánh `updates.check`, 3 nút. Skip This Version → `settings_set` với `updates.skipped_version = "9.9.9"`, sheet đóng; Remind Me Later → đóng, không `settings_set`, không `update_install`; Install and Relaunch → `update_install` 1 lần, thanh tiến độ, nút bị khoá khi tải. Biên: `update_install` lỗi `update.signature_invalid` → thông báo lỗi theo mã (en/vi), sheet còn mở, nút Install bật lại; notes rỗng → không hiện khung ghi chú; `lang=vi` → chuỗi tiếng Việt; sự kiện phát trước khi webview nghe → `update_pending()` khi mount vẫn mở sheet | `pnpm -C app/ui test src/lib/components/update` + acceptance UI `tests/acceptance/m13` | must-test | T8 |
| AC-07 | UC25 | D7; AR-122; AR-123 | GIVEN app WHEN chạy lệnh `update-check` (menu app "Check for Updates…", bảng lệnh) THEN gọi `update_check` dù công tắc tắt: kết quả `null` → thông báo "up to date" có số phiên bản; `UpdateInfo` → sheet Update (kể cả bản đã bỏ qua); lỗi → thông báo theo mã. Menu app thứ tự: About, Check for Updates…, Settings…, Quit (ngăn cách giữ nguyên). Biên: thiếu key en/vi của menu/bảng lệnh → test parity đỏ; menu click khi cửa sổ `workspace-*` đang focus → lệnh tới `main`; mục menu native nhìn thật [manual] | `cargo test -p sendrook-app --test it menu::` + `pnpm -C app/ui test src/lib/commands.test.ts` + acceptance UI `m13` | must-test | T5, T8 |
| AC-08 | UC25 | D3; AR-123 | GIVEN cửa sổ Settings mục Privacy WHEN mở THEN có công tắc `settings-update-check` bật theo mặc định, gợi ý nói chỉ file phát hành trên `github.com/dante241/sendrook` được gọi; tắt → `settings_set` với `updates.check = false` (giữ `skipped_version`). Biên: tìm "update" trong ô tìm Settings → ra hàng Privacy; `lang=vi` → chuỗi tiếng Việt | `pnpm -C app/ui test src/lib/components/settings/updates.test.ts` + acceptance UI `m13` | must-test | T7 |
| AC-09 | UC25 | D7 | GIVEN fixture `update` (light, en, dữ liệu mockup) WHEN `compare.py --screens update` THEN cặp `update-light` so với `refs/UpdateAbout.png` (1440×900): ≥ 98 % pixel lệch ≤ 16/255 và SSIM khối ≥ 0.95, ảnh chụp không cũ hơn nguồn; mask chỉ gồm `native` (đèn giao thông, góc, viền) + 2 mask `M13` lý do D7 (nhãn ô kiểm, câu CLI bị bỏ). Biên: `responsive.js --check` cho `update` + `update-vi` ở 1024×700, 1285×810, 1600×1000 → 0 lỗi (6 hàng) | gate `fidelity`, `responsive`, `update-pair-masks` | must-test | T9, T10 |
| AC-10 | UC25 | D1; D6; D8; AR-110; AR-112 | GIVEN `tauri.conf.json` + Cargo WHEN đọc cấu hình THEN `bundle.targets` = đúng `["app","dmg","msi","appimage","deb"]`; `identifier` = `dev.sendrook.app`; `createUpdaterArtifacts` = true; `plugins.updater.pubkey` giải base64 ra khoá công khai minisign; không có khoá `version`; `bundle.windows.wix.upgradeCode` là UUID; base config không có `signCommand`/`certificateThumbprint`; overlay `tauri.windows-sign.json` chỉ chứa khoá ký Windows. `tauri-plugin-updater` 2.14 không kéo `aws-lc-rs`/`openssl-sys`/`native-tls`; `cargo deny check licenses bans` xanh. Biên: không có `rpm`/`nsis`; khoá riêng không nằm trong repo | `cargo test -p sendrook-app --test it distribution::` + acceptance `m13::distribution::` + gate `deny`, `banned-tls` | must-test | T3 |
| AC-11 | UC25 | D1; D4; ROADMAP "M11B → M13"; USER-REVIEW M11B NC1 | GIVEN `Entitlements.plist` + `bundle.macOS` (`signingIdentity "-"`, `hardenedRuntime true`, `entitlements "./Entitlements.plist"`) WHEN build cục bộ `tauri build --bundles app` THEN `codesign -d --entitlements` của `Sendrook.app` có đúng 2 khoá `com.apple.security.cs.allow-jit` = true, `com.apple.security.cs.allow-unsigned-executable-memory` = true; cờ chữ ký có `adhoc` và `runtime`; `codesign --verify --deep --strict` exit 0; dmg (`CI=true`) mount được, app bên trong đã ký; binary test `sendrook-plugin` ký hardened + entitlements chạy `runtime::` xanh, không entitlements → đỏ. Biên: plist không có `com.apple.security.app-sandbox`; gọi plugin WASM trong app thật [manual]; Developer ID + notarize + Gatekeeper [manual] | `plutil -lint` + acceptance `m13::distribution::` + T13 `evidence/codesign.txt` + gate `codesign`, `dmg`, `plugin-jit-signed` | must-test | T3, T13 |
| AC-12 | UC25 | D2; D8; D10; AR-103; AR-110 | GIVEN `.github/workflows/release.yml` WHEN `actionlint` + đọc YAML THEN exit 0; trigger `push.tags: ["v*"]` + `workflow_dispatch`; job `app` 4 hàng matrix (macOS aarch64, macOS x86_64, windows, ubuntu-22.04) dùng `tauri-apps/tauri-action@v1` với `uploadUpdaterJson: true`, `releaseDraft: true`; job `meta` tính tag một lần (output dùng cho `app`/`cli`/`homebrew`) và chạy `release.py check-tag`; job `cli` 4 target, `needs: [meta, app]`; job `homebrew` cần `[meta, app, cli]` và chỉ đẩy khi `HOMEBREW_TAP_TOKEN` có; overlay ký Windows chỉ áp khi secret có. Ví dụ: `check-tag v0.1.0` (workspace 0.1.0) → exit 0. Biên: `v0.1.0-rc.1` → exit 1 "pre-release"; `v0.2.0` → exit 1 nêu cả 2 số; chạy thật trên GitHub, msi ký/SmartScreen, AppImage/deb cài trên Linux thật [manual] | `actionlint` + `python3 -m unittest` (`test_acceptance.py`, `test_release.py`) | must-test | T11, T12 |
| AC-13 | UC25 | D5; D10; AR-110 | GIVEN binary `sendrook` đã build WHEN `release.py package --target aarch64-apple-darwin --version 0.1.0 --bin <path> --out <dir>` THEN có `sendrook-0.1.0-aarch64-apple-darwin.tar.gz` chứa `sendrook` (bit thực thi) + `LICENSE-MIT` + `LICENSE-APACHE` và `.sha256` dạng `<64 hex>  <tên file>` khớp `shasum -a 256`; binary release `--version` in `sendrook 0.1.0`. Biên: target `x86_64-pc-windows-msvc` → `.zip` chứa `sendrook.exe`; `--bin` không tồn tại → exit 1 nêu đường dẫn | `python3 -m unittest` + gate `cli-package` | must-test | T11 |
| AC-14 | UC25 | D5; AR-112 | GIVEN thư mục có 3 file `.sha256` (aarch64/x86_64-apple-darwin, x86_64-unknown-linux-gnu) WHEN `release.py formula --version 0.1.0 --sha-dir <dir> --out <file>` THEN `Formula/sendrook.rb`: `class Sendrook < Formula`, `license any_of: ["MIT", "Apache-2.0"]`, `on_macos` (`on_arm`/`on_intel`) + `on_linux` `on_intel` với url `https://github.com/dante241/sendrook/releases/download/v0.1.0/sendrook-0.1.0-<target>.tar.gz` và sha256 lấy từ file, `test do` chạy `--version`; `brew style` + `brew audit --strict --formula` trong tap nháp `sendrookgate/scratch` (`--no-git`) exit 0. Biên: thiếu file `.sha256` của 1 target → exit 1 nêu target; hash không phải 64 hex → exit 1; tạo tap + `brew audit --new --online` + `brew install` từ asset đã phát hành [manual] | `python3 -m unittest` + gate `formula-brew` | must-test | T11 |
| AC-15 | UC25 | D2; D5 | GIVEN workspace WHEN `cargo metadata` / `cargo install --locked --path crates/cli` THEN `repository` = `https://github.com/dante241/sendrook`, `homepage` có (`homepage.workspace = true` ở mọi manifest), của mọi package workspace; cài vào thư mục tạm cho `bin/sendrook --version` = `sendrook 0.1.0`. Biên: chuỗi `github.com/sendrook/sendrook` không còn ở file theo dõi nào ngoài `agents/`; `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked` sau khi push [manual] | acceptance `m13::distribution::` + gate `cargo-install` | must-test | T3 |
| AC-16 | UC25 | D11; AR-111 | GIVEN tài liệu WHEN đối chiếu với workflow THEN `RELEASING.md` liệt kê mọi tên secret mà `release.yml` đọc (`APPLE_*`, `TAURI_SIGNING_PRIVATE_KEY*`, `WINDOWS_*`, `HOMEBREW_TAP_TOKEN`), cảnh báo mất khoá riêng = hết cập nhật, các bước gắn tag `vX.Y.Z`; `docs/knowledge` có flow phát hành + updater, `INDEX.md` trỏ tới; `CHANGELOG.md` mục Unreleased có updater, gói 3 OS, phân phối CLI; `README.md` có mục cài đặt (Releases, Homebrew, cargo install). Biên: secret có trong workflow mà thiếu trong `RELEASING.md` → bước gate đỏ nêu tên | gate `releasing-secrets`, `knowledge-index`, `changelog`, `readme-install` | verify-only | T14 |
| AC-17 | UC25 | D2 | GIVEN cây sau phase WHEN audit trước lần push đầu (skill `first-push-secret-audit`) THEN `gitleaks git` trên toàn lịch sử exit 0 (`.gitleaksignore` chỉ gồm fingerprint fixture test có lý do; secret thật = BLOCK); không file theo dõi nào là khoá riêng thật (`*.key`, nội dung `~/.tauri/sendrook.key`), `.env`, `.omp/mcp.json`; báo cáo `evidence/secret-audit.md`. Biên: push đầu đã xảy ra sau audit lịch sử (user duyệt) → ghi bằng chứng; push sau TZ [manual — credential] | gate `secret-audit` | verify-only | T15 |

### Mệnh đề (mỗi AC tách thành mệnh đề có mã — test, gate và ship bám theo mã)

**AC-01 — luật đến hạn (thuần)**
- AC-01.a: `UpdateSettings::default()` = `{check: true, skipped_version: None}`; `check_due(None, now)` = true.
- AC-01.b: `check_due(Some(now - 23 h), now)` = false; `check_due(Some(now - 24 h), now)` = true (`UPDATE_CHECK_INTERVAL_MS` = 86 400 000, biên bằng đúng 24 h là đến hạn).
- AC-01.c: biên: `check = false` → `check_due` = false với mọi mốc (None, 25 h trước).
- AC-01.d: biên: mốc ở tương lai (`now + 1 h`, đồng hồ bị lùi) → true.
- AC-01.e: `skipped_version = Some("0.2.0")` → `offers("0.2.0")` = false, `offers("0.2.1")` = true; `skipped_version = None` → `offers` luôn true.
- AC-01.f: biên serde: JSON settings không có khoá `updates` → `updates == UpdateSettings::default()`; mặc định không ghi khoá `updates`; `{"updates":{"check":false,"skipped_version":"0.2.0"}}` round-trip giữ nguyên; khoá lạ ngoài `updates` vẫn giữ (`extra`).

**AC-02 — kiểm khi mở app**
- AC-02.a: data dir mới, bản 9.9.9 > bản đang chạy → server nhận đúng 1 request; `main` nhận `update://available` với `version = "9.9.9"`, `current_version` = `app.package_info().version`, `notes` = notes trong `latest.json`.
- AC-02.b: sau a, `<data_dir>/update-check.json` có `last_check_ms` trong khoảng [lúc bắt đầu, lúc kết thúc] của test.
- AC-02.c: biên: gọi `check_on_launch` lần 2 (app mới, cùng data dir) ngay sau → 0 request mới, không sự kiện.
- AC-02.d: biên: `updates.check = false` → 0 request, file mốc không đổi.
- AC-02.e: biên: `update-check.json` có mốc 25 h trước → 1 request.
- AC-02.f: biên: bản phát hành = bản đang chạy → 1 request, không sự kiện; bản phát hành = `updates.skipped_version` → 1 request, không sự kiện.
- AC-02.g: biên: server trả 500 → không sự kiện, không panic, mốc vẫn được ghi (lần mở sau trong 24 h không kiểm).
- AC-02.h: sau a, bản 9.9.9 được giữ làm bản chờ: `update_pending()` trả `UpdateInfo{version: "9.9.9", …}`; trước lần kiểm nào → `null`.
- AC-02.i: `run()` (binary thật) gọi `check_on_launch`; kiểm với GitHub thật khi mở app phát hành [manual — mạng thật, cần bản phát hành].

**AC-03 — chỉ gọi URL phát hành, không gửi dữ liệu**
- AC-03.a: `tauri.conf.json` `plugins.updater.endpoints` = đúng 1 phần tử `https://github.com/dante241/sendrook/releases/latest/download/latest.json`.
- AC-03.b: request ghi được: method `GET`, path = path cấu hình, query rỗng, body 0 byte.
- AC-03.c: tên header (chữ thường) ⊆ {`host`, `user-agent`, `accept`, `accept-encoding`, `connection`}.
- AC-03.d: biên: sau `update_check` trả bản mới, server không nhận request nào tới path artifact.

**AC-04 — kiểm thủ công**
- AC-04.a: `updates.check = false` + `update-check.json` mốc 1 phút trước → `update_check()` vẫn gửi 1 request, trả `UpdateInfo{version: "9.9.9", current_version, notes, date}`.
- AC-04.b: bản phát hành = bản đang chạy → `update_check()` trả `null`.
- AC-04.c: bản phát hành = `skipped_version` → `update_check()` vẫn trả `UpdateInfo` (kiểm thủ công mời cả bản đã bỏ qua — NEEDS-CONFIRM W1).
- AC-04.d: biên: server đã tắt (cổng đóng) → lỗi `code = "update.check_failed"`, `detail.reason` không rỗng; `latest.json` là `{"oops":1}` → cùng mã.
- AC-04.e: `update.check_failed`, `update.not_pending`, `update.install_failed`, `update.signature_invalid` có trong `ERROR_CODES`, mỗi mã có key en + vi (`update-check_failed`…) không rỗng, không em dash; mã có `reason` dùng `{ $reason }`.
- AC-04.f: `update_check`, `update_install`, `update_pending` có trong `build.rs` `COMMANDS`, `specta_builder`, `capabilities/default.json` (cửa sổ main + workspace), không có trong `settings.json`; không capability nào có quyền `updater:`; `bindings.ts` sinh khớp code; mọi pin số quyền (199 → 202) cập nhật: `tests/contract.rs`, `tests/bindings.rs`, `tests/acceptance_m5a/m8b/ipc.rs`, `tests/acceptance_m5a/m9b/ipc.rs`.
- AC-04.g: biên: app dựng với context không có `plugins.updater` (vd `mock_context(noop_assets())`) build được (plugin không đăng ký); `update_check` → `update.check_failed`, `update_install` → `update.check_failed`, `update_pending` → `null`; không panic.

**AC-05 — cài đặt**
- AC-05.a: sau `update_check` (9.9.9), `update_install(channel)` + `InstallOverride` → hook nhận byte bằng đúng artifact phục vụ (300 000 byte), trả Ok; không restart.
- AC-05.b: tiến độ: chuỗi `UpdateProgress.downloaded` tăng dần, giá trị cuối = 300 000; `total = Some(300 000)` khi có Content-Length.
- AC-05.c: biên: `update_install` khi chưa `update_check` → `update.not_pending`.
- AC-05.d: biên: artifact ký bằng khoá test khác → `update.signature_invalid`; hook không được gọi.
- AC-05.e: biên: path artifact trả 404 → `update.install_failed` có `detail.reason`.
- AC-05.f: `tauri.conf.json` không có `dangerousInsecureTransportProtocol`; chỉ cấu hình test đặt nó (D9).
- AC-05.g: cài thật + khởi động lại trên app đóng gói (vX → vY từ GitHub Release) [manual — cần 2 bản phát hành thật, thay bundle đang chạy].
- AC-05.h: sau khi `check_on_launch` đã gửi `update://available` (9.9.9), `update_install(channel)` + `InstallOverride` thành công mà không gọi `update_check`.

**AC-06 — sheet Update**
- AC-06.a: `update://available` → `update-sheet` hiện trong cửa sổ main; `update-title` = "A new version of Sendrook is available"; `update-body` = "Sendrook 9.9.9 is available. You have 0.1.0."; `update-notes` chứa notes.
- AC-06.b: ô `update-auto-check` checked = `settings.updates.check`; bỏ chọn → `settings_set` với `updates.check = false`.
- AC-06.c: `update-skip` → 1 lần `settings_set` với `updates.skipped_version = "9.9.9"`, sheet đóng.
- AC-06.d: `update-later` → sheet đóng; 0 `settings_set`, 0 `update_install`.
- AC-06.e: `update-install` → 1 `update_install`; trong lúc tải `update-progress` (`role="progressbar"`) hiện với `aria-valuenow = floor(downloaded*100/total)` khi `total` có (vd 150 000/300 000 → 50), không có `aria-valuenow` khi `total` null; cả 3 nút disabled.
- AC-06.f: biên: `update_install` trả `update.signature_invalid` → `update-error` hiện thông điệp của key `update-signature_invalid` (en), sheet còn mở, `update-install` bật lại.
- AC-06.g: biên: notes rỗng/`null` → không có `update-notes`.
- AC-06.h: biên: `lang=vi` → tiêu đề/nút lấy từ `locales/vi/update.ftl` (khác bản en).
- AC-06.i: cửa sổ `main` khi mount gọi `update_pending()`; trả `UpdateInfo` (sự kiện đã phát trước khi webview nghe) → sheet hiện không cần sự kiện; trả `null` → không sheet. Sheet chỉ được mount trong cửa sổ nhãn `main`.

**AC-07 — "Check for Updates…"**
- AC-07.a: lệnh `update-check` có trong `COMMAND_IDS`, nhãn `palette-cmd-update-check` (en + vi), hiện trong bảng lệnh.
- AC-07.b: menu app (`tests/menu.rs`, dạng item thô): menu đầu đúng thứ tự `Native(About)`, `Command("update-check")`, `Separator`, `Command("open-settings")`, `Separator`, `Native(Quit)` (W9); key `menu-app-check-updates` có en + vi.
- AC-07.c: chạy `update-check` khi `updates.check = false` → `update_check` được gọi 1 lần.
- AC-07.d: kết quả `null` → `update-up-to-date` hiện "Sendrook 0.1.0 is the latest version." (key `update-up-to-date`, `$version` = `commands.appInfo().version`).
- AC-07.e: kết quả `UpdateInfo` → `update-sheet` hiện (như AC-06.a).
- AC-07.f: biên: `update_check` lỗi `update.check_failed` → `update-error` hiện thông điệp key `update-check_failed`.
- AC-07.g: mục menu native hiện đúng chỗ, đúng nhãn trên macOS [manual — menu bar native, script không quan sát được].
- AC-07.h: biên: click menu `update-check` khi cửa sổ đang focus là `workspace-*` → Rust gửi `menu://command {command: "update-check"}` tới cửa sổ `main` (không tới cửa sổ focus) và focus `main` [phần focus: manual — MockRuntime không ghi nhận focus]; trong cửa sổ không phải `main` lệnh `update-check` không có handler → hiện trong bảng lệnh nhưng disabled.

**AC-08 — công tắc Settings**
- AC-08.a: mục Privacy có `settings-update-check` (Switch) checked khi `updates.check = true` (mặc định).
- AC-08.b: gợi ý (key `settings-updates-check-hint`, en) chứa `github.com/dante241/sendrook`.
- AC-08.c: tắt → `settings_set` với `updates.check = false` và `updates.skipped_version` giữ nguyên giá trị cũ.
- AC-08.d: biên: tìm "update" trong ô tìm Settings → mục Privacy còn trong kết quả (`rows` có `settings-updates-check`).
- AC-08.e: biên: `lang=vi` → nhãn lấy từ `locales/vi/settings.ftl`.

**AC-09 — khớp mockup `UpdateAbout`**
- AC-09.a: `python3 tools/fidelity/compare.py --screens update` exit 0: cặp `update-light` ≥ 98 % pixel lệch ≤ 16/255 và SSIM khối ≥ 0.95, ảnh không cũ (src_hash).
- AC-09.b: mask của `update-light` chỉ có `phase` ∈ {`native`, `M13`, `D61`} (`D61` = mask logo app như mọi cặp khác, D27), mỗi mask có `reason`; đúng 2 mask `M13` (nhãn ô kiểm "Check for updates automatically" thay "Install updates automatically"; câu "The command-line tool updates too" bị bỏ), lý do ghi D7.
- AC-09.c: `node tools/fidelity/responsive.js --check` exit 0; `REPORT.md` có 6 hàng `update`/`update-vi` × 3 cỡ với 0 lỗi.
- AC-09.d: biên: fixture `update` có trong `FIXTURE_SCREENS`, bảng `TABLE` (`src/dev/fixture.test.ts`) và `SCREENS` (`tests/acceptance/m4r/fixture.test.ts`), root `update-sheet`, ready ở light.

**AC-10 — cấu hình bundle + dependency**
- AC-10.a: `bundle.targets` = `["app","dmg","msi","appimage","deb"]` (đúng thứ tự, không `rpm`, không `nsis`).
- AC-10.b: `identifier` = `dev.sendrook.app`; không có khoá `version` ở gốc `tauri.conf.json`.
- AC-10.c: `bundle.createUpdaterArtifacts` = true; `plugins.updater.pubkey` giải base64 ra text 2 dòng: dòng 1 bắt đầu `untrusted comment:`, dòng 2 giải base64 ra 42 byte bắt đầu `Ed`.
- AC-10.d: `bundle.windows.wix.upgradeCode` khớp UUID; base config không có `signCommand`, `certificateThumbprint`; `app/src-tauri/tauri.windows-sign.json` chỉ có khoá dưới `bundle.windows`.
- AC-10.e: `publisher`, `homepage` (= URL repo), `category`, `shortDescription`, `copyright` có trong `bundle`.
- AC-10.f: `cargo deny check licenses bans` exit 0; cây phụ thuộc `sendrook-app` (`--target all`) không có `aws-lc-rs`, `openssl-sys`, `native-tls`; test `layering` (`ac22b_banned_crates_absent_from_workspace`) xanh.
- AC-10.g: biên: không file theo dõi nào chứa khoá riêng minisign (dòng đầu dạng "untrusted comment:" theo sau là cụm "rsign encrypted secret key", hoặc nội dung giải base64 của nó).

**AC-11 — entitlements + bản ký ad-hoc**
- AC-11.a: `plutil -lint app/src-tauri/Entitlements.plist` OK; plist có đúng 2 khoá `com.apple.security.cs.allow-jit` = true, `com.apple.security.cs.allow-unsigned-executable-memory` = true; không `com.apple.security.app-sandbox`.
- AC-11.b: `bundle.macOS` = `signingIdentity "-"`, `hardenedRuntime true`, `entitlements "./Entitlements.plist"`; cửa sổ trong `tauri.conf.json`/`tauri.macos.conf.json` giữ nguyên (pin `base_config_…`, `macos_config_…` xanh).
- AC-11.c: bản build cục bộ `target/release/bundle/macos/Sendrook.app`: `codesign -d --entitlements :-` liệt kê 2 khoá; `codesign -dv --verbose=4` có `flags=0x10002(adhoc,runtime)`; `codesign --verify --deep --strict` exit 0 (ghi ở `evidence/codesign.txt`).
- AC-11.d: gọi plugin `examples/plugins/token-auth` trên bản ad-hoc + hardened chạy được (không crash ở lần gọi plugin đầu) [manual — user chạy app thật, như M11B AC-37].
- AC-11.e: dmg ký Developer ID + notarize, mở qua Gatekeeper không cảnh báo [manual — cần chứng chỉ Apple của user, D1].
- AC-11.f: `CI=true pnpm -C app/ui tauri build --bundles app,dmg` (bỏ bước AppleScript Finder) tạo `target/release/bundle/dmg/Sendrook_<ver>_<arch>.dmg`; `hdiutil imageinfo` đọc được; mount chỉ đọc → `Sendrook.app` bên trong qua `codesign --verify --deep --strict` và có 2 entitlement.
- AC-11.g: hợp đồng M11B → M13 tự động: binary test `cargo test -p sendrook-plugin --lib --no-run` ký `codesign -f -s - -o runtime --entitlements app/src-tauri/Entitlements.plist` → chạy filter `runtime::` xanh; đối chứng: cùng binary ký `-f -s - -o runtime` không entitlements → test `runtime::` đỏ (chứng minh entitlement là thứ làm JIT chạy).

**AC-12 — workflow phát hành**
- AC-12.a: `actionlint .github/workflows/release.yml .github/workflows/ci.yml` exit 0.
- AC-12.b: `on.push.tags` = `["v*"]`, có `workflow_dispatch`; `permissions.contents` = `write`.
- AC-12.c: job `app`: matrix 4 hàng (`macos-latest` + `--target aarch64-apple-darwin`, `macos-latest` + `--target x86_64-apple-darwin`, `windows-latest`, `ubuntu-22.04`); step dùng `tauri-apps/tauri-action@v1` với `uploadUpdaterJson: true`, `releaseDraft: true`; env đọc `secrets.TAURI_SIGNING_PRIVATE_KEY`, `secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `secrets.APPLE_CERTIFICATE`, `secrets.APPLE_CERTIFICATE_PASSWORD`, `secrets.APPLE_SIGNING_IDENTITY`, `secrets.APPLE_ID`, `secrets.APPLE_PASSWORD`, `secrets.APPLE_TEAM_ID`.
- AC-12.d: overlay ký Windows (`tauri.windows-sign.json`) chỉ được truyền ở bước có điều kiện secret `WINDOWS_CERTIFICATE` khác rỗng.
- AC-12.e: job `meta` tính `tag = v<[workspace.package].version>` một lần (output `tag`, `workflow_dispatch` không dựa vào `GITHUB_REF_NAME`), chạy `release.py check-tag`; job `app` và `cli` dùng `needs.meta.outputs.tag`; job `cli`: `needs: [meta, app]` (release phải có trước `gh release upload`), 4 target `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`; gọi `tools/release/release.py package` và `gh release upload "<tag>"`.
- AC-12.f: job `homebrew`: `needs: [meta, app, cli]`, chạy `release.py formula`, bước đẩy tap có điều kiện `HOMEBREW_TAP_TOKEN` khác rỗng; overlay Windows truyền bằng đường dẫn `${{ github.workspace }}/app/src-tauri/tauri.windows-sign.json`.
- AC-12.g: `release.py check-tag v0.1.0 --manifest <fixture Cargo.toml version 0.1.0> --package-json <fixture package.json version 0.1.0>` exit 0; bước `check-tag` nằm trong job `meta`.
- AC-12.h: biên (fixture): `check-tag v0.1.0-rc.1` → exit 1, stderr chứa `pre-release`; `check-tag v0.2.0` (manifest 0.1.0) → exit 1, stderr chứa `v0.2.0` và `0.1.0`; `check-tag 0.1.0` (thiếu `v`) → exit 1; `package.json` 0.0.9 khác manifest 0.1.0 → exit 1, stderr chứa `package.json`.
- AC-12.i: workflow chạy thật trên GitHub từ tag → bản nháp Release có đủ asset 3 OS + `latest.json` [manual — cần push + secret]; msi ký + SmartScreen [manual — chứng chỉ Windows]; AppImage/deb cài và chạy trên Linux thật [manual — máy Linux thật].

**AC-13 — gói CLI**
- AC-13.a: `package --target aarch64-apple-darwin --version 0.1.0` → `sendrook-0.1.0-aarch64-apple-darwin.tar.gz` gồm đúng `sendrook` (mode có bit x), `LICENSE-MIT`, `LICENSE-APACHE` ở gốc archive.
- AC-13.b: `sendrook-0.1.0-aarch64-apple-darwin.tar.gz.sha256` = 1 dòng `<64 hex>  sendrook-0.1.0-aarch64-apple-darwin.tar.gz`, hash = `shasum -a 256` của archive.
- AC-13.c: biên: `--target x86_64-pc-windows-msvc` → `sendrook-0.1.0-x86_64-pc-windows-msvc.zip` chứa `sendrook.exe` + 2 license, và `.zip.sha256`.
- AC-13.d: biên: `--bin /nope/sendrook` → exit 1, stderr nêu `/nope/sendrook`; không file nào được tạo.
- AC-13.e: `cargo build --release -p sendrook-cli` → `target/release/sendrook --version` in `sendrook 0.1.0` (AR-110: cùng số với app).

**AC-14 — formula Homebrew**
- AC-14.a: formula sinh ra có `class Sendrook < Formula`, `desc`, `homepage "https://github.com/dante241/sendrook"`, không có dòng `version` (Homebrew lấy phiên bản từ URL; `brew audit --strict` chê dòng thừa, D29), `license any_of: ["MIT", "Apache-2.0"]`.
- AC-14.b: 3 cặp url/sha256: macOS arm (`aarch64-apple-darwin`), macOS intel (`x86_64-apple-darwin`), linux intel (`x86_64-unknown-linux-gnu`), url dạng `https://github.com/dante241/sendrook/releases/download/v0.1.0/sendrook-0.1.0-<target>.tar.gz`, sha256 = hash trong file `.sha256` tương ứng.
- AC-14.c: `def install` cài `bin.install "sendrook"`; `test do` gọi `system bin/"sendrook", "--version"`.
- AC-14.d: biên: thiếu `.sha256` của `x86_64-apple-darwin` → exit 1, stderr nêu target; hash 63 ký tự → exit 1 nêu file.
- AC-14.e: `brew style` + `brew audit --strict --formula sendrookgate/scratch/sendrook` trên formula sinh ra trong tap nháp `sendrookgate/scratch` (`--no-git`) exit 0 (`brew style` cần mạng một lần để tải gem rubocop).
- AC-14.f: repo `dante241/homebrew-tap` + token, `brew audit --new --online --formula dante241/tap/sendrook` và `brew install dante241/tap/sendrook` từ asset đã phát hành [manual — repo ngoài + credential + bản phát hành thật].

**AC-15 — repo URL + cargo install**
- AC-15.a: `cargo metadata --no-deps`: mọi package workspace có `repository = "https://github.com/dante241/sendrook"` và `homepage` không rỗng.
- AC-15.b: biên: `git grep -n 'github.com/sendrook/sendrook' -- . ':!agents/'` không có kết quả (tài liệu planning trong `agents/` được trích chuỗi cũ).
- AC-15.c: `cargo install --locked --path crates/cli --root <tmp>` exit 0; `<tmp>/bin/sendrook --version` = `sendrook 0.1.0`.
- AC-15.d: `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked` sau push [manual — cần repo đã push, mạng thật].

**AC-16 — tài liệu phát hành** (verify-only)
- AC-16.a: mọi tên `secrets.X` trong `release.yml` (trừ `GITHUB_TOKEN`) xuất hiện trong `RELEASING.md`.
- AC-16.b: `RELEASING.md` có cảnh báo mất khoá riêng updater (chuỗi `TAURI_SIGNING_PRIVATE_KEY` cạnh câu "lost"/"mất") và quy trình: sửa `[workspace.package].version` + `app/ui/package.json` `version` → `cargo update -w` → commit cả `Cargo.lock` → tag `vX.Y.Z` → bản nháp → publish.
- AC-16.c: `docs/knowledge/flows/release.md` và `docs/knowledge/flows/app-update.md` tồn tại, `INDEX.md` trỏ tới cả hai; `modules/app.md` có mục updater.
- AC-16.d: `CHANGELOG.md` mục Unreleased có dòng updater, gói 3 OS, phân phối CLI.
- AC-16.e: `README.md`: dòng trạng thái mới + mục cài đặt có tải app từ GitHub Releases, `brew install dante241/tap/sendrook`, `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked`; `docs/knowledge/modules/plugin.md` trỏ tới `app/src-tauri/Entitlements.plist` (JIT, D4).

**AC-17 — audit secret trước lần push đầu** (verify-only)
- AC-17.a: `gitleaks git --redact --no-banner .` exit 0 (toàn lịch sử).
- AC-17.b: `git ls-files` không có `*.key`, `.env`, `.env.*` (trừ `.env.example`), `.omp/mcp.json`, `.mcp.json`; mọi phát hiện của gitleaks là fixture test đã biết, bỏ qua bằng fingerprint trong `.gitleaksignore`, mỗi fingerprint có lý do ở `evidence/secret-audit.md`; secret thật trong lịch sử → BLOCK, hỏi user (viết lại lịch sử là phá huỷ), không bao giờ allowlist. Biên: nội dung `~/.tauri/sendrook.key` (khoá phát hành thật) không có trong file theo dõi nào.
- AC-17.c: `evidence/secret-audit.md` ghi lệnh, số file quét, kết quả, mục allowlist + lý do, thông tin nội bộ không bí mật đi kèm (đường dẫn máy, email commit).
- AC-17.d: push đầu lên `https://github.com/dante241/sendrook` ĐÃ xảy ra (user duyệt 2026-12-21) sau audit lịch sử trước push: chỉ thấy fixture (AKIA…EXAMPLE, khoá RFC 7515, cert test tự sinh, `sk_live` giả trong fixture UI) — T15 ghi bằng chứng này vào `evidence/secret-audit.md`; các push sau TZ theo cùng audit [manual — credential GitHub].

### Luật trích (nguyên văn mọi mã luật ở cột Nguồn)

- AR-60: "Type TypeScript **sinh tự động** từ type Rust (`specta` + `tauri-specta`). Cấm viết tay interface TS trùng với struct Rust. CI fail nếu bindings đã sinh lệch với code." — ARCHITECTURE.md §8
- AR-61: "Lệnh Tauri đặt tên `<domain>_<verb>` (`workspace_open`, `request_send`, `request_cancel`, `env_select`…). Mỗi lệnh là wrapper mỏng ≤ ~20 dòng gọi engine." — ARCHITECTURE.md §8
- AR-72: "Log bằng `tracing`, ghi file local xoay vòng trong app-data. **Không telemetry.** Log không bao giờ chứa giá trị secret, header `Authorization`/`Cookie`, hay body (chỉ kích thước)." — ARCHITECTURE.md §9
- AR-101: "Test HTTP chạy với server local dựng trong test (axum/hyper), **không gọi internet**. TLS test dùng cert tự ký sinh bằng `rcgen`." — ARCHITECTURE.md §12
- AR-103: "CI chạy macOS + Windows + Linux. Đường dẫn file luôn dùng `Path`, không nối chuỗi `/`." — ARCHITECTURE.md §12
- AR-110: "App và CLI theo SemVer, chung số phiên bản. `format_version` của workspace đánh riêng, chỉ tăng khi đổi định dạng file không tương thích ngược." — ARCHITECTURE.md §14
- AR-111: "Commit theo Conventional Commits, tiếng Anh. CHANGELOG cập nhật mỗi thay đổi user thấy được." — ARCHITECTURE.md §14
- AR-112: "License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI." — ARCHITECTURE.md §14
- AR-121: "**Một nguồn bản dịch: Project Fluent (`.ftl`)** ở `locales/<lang>/*.ftl` (vd `locales/vi/app.ftl`, `locales/en/errors.ftl`). Rust (CLI) dùng `fluent-bundle`; frontend dùng `@fluent/bundle` đọc **cùng file**. Fluent xử lý số nhiều, giống/giới, biến — không ghép chuỗi bằng tay." — ARCHITECTURE.md §15
- AR-122: "Key dịch: mã lỗi/cảnh báo dùng nguyên `code` (`http-timeout` sau khi đổi `.`→`-` theo cú pháp Fluent); chuỗi UI dùng `<màn-hình>-<phần>-<ý>` (vd `sidebar-request-new`). Cấm chuỗi hiển thị viết cứng trong component Svelte/Rust (lint trong CI: không literal hiển thị ngoài file `.ftl`)." — ARCHITECTURE.md §15
- AR-123: "Thiếu bản dịch → rơi về `en`, rồi về `code`; không bao giờ hiện chuỗi rỗng. CI kiểm mọi key có ở `en` thì cũng có ở `vi` (báo key thiếu/thừa)." — ARCHITECTURE.md §15
- Luật nền (không ở cột Nguồn, áp cho mọi task): AR-01 lớp (L6b composition root `app/src-tauri`, `cli`; `sendrook-test-support` chỉ là dev-dependency; phụ thuộc chỉ đi vào trong); AR-03 ("app và cli được phụ thuộc engine, các crate L5 chúng dùng, và `platform`… không gọi thẳng `http`/`workspace`/`storage`/`process`"); rule `rust-composition-root` (lệnh Tauri mỏng, `<domain>_<verb>`, `#[specta::specta]`); rule `rust-crate-manifest`; cấm `static` thay đổi được (trạng thái updater nằm trong managed state của Tauri).

### Chuyển phase (mã của phase này nhưng không có AC ở đây)

| Mã | Chuyển sang | Lý do |
|----|-------------|-------|
| — | — | UC25 phủ hết bằng AC-01..AC-17; phần cần credential/mạng thật là mệnh đề `[manual]` (NEEDS-CONFIRM ở ship), không chuyển phase. Thông báo OS trong mockup `UpdateAbout` là monitor UC63 (M6B, đã xong), không thuộc M13. |

## Hợp đồng chung (mọi task + test nghiệm thu được bám; đổi → báo orchestrator)

**Model (`sendrook-model`, `crates/model/src/update.rs`, re-export ở `lib.rs`)**
- `pub struct UpdateSettings { pub check: bool, pub skipped_version: Option<String> }` — serde snake_case (`check`, `skipped_version`), `#[serde(default)]`, specta; `Default` = `{check: true, skipped_version: None}`; `pub fn is_default(&self) -> bool`.
- `pub const UPDATE_CHECK_INTERVAL_MS: i64 = 86_400_000;`
- `impl UpdateSettings { pub fn check_due(&self, last_check_ms: Option<i64>, now_ms: i64) -> bool; pub fn offers(&self, version: &str) -> bool }` (AC-01).
- `UserSettings.updates: UpdateSettings` — khoá serde `updates`, `#[serde(default, skip_serializing_if = "UpdateSettings::is_default")]`; TS `UserSettings.updates: UpdateSettings`.

**Mã lỗi (`sendrook-engine` `EngineError`, `ERROR_CODES`, `locales/{en,vi}/errors.ftl`)**
- `UpdateCheckFailed { reason: String }` → `update.check_failed` (detail `reason`); `UpdateNotPending` → `update.not_pending`; `UpdateInstallFailed { reason: String }` → `update.install_failed` (detail `reason`); `UpdateSignatureInvalid` → `update.signature_invalid`. Key Fluent: `update-check_failed`, `update-not_pending`, `update-install_failed`, `update-signature_invalid`.

**App (`sendrook-app`)**
- Plugin `tauri_plugin_updater::Builder::new().build()` đăng ký trong `.setup` của `build_app_with` chỉ khi `app.config().plugins.0` có khoá `"updater"` (tauri đưa `Null` khi thiếu, `Config` của plugin đòi `pubkey` → build lỗi ở 9 file test dùng `mock_context(noop_assets())`); không có config → `update_check`/`update_install` trả `update.check_failed`, `update_pending` trả `null`, không bao giờ gọi `state::<UpdaterState>()` khi plugin vắng; không quyền JS `updater:`; endpoint lấy từ cấu hình (`app.updater()`), code sản phẩm không gọi `.endpoints(`.
- `pub mod update` (`app/src-tauri/src/update.rs`):
  - `pub const UPDATE_AVAILABLE: &str = "update://available";` payload `UpdateInfo`, gửi tới cửa sổ nhãn `main` (`emit_to`).
  - `pub fn check_on_launch<R: Runtime>(app: &AppHandle<R>) -> tauri::async_runtime::JoinHandle<()>` — đọc `updates` + `<data_dir>/update-check.json`; khi `check_due` → ghi mốc trước khi gửi, kiểm, nếu có bản mới và `offers(version)` → giữ làm bản chờ (managed state) rồi gửi `update://available`; lỗi chỉ log `tracing` (không telemetry, không hiện). Chỉ `run()` gọi nó; test gọi trực tiếp.
  - File mốc: `<data_dir>/update-check.json` = `{"last_check_ms": <i64 ms Unix>}` (ghi nguyên tử: file tạm + rename); thiếu/hỏng → coi như chưa kiểm.
  - `pub struct InstallOverride(pub Box<dyn Fn(Vec<u8>) -> Result<(), String> + Send + Sync>);` — managed state; có → `update_install` gọi hook với byte đã tải và đã kiểm chữ ký thay cho cài + `AppHandle::restart`.
  - `pub struct UpdateInfo { pub version: String, pub current_version: String, pub notes: Option<String>, pub date: Option<String> }` (Serialize + specta, snake_case).
  - `pub struct UpdateProgress { pub downloaded: u64, pub total: Option<u64> }` (Serialize + Clone + specta).
- Lệnh (`app/src-tauri/src/commands/update.rs`, mỏng ≤ 20 dòng, gọi `update::*`):
  - `update_check() -> Result<Option<UpdateInfo>, ErrorInfo>` — kiểm ngay, bỏ qua công tắc, mốc 24 h và `skipped_version`; không ghi mốc; giữ bản tìm được trong managed state (bản chờ). TS `commands.updateCheck()`.
  - `update_install(on_progress: tauri::ipc::Channel<UpdateProgress>) -> Result<(), ErrorInfo>` — tải bản chờ (từ `update_check` hoặc `check_on_launch`; `Update::download` kiểm chữ ký), gửi tiến độ, rồi `install` + `restart` (hoặc `InstallOverride`). TS `commands.updateInstall(onProgress)`.
  - `update_pending() -> Option<UpdateInfo>` — bản chờ hiện có (không gọi mạng). TS `commands.updatePending()`.
  - Số quyền pin 199 → 202 (3 lệnh mới) ở `app/src-tauri/tests/contract.rs`, `tests/bindings.rs`, `tests/acceptance_m5a/m8b/ipc.rs`, `tests/acceptance_m5a/m9b/ipc.rs` (cả 4 trong `[file:]` của T6).
  - `capabilities/default.json` có `allow-update-check`, `allow-update-install`, `allow-update-pending`; `contract.rs` thêm `M13_COMMANDS = ["update_check", "update_install", "update_pending"]` + `M13_SIGNATURES` vào chuỗi `all_commands()` và `main_window_commands()`; pin số quyền 199 → 202 ở `tests/contract.rs`, `tests/bindings.rs`, `tests/acceptance_m5a/m8b/ipc.rs`, `tests/acceptance_m5a/m9b/ipc.rs`.
- Test cấu hình updater qua context: `ctx.config_mut().plugins.0.insert("updater".into(), json!({"pubkey": key.pubkey(), "endpoints": [server.url("latest.json")], "dangerousInsecureTransportProtocol": true}))`; app test luôn là `ReleaseOnDrop`.

**Test support (`sendrook-test-support`, `crates/test-support/src/update.rs`, `pub mod update`)**
- `UpdateKey::generate() -> UpdateKey`; `UpdateKey::pubkey(&self) -> String` (base64 của text `.key.pub`, dạng `plugins.updater.pubkey` nhận); `UpdateKey::sign(&self, bytes: &[u8]) -> String` (base64 của text `.sig`, dạng trường `signature` của `latest.json`).
- `UpdateServer::start() -> UpdateServer` (async, hyper trên `127.0.0.1:0`); `set(&self, path: &str, status: u16, body: Vec<u8>)`; `url(&self, path: &str) -> String` (`http://127.0.0.1:<port>/<path>`); `requests(&self) -> Vec<RecordedRequest>`; `RecordedRequest { method: String, path: String, query: Option<String>, headers: Vec<(String, String)>, body_len: usize }` (tên header chữ thường).
- `latest_json(version: &str, notes: Option<&str>, url: &str, signature: &str) -> serde_json::Value` (đủ khoá `version`, `notes`, `pub_date`, `platforms` với khoá `platform_key()`); `platform_key() -> String` (`darwin-aarch64`, `darwin-x86_64`, `linux-x86_64`, `windows-x86_64` theo máy chạy).

**UI (`app/ui`)**
- Lệnh `update-check` trong `CommandId`/`COMMAND_IDS` (`lib/commands.ts`), nhãn `palette-cmd-update-check` và `shortcuts-cmd-update-check` (en + vi); handler đăng ký ở `App.svelte` chỉ trong cửa sổ nhãn `main` (cửa sổ khác: listed nhưng disabled).
- Menu app (`menu.rs` `BAR`): `Native(About)`, `Command("update-check", "menu-app-check-updates")`, Separator, `Command("open-settings", …)`, Separator, `Native(Quit)`. `menu-app-check-updates` = en "Check for Updates…", vi "Kiểm tra cập nhật…". `on_menu_event` xử lý riêng id `update-check`: gửi `menu://command {command: "update-check"}` tới cửa sổ `main` và focus nó (không tới cửa sổ đang focus).
- Store `lib/stores/update.ts`: `startUpdateListener(): () => void` (gọi `commands.updatePending()` một lần khi bắt đầu, rồi nghe `update://available`), `checkNow(): Promise<void>`, `installUpdate(): Promise<void>`, `skipVersion(): Promise<void>`, `remindLater(): void`; trạng thái `phase` ∈ `idle | checking | available | up-to-date | downloading | error`.
- Sheet `lib/components/update/UpdateSheet.svelte` (kit `Sheet`, `AppIcon`, `Check`, `Button`, `Alert`) chỉ mount trong cửa sổ nhãn `main`; `update-progress` có `role="progressbar"`, `aria-valuenow = floor(downloaded*100/total)` khi `total` có, không `aria-valuenow` khi null; câu "up to date" dùng `$version` = `commands.appInfo().version`; testid: `update-sheet`, `update-title`, `update-body`, `update-notes`, `update-auto-check`, `update-skip`, `update-later`, `update-install`, `update-progress`, `update-up-to-date`, `update-error`.
- `locales/{en,vi}/update.ftl` key: `update-title`, `update-body` (`{ $version }`, `{ $current }`), `update-notes`, `update-auto-check`, `update-skip`, `update-later`, `update-install`, `update-checking`, `update-downloading`, `update-up-to-date` (`{ $version }`), `update-ok`. en: "A new version of Sendrook is available" / "Sendrook { $version } is available. You have { $current }." / "Release notes" / "Check for updates automatically" / "Skip This Version" / "Remind Me Later" / "Install and Relaunch" / "Sendrook { $version } is the latest version.".
- Settings: Switch `settings-update-check` trong mục `privacy`, key `settings-updates-check` ("Check for updates automatically"), `settings-updates-check-hint`; `SECTIONS` privacy `rows` thêm `settings-updates-check`.
- Fixture `update` (`src/dev/screens/update.ts`, root `update-sheet`, dữ liệu mockup: version `[NEW VERSION]`, current `[VERSION]`, notes như mockup); cặp `update-light` trong `tools/fidelity/screens.json` (`artboard: "tools/fidelity/refs/UpdateAbout.png"`); `responsive.js` `SCREENS` thêm `update` (en) và `update-vi`.

**Đóng gói (`app/src-tauri`)**
- `tauri.conf.json`: `bundle.targets` (AC-10.a), `createUpdaterArtifacts: true`, `publisher "Sendrook"`, `homepage`, `category "DeveloperTool"`, `shortDescription`, `copyright`, `macOS {signingIdentity: "-", hardenedRuntime: true, entitlements: "./Entitlements.plist", minimumSystemVersion}`, `windows {digestAlgorithm: "sha256", wix: {upgradeCode: <UUID cố định>}}`, `linux.deb` (depends webkit), `plugins.updater {pubkey, endpoints: [URL D3]}`.
- `app/src-tauri/Entitlements.plist` (AC-11.a); `app/src-tauri/tauri.windows-sign.json` = `{"bundle":{"windows":{"certificateThumbprint":"__WINDOWS_CERTIFICATE_THUMBPRINT__","timestampUrl":"http://timestamp.digicert.com","digestAlgorithm":"sha256"}}}` (workflow thay placeholder khi secret có).
- Build cục bộ: `CI=true pnpm -C app/ui tauri build --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":false}}'` (không `--target`; `CI=true` bỏ bước AppleScript Finder của dmg).
- Mọi manifest (`crates/*/Cargo.toml`, `app/src-tauri/Cargo.toml`) có `homepage.workspace = true`; `deny.toml` chỉ thêm ngoại lệ kèm lý do viết ra.

**Công cụ phát hành (`tools/release/release.py`, python3 stdlib)**
- `release.py check-tag <TAG> [--manifest <Cargo.toml>] [--package-json <package.json>]` (mặc định `Cargo.toml` gốc, `app/ui/package.json`) — exit 0 khi `TAG` = `v` + `[workspace.package].version`, version không pre-release và bằng `version` của `package.json`; sai → exit 1, stderr nêu lý do (`pre-release` / tag và version / `package.json`).
- `release.py package --target <TRIPLE> --version <V> --bin <PATH> --out <DIR>` — tạo `sendrook-<V>-<TRIPLE>.tar.gz` (`.zip` cho `*-windows-*`, binary `sendrook.exe`) gồm binary + `LICENSE-MIT` + `LICENSE-APACHE`, và `<archive>.sha256` (`<hex>  <archive>`); in đường dẫn archive.
- `release.py formula --version <V> --sha-dir <DIR> --out <FILE> [--repo dante241/sendrook]` — đọc `sendrook-<V>-<target>.tar.gz.sha256` cho 3 target Homebrew, ghi formula (AC-14).
- Workflow: `.github/workflows/release.yml` (AC-12): job `meta` (output `tag`), `app` (`needs: meta`), `cli` (`needs: [meta, app]`), `homebrew` (`needs: [meta, app, cli]`); overlay Windows `${{ github.workspace }}/app/src-tauri/tauri.windows-sign.json`; secret: `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`, `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD`, `HOMEBREW_TAP_TOKEN`.

**Test nghiệm thu (T0)**: Rust `app/src-tauri/tests/acceptance_m5a/m13/` (module `settings`, `launch`, `privacy`, `check`, `install`, `distribution`) chạy `cargo test -p sendrook-app --features acceptance --test acceptance m13::`; UI `app/ui/tests/acceptance/m13/`; công cụ `tools/release/test_acceptance.py` (`python3 -m unittest`, được dùng PyYAML để đọc workflow).

## Decisions

| D | Quyết định | Ai quyết |
|---|-----------|----------|
| D1 | Chưa có Apple Developer ID / chứng chỉ Windows. Cấu hình ký đầy đủ + workflow phát hành đọc GitHub secrets; bản macOS cục bộ ký ad-hoc (`signingIdentity: "-"`, hardened runtime bật). Ký Developer ID thật + notarize + ký Windows = NEEDS-CONFIRM (manual, cần credential). | user 2026-12-21 |
| D2 | Repo GitHub https://github.com/dante241/sendrook (public, rỗng). `[workspace.package].repository` → URL đó (+ `homepage`). Lần push đầu lên repo public chỉ xảy ra ở go sau audit secret staged (skill `first-push-secret-audit`) và OK rõ ràng của user ở gate 2; chạy workflow phát hành thật (tag → build 3 OS → GitHub Release) = bằng chứng [manual] sau push. | user 2026-12-21 |
| D3 | Kiểm cập nhật tự động khi mở app tối đa 1 lần/24 h, công tắc trong Settings để tắt (mặc định bật, mục Privacy), chỉ tải khi user bấm cài, URL duy nhất được gọi là `https://github.com/dante241/sendrook/releases/latest/download/latest.json`; không gửi dữ liệu nào khác. | user 2026-12-21 |
| D4 | Giữ wasmtime Cranelift JIT; plist entitlements macOS có `com.apple.security.cs.allow-jit` + `com.apple.security.cs.allow-unsigned-executable-memory`. Đóng contract ROADMAP M11B → M13 / USER-REVIEW M11B NC1. | user 2026-12-21 |
| D5 | Phân phối CLI = binary theo target trên GitHub Releases (+ sha256) + formula Homebrew trong tap `dante241/homebrew-tap` sinh bằng script từ file sha256 của release + `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked`; không publish crates.io. Tạo repo tap + token = NEEDS-CONFIRM (bên ngoài). | user 2026-12-21 |
| D6 | Updater = `tauri-plugin-updater` 2.14 (mặc định rustls-tls/ring; không bao giờ native-tls) gọi chỉ từ lệnh Rust (không quyền updater JS): `update_check` (giữ bản chờ trong managed state) và `update_install` (`download_and_install` với tiến độ qua `ipc::Channel`, rồi `AppHandle::restart`). Luật đến hạn (công tắc tắt / kiểm < 24 h / bản đã bỏ qua) là hàm thuần, test không cần mạng. | auto |
| D7 | UI update = sheet trong cửa sổ main, không thêm loại cửa sổ (loại cửa sổ mới đổi bộ file capability đã pin). Theo mockup `UpdateAbout` với 2 thay đổi chữ do quyết định buộc: ô kiểm đọc "Check for updates automatically" gắn với setting D3 (mockup: "Install updates automatically"), bỏ câu "The command-line tool updates too" (CLI phát hành riêng) — cả hai được mask trong cặp fidelity với lý do phase. Nút: Skip This Version (lưu bản bỏ qua; bản đó không được mời lại), Remind Me Later (đóng; lần kiểm đến hạn sau tối đa 24 h), Install and Relaunch (tải + cài + khởi động lại). Thêm mục menu app / lệnh "Check for Updates…" kiểm ngay bất kể công tắc, hiện trạng thái "up to date" / lỗi (component kit; không mockup → test DOM tự động, không fidelity). | auto |
| D8 | Bundle targets `["app","dmg","msi","appimage","deb"]` (bỏ rpm/nsis); giữ identifier `dev.sendrook.app` (data dir phụ thuộc nó); `createUpdaterArtifacts: true` với `plugins.updater.pubkey` = khoá công khai minisign commit trong config; khoá riêng chỉ ở CI secret `TAURI_SIGNING_PRIVATE_KEY` (+ password); build cục bộ truyền `--config '{"bundle":{"createUpdaterArtifacts":false}}'` hoặc khoá dùng-một-lần. Ký Windows nằm trong overlay cấu hình chỉ dành cho CI, chỉ áp khi secret có; cố định `wix.upgradeCode` UUID ngay. Phát hành dùng tag `x.y.z` thường (msi từ chối pre-release). | auto |
| D9 | Test HTTP updater với server local (AR-101): app test nhận cấu hình plugin `dangerousInsecureTransportProtocol: true` qua mock context chỉ dành cho test (build release từ chối endpoint http, và CI chạy `cargo test --release`); `latest.json` ký bằng khoá test dùng-một-lần sinh trong test (crate `minisign` nếu `cargo deny` cho phép, nếu không thì cặp khoá test cố định commit dưới fixtures của test kèm comment nói nó không ký gì thật). | auto |
| D10 | Workflow `.github/workflows/release.yml` trên tag `v*` + `workflow_dispatch`: job `app` matrix (macos aarch64, macos x86_64, windows, ubuntu-22.04) qua `tauri-apps/tauri-action@v1` (`uploadUpdaterJson: true`, release nháp); job `cli` matrix build `sendrook` theo target (aarch64/x86_64 apple-darwin, x86_64 linux-gnu, x86_64 windows-msvc) → `sendrook-<ver>-<target>.tar.gz|zip` + `.sha256` upload bằng `gh release upload`; job `homebrew` sinh formula và đẩy lên tap khi `HOMEBREW_TAP_TOKEN` có. Kiểm cục bộ: `actionlint` (cài qua brew trong task nếu thiếu) trên cả 2 workflow; test script cho bộ sinh formula; `brew style` + `brew audit --new --formula` trên formula sinh ra trong tap nháp `--no-git`. | auto |
| D11 | Tài liệu: `docs/knowledge` (flow/module mới cho release + updater), `RELEASING.md` ở gốc (ngắn) liệt kê secret (APPLE_*, TAURI_SIGNING_*, ký Windows, HOMEBREW_TAP_TOKEN), cảnh báo mất khoá và quy trình tag; CHANGELOG (Unreleased). | auto |
| D12 | Plugin updater chỉ đăng ký trong `.setup` khi config có `plugins.updater`; thiếu → lệnh update trả `update.check_failed`, `update_pending` trả `null`, không panic. | auto, plan-review 1 |
| D13 | Lần kiểm khi mở app giữ bản tìm được làm bản chờ; lệnh thứ ba `update_pending() -> Option<UpdateInfo>` cho `main` lấy khi mount (sự kiện có thể tới trước khi webview nghe); sự kiện vẫn là push trực tiếp. Thay W5. | auto, plan-review 1 |
| D14 | Menu `update-check` được Rust xử lý riêng: gửi tới cửa sổ `main` và focus nó; sheet chỉ mount trong `main`; handler UI chỉ đăng ký ở `main`. | auto, plan-review 1 |
| D15 | dmg build tự động bằng `CI=true` (bỏ AppleScript Finder) trong T13; gate kiểm `hdiutil imageinfo` + chữ ký app trong dmg. | auto, plan-review 1 |
| D16 | Hợp đồng M11B → M13 chứng minh tự động: binary test `sendrook-plugin` ký hardened runtime + `Entitlements.plist` chạy `runtime::` xanh; đối chứng không entitlements đỏ. Gọi plugin trong app thật vẫn [manual]. | auto, plan-review 1 |
| D17 | Workflow: job `meta` tính tag `v<version>` một lần cho mọi job; `cli` cần `app` (release phải có trước upload). | auto, plan-review 1 |
| D18 | `check-tag` nhận `--manifest`/`--package-json` (test dùng fixture) và đòi `app/ui/package.json` cùng version; bump version = workspace + `package.json` + `cargo update -w` + commit `Cargo.lock`. | auto, plan-review 1 |
| D19 | `homepage.workspace = true` thêm vào mọi manifest package. | auto, plan-review 1 |
| D20 | Đĩa còn ~11 GB (build-dir 64 GB): task T16 đo `df`, chỉ giải phóng (vd `cargo clean --profile release` của build-dir) khi user duyệt, tới ≥ 30 GB trống; không duyệt → NEEDS-CONFIRM, T13/TZ chờ. | auto, plan-review 1 |
| D21 | Audit secret: fixture đã biết bỏ qua bằng fingerprint trong `.gitleaksignore` (mỗi cái có lý do); secret thật trong lịch sử = BLOCK + hỏi user, không allowlist. Push đầu đã xảy ra (user duyệt) → ghi bằng chứng. | auto, plan-review 1 |
| D22 | Gate formula: `brew style` + `brew audit --strict --formula` (không `--new`, vì nó kéo `--online`); `--new --online` sang mệnh đề manual sau phát hành thật. | auto, plan-review 1 |
| D23 | Spec red của từng task chỉ gồm mệnh đề task đó gánh khi AC dùng chung nhiều task (T3: AC-03.a, AC-10, AC-11.a-b, AC-15; T5: AC-07.a,b,h; T6: AC-02, AC-03.b-d, AC-04 trừ e, AC-05; T8: AC-06, AC-07.c-f; T11: AC-12.g phần release.py, AC-12.h, AC-13.a-d, AC-14.a-d); phần focus `main` của AC-07.h là manual (MockRuntime không ghi focus). | auto, go |
| D24 | `sendrook_app::update::install(app, on_progress: Channel<UpdateProgress>)` là hàm công khai; `update_install` chỉ gọi nó — để test tiến độ (AC-05.b) quan sát được channel mà MockRuntime giấu qua IPC. | auto, go |
| D25 | Thay đăng ký plugin trong `.setup` (D12): bọc `update::OptionalUpdater` luôn được thêm vào builder, tự bỏ qua khởi tạo khi thiếu `plugins.updater` — `.setup` không chạy trên MockRuntime nên test sẽ panic vì thiếu state; hành vi người dùng như D12 (thiếu cấu hình → `update.check_failed`, không panic). | auto, go |
| D27 | Cặp `update-light` thêm mask logo `phase: "D61"` (logo app đổi sau artboard, quy ước của mọi cặp có logo từ M4R D61). Không có nó icon 64 px đã 4 352 px lệch > ngân sách 2 % (3 787); ngoài icon cặp đạt ~99,5 %. AC-09.b nới tập phase thêm `D61`. | auto, go |
| D28 | Verify của T13 bỏ mệnh đề đối chứng "signed without entitlements: fail" (W11: máy tắt SIP nên đối chứng luôn xanh); evidence ghi kết quả thật kèm phép thử chương trình C. | auto, go |
| D30 | Job `meta` khi chạy do push tag còn `check-tag` chính tag được push (env `PUSHED_TAG` chỉ khác rỗng khi `github.ref_type == 'tag'`); output `tag` vẫn tính từ `[workspace.package].version`, `workflow_dispatch` không dựa vào ref. `tauriScript: pnpm -C ui tauri` vì tauri-action chạy script trong `projectPath` (`app`). Test AC-12.e bỏ cấm `github.ref_name` tuyệt đối, chỉ đòi nó không vào output. | auto, ship |
| D29 | Formula không ghi `version "X"`: Homebrew đọc phiên bản từ URL bản phát hành và `brew audit --strict` (AC-14.e) báo dòng đó thừa, mâu thuẫn với AC-14.a cũ. AC-14.a đổi thành "không có dòng `version`"; URL vẫn mang `vX.Y.Z`. | auto, go |
| D26 | Test đỏ của T9 chỉ kiểm cấu hình. Ba phần được kiểm ngoài test đỏ, bằng chứng ở T10/cổng: mask M13 nào che vùng nào (AC-09.b, heatmap `compare.py --screens update`); `update`/`update-vi` trong danh sách của `responsive.js` (AC-09.c, `responsive.js --check`); hàng `TABLE` (AC-09.d, đã pin bởi chính `fixture.test.ts`). Lý do: auditor lần lượt chê cả cách assert nguyên văn lẫn cách bỏ nó. | auto, go |

## NEEDS-CONFIRM (trình gate 2)

Ngoài (cần credential / máy thật, mệnh đề `[manual]`): notarize dmg bằng Developer ID + mở qua Gatekeeper (AC-11.e); msi ký + SmartScreen; cài AppImage/deb trên Linux thật; chạy workflow phát hành thật trên GitHub (AC-12.i); repo tap `dante241/homebrew-tap` + `HOMEBREW_TAP_TOKEN` + `brew install` từ asset đã phát hành + `brew audit --new --online` (AC-14.f); gọi plugin WASM trong app thật bản ad-hoc + hardened runtime (AC-11.d); menu native nhìn đúng (AC-07.g); cập nhật thật vX → vY (AC-05.g); `cargo install --git` sau phát hành (AC-15.d); dọn đĩa cho T16 (D20, cần user duyệt).

Mặc định plan tự chọn (user xác nhận hoặc sửa ở gate 2):
- W1: kiểm thủ công ("Check for Updates…") vẫn mời cả bản user đã Skip; chỉ kiểm tự động bỏ qua bản đó.
- W2: mốc kiểm được ghi khi kiểm tự động bắt đầu, nên một lần kiểm lỗi (500, mạng) cũng chờ 24 h.
- W3: mốc kiểm nằm ở `<data_dir>/update-check.json`, không trong `UserSettings` (tránh `settings://changed` tới mọi cửa sổ).
- W4: chỉ `run()` khởi động lần kiểm khi mở app; app test dựng bằng `build_app_with` không bao giờ ra internet.
- W5 (sửa ở plan-review 1, D13/D14): bản tìm được giữ làm bản chờ trong managed state; `update://available` chỉ là push sống tới cửa sổ `main`; `main` gọi `update_pending()` khi mount để không lỡ sự kiện phát trước khi webview nghe; "Check for Updates…" từ cửa sổ khác được Rust chuyển tới `main` và focus `main`.
- W6: release notes hiện dạng chữ an toàn (gạch đầu dòng, dòng đậm), không render HTML.
- W7: ký Windows dùng luồng `.pfx` + thumbprint (secret `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD`) trong overlay chỉ CI.
- W8 (sửa ở plan-review 1): go sinh khoá phát hành ngoài repo không prompt: tạo `~/.tauri/sendrook.key.password` ngẫu nhiên mode 600 trước, rồi `pnpm -C app/ui tauri signer generate -w ~/.tauri/sendrook.key -p "$(cat ~/.tauri/sendrook.key.password)"`. Ghi chú gate 2: user chuyển password vào password manager, sao lưu khoá, rồi đưa khoá + password vào GitHub secrets `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`; mất khoá = app đã cài hết nhận cập nhật.
- W9: thứ tự menu app: About, separator, Check for Updates…, Settings…, separator, Quit (AC-07.b pin cả separator).
- W11 (go): nửa đối chứng của AC-11.g (binary ký không entitlements → `runtime::` đỏ) không chứng được trên máy này vì SIP đang tắt (`csrutil status`), macOS không ép luật JIT của hardened runtime; một chương trình C ký `-o runtime` không entitlements vẫn chạy mã sinh ra. Cần chạy lại trên Mac bật SIP (runner GitHub macOS hoặc máy user). Nửa "có entitlements → xanh" và chữ ký app/dmg đã PASS (D28).
- W12 (go): job `homebrew` đẩy formula vào tap trong lúc GitHub Release còn bản nháp → URL tải 404 tới khi publish. Chọn: đẩy formula sau khi publish (bước tay/workflow riêng) hoặc giữ như hiện tại và publish ngay.
- W10: `update_install` gọi `Update::download` (kiểm chữ ký) rồi `Update::install` — cùng tác dụng `download_and_install` của D6 — để `InstallOverride` của test thay đúng bước cài + restart mà vẫn kiểm chữ ký thật.

## 🗺 Bổ sung bản đồ (chép từ `research/scout-packaging.md` + `research/scout-app-update.md`)

**Điểm vào**
- `app/src-tauri/tauri.conf.json` (bundle / plugins); `app/src-tauri/build.rs` (`COMMANDS`); `app/src-tauri/src/lib.rs`: `build_app_with` (chuỗi `.plugin(...)`, `.setup`: `apply_shell`, `appearance::watch`, `monitors::start`), `run()` (identifier → data dir), `app_restart`.
- `crates/model/src/user.rs`: `UserSettings`; `crates/plugin/src/runtime.rs`: `Runtime::new` (chỗ duy nhất tạo `wasmtime::Config`).
- `commands/app.rs::app_info`; `menu.rs::BAR` / `on_menu_event`; `monitors::{Notifier, OsNotifier}`; `commands/settings.rs::{settings_set, follow_settings}`.
- UI: `stores/settings.ts`, `components/settings/SettingsScreen.svelte` (`SECTIONS`), `components/workspace/Welcome.svelte` (version), `lib/commands.ts`, `lib/ui/{AppIcon,Alert,Sheet,Check,Button}.svelte`.
- `.github/workflows/ci.yml`, `deny.toml`, `Cargo.toml` `[workspace.package]`, `action.yml`.

**Muốn làm X → sửa A → B → C**
- Thêm updater: `[workspace.dependencies] tauri-plugin-updater = "2.14"` → Cargo.toml app (cfg desktop) → đăng ký plugin trong `build_app_with` (`.setup`, có điều kiện config — D12) → `plugins.updater{pubkey, endpoints}` + `bundle.createUpdaterArtifacts` ở `tauri.conf.json` → `commands/update.rs` → `build.rs` `COMMANDS` → `capabilities/default.json` → `contract.rs` `M13_COMMANDS`/`SIGNATURES` + chuỗi `all_commands()` → sinh lại bindings → `cargo deny check licenses bans`.
- Thêm setting: field `UserSettings` + `Default` (`#[serde(default)]`; struct literal gãy khi thêm field — bẫy M11B) → bindings → Switch Privacy trong `SettingsScreen.svelte` + `rows` → `locales/{en,vi}/settings.ftl` → fixture/test full literal (`fixture-data.ts`, `settings/*.test.ts`).
- Thêm màn Update vào fidelity: `render-refs.sh UpdateAbout` → `refs/UpdateAbout.png` → `src/dev/screens/update.ts` + `FIXTURE_SCREENS` → `TABLE` ở `src/dev/fixture.test.ts` và `SCREENS` ở `tests/acceptance/m4r/fixture.test.ts` → cặp `update-light` trong `screens.json` (mask native kiểu Welcome + mask D7) → màn responsive `update` (+ `-vi`) + dòng sanity ở `README.md`.
- Bật ký: `Entitlements.plist` + `bundle.macOS{signingIdentity:"-", hardenedRuntime:true, entitlements}` → env `APPLE_*` trong release.yml → overlay json Windows + `signCommand` → danh sách secret trong tài liệu.
- Phát hành: tăng `[workspace.package].version` + `app/ui/package.json` (tauri đọc version từ `Cargo.toml` khi `tauri.conf.json` không có) → `cargo update -w` → tag `vX.Y.Z` → release.yml.

**Bẫy**
- Giữ identifier `dev.sendrook.app` (quyết định data dir); `targets:"all"` build cả rpm, nsis; msi từ chối version pre-release.
- Updater từ chối endpoint http ở build release (`cargo test --release` dính); `pubkey` là nội dung khoá, không phải đường dẫn; mất khoá riêng = hết cập nhật.
- `signCommand` trong config gốc làm gãy build không ký; `--target` cục bộ nhân đôi target dir; bước AppleScript của dmg có thể hỏng dưới daemon (dùng `CI=true`).
- Action mislav không làm binary theo arch; không bật feature `native-tls` của updater (rustls + ring giữ lệnh cấm aws-lc-rs); job deny của CI không kiểm advisories, updater thêm reqwest 0.13 và zip 9.
- Feature `macOSPrivateApi` phải ở config gốc (bẫy khớp feature tauri-build).
- Quyền updater phía JS (`updater:default`) hay `notification:` phá pin capability chính xác — gọi từ lệnh Rust, báo qua `Notifier`.
- Literal `AppOptions`: dùng override qua managed state. Không thêm `version` vào `tauri.conf.json` (AR-110).
- Mốc kiểm trong `UserSettings` sẽ phát `settings://changed` tới mọi cửa sổ → để ngoài settings. Timer kiểm ở Rust, không theo cửa sổ UI (N cửa sổ = N lần gọi).
- Layering guard giới hạn 30 binary test: test mới vào `it`, `run_ipc`, `acceptance` (module `m13`). Fixture minisign dùng khoá test, không bao giờ khoá thật.
- About native không có metadata (`None`); Windows/Linux có thể thiếu version — truyền `AboutMetadata{version, …}` nếu cần.
- Entitlements macOS vào `bundle.macOS.entitlements`; giữ nguyên mục cửa sổ đã pin trong `tauri.macos.conf.json`.
- Plugin updater thiếu config (`plugins.updater` vắng → Null, `pubkey` bắt buộc) làm `.build(mock_context(noop_assets()))` gãy ở 9 file test → đăng ký có điều kiện (D12).

## Plan-review notes (điền sau Step 3.5 nếu có chạy)

Round 1 (4 lens, đều NEEDS-FIX → đã sửa, auto-decided):
- Dependencies/verify: T2, T3, T5 `[depends: T1]`; verify T1 không biên dịch binary acceptance của app (`--exclude sendrook-app` + `cargo check -p sendrook-app --all-targets`); T6 → T5, T8 → T7 (bỏ T5 khỏi T8); T13 chạy một mình sau T10 + T16, T10 chỉ cần T7, T9; build T13 dùng prefix chuẩn; thêm T16 điều kiện đĩa ≥ 30 GB (D20); dòng `tầng:` cập nhật.
- Contracts/clauses: đăng ký plugin có điều kiện, lệnh trả `update.check_failed` khi vắng (D12); số quyền pin 199 → 202 ở 4 file, tất cả trong T6 `[file:]`, verify T6 chạy đủ `it`, `run_ipc`, `acceptance` (gồm `m8b::` `m9b::`); bản chờ từ `check_on_launch` + `update_pending` (AC-02.h, AC-05.h, AC-06.i, D13); version của "up to date" = `commands.appInfo().version`; AC-06.e ghi `role="progressbar"` + `floor(downloaded*100/total)`; `check-tag --manifest/--package-json` + fixture (D18); menu `update-check` định tuyến tới `main` (AC-07.h, D14); AC-07.b pin cả separator; key `shortcuts-cmd-update-check` chốt có; khoá phát hành sinh không prompt (W8).
- Source/coverage: `homepage.workspace = true` mọi manifest (D19); AC-11.g hợp đồng M11B → M13 tự động bằng binary test ký có/không entitlements (D16); dmg tự động với `CI=true`, bỏ `[manual]` ở AC-11.f (D15); job `meta` tính tag, `cli` cần `app`, overlay Windows bằng `${{ github.workspace }}` (D17); RELEASING ghi bump version + `cargo update -w` + commit `Cargo.lock`; T15 dùng `.gitleaksignore`, secret thật = BLOCK, push đầu đã xảy ra → AC-17.d ghi bằng chứng (D21); T14 sửa thêm `README.md` (AC-16.e) và `modules/plugin.md`; `deny.toml` trong T3, ngoại lệ phải có lý do; `brew audit --strict` không `--new` (D22).

---

**Phase DONE khi mọi AC PASS (ghi ở M13-VERIFICATION.md; NEEDS-CONFIRM → `ship.md` Step 2.6). AC FAIL → không ship.**
