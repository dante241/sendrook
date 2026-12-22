# M14-CONTEXT — website (sendrook.dev: trang chủ, tải về, tài liệu; en + vi; Astro + GitHub Pages)

> Hợp đồng "tại sao + nghiệm thu" của phase M14. Viết ở `/feature plan` 2026-12-22. Nguồn: `REQUIREMENTS.md` UC70 + ROADMAP dòng M14 + 2 báo cáo scout trong `research/` (`scout-content.md`, `scout-tech.md`). D1 do user chốt 2026-12-21; D2–D10, D12, D13 auto; D11 chờ user (NEEDS-CONFIRM). Điểm writer phải tự chọn để viết được hợp đồng nằm ở **NEEDS-CONFIRM (writer)**: duyệt hoặc sửa ở gate 2.
> **Base của phase:** `M14_BASE=49fbd6cd9b3aecad3b2494c4b7d0aa02f6d455c9` (HEAD lúc viết plan; nhánh bị rebase trước T1 → cập nhật sha ở đây và ở `M14-GATE.steps`).
> Quy ước: comment trong code không ghi mã task/phase/AC/D (tên test theo mã mệnh đề `ac05_c_…` là dữ liệu, được phép). Không thêm binary test Rust mới, không đổi `app/ui`. Test của site là `node:test` (`node --test`, có sẵn trong Node, không thêm dependency) và `unittest` + PyYAML cho workflow (như `tools/release`).

## 📌 Requirement scope

| UC | Mô tả REQUIREMENTS.md | Trong phase này làm gì | Không làm ở phase này |
|----|----------------------|------------------------|-----------------------|
| UC70 | **Website giới thiệu sản phẩm** (sendrook.dev): trang chủ (Sendrook là gì, tính năng chính, ảnh app thật), trang tải về (GitHub Releases, Homebrew, cargo install, yêu cầu hệ điều hành), tài liệu (bắt đầu nhanh, CLI, định dạng collection); tiếng Anh + tiếng Việt; site tĩnh, không tracking; tách khỏi app (user chốt 2026-12-21) | Dự án Astro riêng ở `site/` (pnpm riêng, Starlight cho `/docs`); trang chủ + tải về (Astro tự viết) + 4 trang docs (tổng quan, bắt đầu nhanh, CLI, định dạng collection), mỗi trang có bản en (gốc `/`) và vi (`/vi/`); ảnh chụp UI thật light/dark; không request ra ngoài; bộ kiểm cục bộ (link, request ngoài, cặp ngôn ngữ, bố cục 375/768/1280, contrast, dung lượng); workflow `site.yml` build + deploy GitHub Pages, `ci.yml` bỏ qua `site/**`; `public/CNAME` | Mua domain, DNS, bật Pages trong Settings, lần deploy đầu (D11, [manual]); đổi `homepage` của Cargo/Tauri sang sendrook.dev (D12, sau khi domain chạy); trang changelog/release notes, blog, tìm kiếm ngoài Pagefind mặc định của Starlight, ảnh OS thật (Windows/Linux), video/GIF, ảnh Open Graph; tài liệu MCP/GitHub Action/plugin riêng |

## 📖 Nguồn yêu cầu đã đọc

- Đặc tả: không có đặc tả ngoài; nguồn = `REQUIREMENTS.md` (dòng UC70; dòng **Nguồn yêu cầu**: "chính file này (không có đặc tả ngoài)").
- Mã của phase: UC70 (không có BR/D/P/SCR ngoài).
- Integration Contracts nhận từ phase trước: M13 (phát hành) → M14: URL `https://github.com/dante241/sendrook/releases/latest`, tap `dante241/tap/sendrook`, lệnh `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked` (README dòng 15), tên asset theo `RELEASING.md` bước 6 (`.dmg`, `.msi`, `.AppImage`, `.deb`, `sendrook-X.Y.Z-<target>.tar.gz` / `.zip` + `.sha256`), ghi chú Gatekeeper/SmartScreen (`RELEASING.md` dòng 23). Còn khớp Key Decisions mới nhất; chưa có tag nào nên link `releases/latest` 404 tới lần phát hành đầu (AC-05.g).
- Bản đồ kiến thức (R16): `docs/knowledge/modules/cli.md` (lệnh, exit code, biến môi trường, `--lang`), `docs/knowledge/modules/model.md` (`CURRENT_FORMAT_VERSION`), `docs/knowledge/flows/github-action.md`; `ARCHITECTURE.md` §4 (AR-20..AR-26), §9 (AR-72), §14 (AR-112), §15 (AR-121..AR-127); `PRODUCT.md`, `DESIGN.md`; `tools/fidelity/responsive.js` (`pageChecks`, `launch`, `connect`).
- Thiết kế (phase có UI): **không có mockup/artboard cho website** → không có AC "khớp mockup" (D4); nhận diện lấy từ `DESIGN.md` + `app/ui/src/lib/styles/tokens.css` + logo `docs/design/sendrook-ui/logo/`; vẻ ngoài do user nhìn ở ship (AC-03.h [manual]); phần đo được có test (AC-11).

## 🎯 Goal

`pnpm -C site build` sinh site tĩnh song ngữ (en ở `/`, vi ở `/vi/`) gồm trang chủ, trang tải về và 4 trang docs, không request ra ngoài, mọi link nội bộ sống, bố cục không vỡ ở 375/768/1280 px cả light/dark, kèm workflow deploy GitHub Pages; CHƯA làm: mua domain, DNS, bật Pages, lần deploy đầu (D11, [manual]), đổi `homepage` sang sendrook.dev (D12), nội dung ngoài 3 nhóm trang của UC70.

## ✅ Acceptance Criteria (UAT)

> Mỗi AC tách thành mệnh đề ở mục **Mệnh đề**. "Trang" = file `index.html` trong thư mục build (mặc định `site/dist`, hoặc `$SITE_DIST`). "Text của main" = nội dung chữ của phần tử `<main>` sau khi bỏ thẻ.

| AC | UC | Nguồn | GIVEN / WHEN / THEN (đo được) | Cách verify | Tier | Task nguồn |
|----|----|-------|-------------------------------|-------------|------|------------|
| AC-01 | UC70 | REQUIREMENTS; D1; D2; D12 | GIVEN repo sạch WHEN `pnpm -C site install --frozen-lockfile`, `pnpm -C site check`, `pnpm -C site build` THEN cả 3 exit 0, `site/` là dự án pnpm riêng (`packageManager` pnpm@10.28.1, lockfile riêng, không `pnpm-workspace.yaml`/`package.json` ở gốc), build ra đúng 12 trang (6 en + 6 vi) + `404.html`. Biên: `app/ui`, `locales/`, `Cargo.toml`, `tauri.conf.json`, `release.yml` không đổi so với `M14_BASE`; `/site/dist` bị git bỏ qua | gate `site-install`, `site-check`, `site-build`, `separation` + `node --test site/tests/unit/scaffold.test.mjs` + acceptance `ac01_*` | must-test | T1 |
| AC-02 | UC70 | D3; AR-123 | GIVEN dist WHEN liệt kê trang THEN mọi trang en có cặp vi cùng đường dẫn dưới `/vi/` và ngược lại; `<html lang>` đúng; mỗi trang có `hreflang` en/vi + nút chuyển ngôn ngữ trỏ tới đúng trang cặp. Ví dụ: `/download/` ↔ `/vi/download/`, `/docs/cli/` ↔ `/vi/docs/cli/`. Biên: trang vi không phải bản fallback tiếng Anh (text main, `<h1>`, `<title>` khác bản en, có dấu tiếng Việt, không có thông báo fallback của Starlight); trên trang vi, link nội bộ tới trang khác đều ở `/vi/…` (trừ nút chuyển ngôn ngữ) | `node site/scripts/check-dist.mjs --only parity,locale-links` + acceptance `ac02_*` | must-test | T1, T7 |
| AC-03 | UC70 | REQUIREMENTS; D4; AR-112 | GIVEN `/` và `/vi/` WHEN mở THEN có 1 `<h1>`, câu giới thiệu (en có "Local-first" và "API client"), danh sách ≥ 6 tính năng có các từ GraphQL, gRPC, WebSocket, YAML, git, CLI, câu riêng tư (en "no account" + "telemetry", vi "tài khoản" + "telemetry"), link tới trang tải về và bắt đầu nhanh của cùng ngôn ngữ, footer có "MIT OR Apache-2.0" + link GitHub. Biên: trang vi không có link `/download/` (phải `/vi/download/`); vẻ ngoài do user duyệt [manual] | `node --test site/tests/unit/home.test.mjs site/tests/unit/download.test.mjs` + acceptance `ac03_*` | must-test | T3, T4 |
| AC-04 | UC70 | D4 | GIVEN `site/src/assets/screens/` WHEN so sha256 THEN ≥ 4 PNG, mỗi file trùng byte với một ảnh chụp UI thật trong `agents/planning/sendrook/phases/*/evidence/fidelity/app/*.png`, không file nào trùng mockup `docs/design/sendrook-ui/screens/*.png`; trang chủ en + vi: ảnh hero + ≥ 3 ảnh tính năng, mỗi ảnh là `<picture>` có `<source media="(prefers-color-scheme: dark)">`, URL ảnh trỏ tới file có trong dist, `<img>` có `alt` không rỗng + `width` + `height`. Biên: file mockup copy vào thư mục → test đỏ | `node --test site/tests/unit/screens.test.mjs site/tests/unit/home.test.mjs` + acceptance `ac04_*` | must-test | T2, T3 |
| AC-05 | UC70 | REQUIREMENTS; D6 | GIVEN `/download/` và `/vi/download/` WHEN mở THEN có link `https://github.com/dante241/sendrook/releases/latest`, tên `.dmg` (Apple silicon, Intel), `.msi`, `.AppImage`, `.deb`, `<code>` đúng nguyên văn `brew install dante241/tap/sendrook` và `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked`, mẫu `sendrook-<version>-<target>.tar.gz` / `.zip` / `.sha256`, yêu cầu "macOS 11", "Windows 10", "webkit2gtk-4.1", "Rust 1.98", ghi chú Gatekeeper + SmartScreen. Biên: text main không có số phiên bản dạng `X.Y.Z`, không link `/releases/tag/` hay `/releases/download/v`; link chỉ chạy sau lần phát hành đầu [manual] | `node --test site/tests/unit/download.test.mjs` + acceptance `ac05_*` | must-test | T4 |
| AC-06 | UC70 | REQUIREMENTS; D8 | GIVEN `/docs/quick-start/` (+ vi) WHEN đọc THEN các bước theo thứ tự: cài đặt (link tới trang tải về cùng ngôn ngữ) → `sendrook init` → `sendrook send` → `sendrook run` (vị trí xuất hiện đầu tiên tăng dần). Biên: mọi lệnh `sendrook <x>` trong code block của mọi trang docs dùng lệnh con có thật trong `enum Command` | `node --test site/tests/unit/docs.test.mjs` + acceptance `ac06_*` | must-test | T5 |
| AC-07 | UC70 | D8; AR-20; AR-21; AR-24 | GIVEN `/docs/collection-format/` (+ vi) WHEN đọc THEN có `sendrook.yaml`, `_collection.yaml`, `_folder.yaml`, `.req.yaml`, `environments/`, `.env.yaml`, `.sendrook/local.yaml`; `<code>format_version: N</code>` với N = `CURRENT_FORMAT_VERSION` trong `crates/model/src/lib.rs` (hôm nay 11); một code block có nội dung (bỏ khoảng trắng) = `action/selftest/collections/selftest/health.req.yaml`; nói hậu tố `-2` khi trùng tên và bản mới hơn mở chỉ-đọc. Biên: đổi hằng số thành 12 → test đỏ; bản vi giữ nguyên code block | `node --test site/tests/unit/docs.test.mjs` + acceptance `ac07_*` | must-test | T5 |
| AC-08 | UC70 | D7; D17 | GIVEN danh sách lệnh con đọc từ `enum Command` của `crates/cli/src/main.rs` (hôm nay `init, send, run, load, import, export, mock, mcp`) WHEN mở `/docs/cli/` và `/vi/docs/cli/` THEN mỗi lệnh có phần tử `id="sendrook-<lệnh>"` và một `<code>` bắt đầu bằng `sendrook <lệnh>`; có bảng exit code chứa `0`, `1`, `2`, `130`; có `SENDROOK_DATA_DIR`, `--lang`, reporter `junit`, `json`, `html`; mọi cờ `--x` trong lệnh `sendrook …` của docs là cờ có thật trong clap. Biên: thêm biến thể `Serve { … }` vào enum (nguồn giả) → bộ kiểm báo thiếu `serve`; `--nope` → báo thiếu cờ | `node --test site/tests/unit/cli-docs.test.mjs` + acceptance `ac08_*` | must-test | T6 |
| AC-09 | UC70 | D5; AR-72 | GIVEN dist WHEN quét HTML/CSS/mọi file THEN mọi thuộc tính gây request (script, stylesheet, preload, icon, img, source, iframe, media) là đường dẫn cùng origin, CSS `url()`/`@import` không trỏ ra ngoài, không có chuỗi tracker/CDN/font ngoài; khi Chrome mở mọi trang, mọi request đều về origin của server cục bộ. Ví dụ: `<a href="https://github.com/dante241/sendrook">` hợp lệ; `<link rel="alternate" href="https://sendrook.dev/vi/">` hợp lệ. Biên: `<script src="https://x.test/a.js">` trong fixture → báo `external` | `node site/scripts/check-dist.mjs --only external` + `node site/scripts/layout.mjs` + acceptance `ac09_*` | must-test | T7, T8 |
| AC-10 | UC70 | D10 | GIVEN dist WHEN kiểm mọi `href`/`src`/`srcset` nội bộ THEN mỗi cái trỏ tới file có trong dist (`X`, `X/index.html`, `X.html`) và mọi `#id` tồn tại ở trang đích. Biên: `<a href="/nope/">` hoặc `/docs/cli/#sendrook-zzz` trong fixture → báo `links`; `mailto:` và link ngoài bị bỏ qua | `node site/scripts/check-dist.mjs --only links` + acceptance `ac10_*` | must-test | T7 |
| AC-11 | UC70 | D4; AR-126 | GIVEN dist phục vụ bởi server cục bộ WHEN `node site/scripts/layout.mjs` mở mọi trang × rộng 375/768/1280 × light/dark (emulate `prefers-color-scheme`) THEN 0 lỗi `hscroll`, `overlap`, `clip`, `contrast` (chữ thân < 4.5:1), REPORT ghi số tổ hợp = số trang × 6; nền body tối ở dark (độ sáng < 0.2) và sáng ở light (> 0.8). Biên: `--self-test` trang lỗi cố ý → tìm đủ 5 loại `hscroll`, `overlap`, `clip`, `contrast`, `external` | gate `layout`, `layout-self-test` + `node --test site/tests/unit/layout.test.mjs` | must-test | T8 |
| AC-12 | UC70 | D3; AR-126 | GIVEN dist + `site/src` WHEN quét THEN không có em dash (U+2014) trong text main của trang nào (en + vi) và trong file nguồn của `site/src`; CSS tự viết (`site/src/**/*.css`, `<style>` trong `.astro`) không dùng thuộc tính vật lý (`margin-left/right`, `padding-left/right`, `border-left/right`, `left:`/`right:`, `text-align: left/right`, `float: left/right`). Biên: fixture `.a{margin-left:4px}` → báo `logical-css`; `margin-inline-start` → không báo | `node site/scripts/check-dist.mjs --only emdash,logical-css --src site/src` + acceptance `ac12_*` | must-test | T7 |
| AC-13 | UC70 | D10 | GIVEN `/` và `/vi/` WHEN cộng byte HTML + mọi stylesheet + script cùng origin trang tham chiếu (ảnh không tính) THEN ≤ 153 600 byte (150 KB); ảnh đầu trong main (hero) không `loading="lazy"`, mọi `<img>` khác trong main có `loading="lazy"`; dist không có file font (`.woff`, `.woff2`, `.ttf`, `.otf`). Biên: fixture trang + 160 KB JS → báo `weight` | `node site/scripts/check-dist.mjs --only weight,fonts` + `node --test site/tests/unit/home.test.mjs` + acceptance `ac13_*` | must-test | T7, T3 |
| AC-14 | UC70 | D9 | GIVEN `.github/workflows/site.yml` + `ci.yml` WHEN đọc YAML THEN `site.yml` chạy khi push `master` (paths `site/**`, `.github/workflows/site.yml`), PR cùng paths, `workflow_dispatch`; job `check` (mọi trigger) chạy install `--frozen-lockfile`, `check`, `build`, `check:dist`, `check:layout`; job `build` (`withastro/action@v6`, `path: site`) và `deploy` (`actions/deploy-pages@v5`, environment `github-pages`, `pages: write`, `id-token: write`) không chạy ở PR; permissions cấp workflow `contents: read`; `ci.yml` push + PR có `paths-ignore: [site/**, .github/workflows/site.yml]`, job `action` giữ nguyên; `site/public/CNAME` = `sendrook.dev`; `actionlint` 0 lỗi. Biên: `release.yml` không đổi và bộ test `tools/release` vẫn xanh | `python3 -m unittest discover -s site/tests/unit -p test_workflows.py` + gate `actionlint`, `ci-action-pin`, `release-tools` + acceptance `test_ci.py` | must-test | T9 |
| AC-15 | UC70 | D11 | GIVEN domain + repo settings WHEN user mua sendrook.dev, đặt DNS, bật Pages (source Actions, custom domain, Enforce HTTPS) và push master THEN job deploy xanh, `https://sendrook.dev/` và `https://sendrook.dev/vi/` trả 200 qua HTTPS với trang chủ đã build. Toàn bộ [manual] (tài khoản, DNS, mạng thật) | ship: thao tác tay + `curl -sI https://sendrook.dev/` | verify-only | T9 |

### Mệnh đề (mỗi AC tách thành mệnh đề có mã — test, gate và ship bám theo mã)

**AC-01 — dự án `site/` riêng, build được**
- AC-01.a: `site/package.json` có `"private": true`, `"type": "module"`, `"packageManager": "pnpm@10.28.1"`; `dependencies` có `astro` (major 7) và `@astrojs/starlight`; `devDependencies` có `@astrojs/check` và `typescript` với range `^6` (major 6; TypeScript 7 không có API compiler mà `@astrojs/check` cần); `scripts` có `build`, `check`, `check:dist`, `check:layout`, `test` (giá trị ở Hợp đồng chung › Gói); `site/pnpm-lock.yaml` tồn tại.
- AC-01.b: biên: gốc repo không có `pnpm-workspace.yaml` và `package.json`.
- AC-01.c: `pnpm -C site install --frozen-lockfile` exit 0. (gate `site-install`)
- AC-01.d: `pnpm -C site check` exit 0, 0 lỗi. (gate `site-check`)
- AC-01.e: `pnpm -C site build` exit 0; dist có đúng 12 trang ở Hợp đồng chung › Đường dẫn + `404.html`, không trang nào khác (bỏ qua `_astro/`, `pagefind/`, `sitemap*.xml`, `CNAME`, ảnh, favicon).
- AC-01.f: `site/astro.config.mjs` đặt `site: 'https://sendrook.dev'`, không đặt `base`.
- AC-01.g: `.gitignore` có 3 dòng `/site/node_modules`, `/site/dist`, `/site/.astro`; `git check-ignore -q site/dist/index.html` exit 0.
- AC-01.h: biên tách khỏi app: `git diff --exit-code $M14_BASE -- app/ui locales Cargo.toml app/src-tauri/tauri.conf.json .github/workflows/release.yml` exit 0 (chuỗi của site không nằm trong `locales/`; `homepage` giữ `https://github.com/dante241/sendrook`, D12). (gate `separation`)

**AC-02 — song ngữ**
- AC-02.a: mọi trang en `dist/<p>/index.html` (không thuộc `vi/`, không `404.html`) có `dist/vi/<p>/index.html` và ngược lại; ví dụ `/download/` ↔ `/vi/download/`, `/docs/cli/` ↔ `/vi/docs/cli/`, `/` ↔ `/vi/`.
- AC-02.b: trang en có `<html lang="en"`, trang vi có `<html lang="vi"`.
- AC-02.c: mỗi trang có `<link rel="alternate" hreflang="en" href="https://sendrook.dev<p_en>">` và `hreflang="vi"` tới `https://sendrook.dev<p_vi>` của đúng cặp.
- AC-02.d: mỗi trang có nút chuyển ngôn ngữ trong `<body>`: một `<a href>` hoặc `<option value>` bằng đường dẫn trang cặp; biên: trên `/vi/docs/cli/` nó trỏ `/docs/cli/`, không phải `/`.
- AC-02.e: biên fallback: trang vi bị coi là bản fallback (lỗi) khi một trong các điều sau đúng: text main giống text main của trang en cặp; text main không có ký tự có dấu tiếng Việt (`ạ ả ấ ầ ẩ ẫ ậ ắ ằ ẳ ẵ ặ ẹ ẻ ẽ ế ề ể ễ ệ ỉ ị ọ ỏ ố ồ ổ ỗ ộ ớ ờ ở ỡ ợ ụ ủ ứ ừ ử ữ ự ỳ ỵ ỷ ỹ đ`); text `<h1>` giống `<h1>` của trang en; text `<title>` giống `<title>` của trang en; trang (vi hoặc en) chứa thông báo fallback của Starlight 0.43 (`i18n.untranslatedContent`: vi "Nội dung này hiện chưa có sẵn bằng ngôn ngữ của bạn.", en "This content is not available in your language yet.").
- AC-02.f: biên: nút chuyển ngôn ngữ = mọi `<a>` có thuộc tính `hreflang`; `<option value>` của bộ chọn ngôn ngữ Starlight không phải `<a href>` nên không thuộc quy tắc này. Trên trang vi, mọi `<a href>` nội bộ (không có `hreflang`) trỏ tới một trang (không phải asset `/_astro/`, `/pagefind/`, ảnh) bắt đầu bằng `/vi/`; trên trang en, không `<a href>` nội bộ nào (không có `hreflang`) bắt đầu bằng `/vi/`.

**AC-03 — trang chủ**
- AC-03.a: `/` và `/vi/` có đúng 1 `<h1>`; text main của `/` chứa "Local-first" và "API client".
- AC-03.b: text main của `/` và `/vi/` chứa đủ (không phân biệt hoa thường, như AC-03.c): `GraphQL`, `gRPC`, `WebSocket`, `YAML`, `git`, `CLI` (thuật ngữ sản phẩm giữ tiếng Anh ở bản vi); main có ≥ 6 `<li>` trong phần tử `id="features"`.
- AC-03.c: text main của `/` chứa "no account" và "telemetry" (không phân biệt hoa thường); `/vi/` chứa "tài khoản" và "telemetry".
- AC-03.d: main của `/` có `<a href="/download/">` và `<a href="/docs/quick-start/">`; main của `/vi/` có `<a href="/vi/download/">` và `<a href="/vi/docs/quick-start/">`; biên: `/vi/` không có `href="/download/"`.
- AC-03.e: `/`, `/vi/`, `/download/`, `/vi/download/` có `<footer>` chứa "MIT OR Apache-2.0" và `<a href="https://github.com/dante241/sendrook">`.
- AC-03.f: header của 4 trang trên có link tới trang chủ, trang tải về và `/docs/quick-start/` của cùng ngôn ngữ.
- AC-03.g: `<title>` của `/` chứa "Sendrook"; có `<meta name="description" content>` không rỗng (en + vi).
- AC-03.h: vẻ ngoài (bố cục, nhịp chữ, màu, ảnh) đúng giọng "Quiet, precise, native" [manual] — không có mockup để so (D4); user nhìn site build ở ship.

**AC-04 — ảnh chụp app thật**
- AC-04.a: `site/src/assets/screens/` có ≥ 4 file `.png`; sha256 của mỗi file bằng sha256 của một file trong `agents/planning/sendrook/phases/*/evidence/fidelity/app/*.png`.
- AC-04.b: biên: không file nào trong `site/src/assets/screens/` trùng sha256 với một file `docs/design/sendrook-ui/screens/*.png` (mockup).
- AC-04.c: có bản copy của `main-light.png` và `main-dark-dark.png` (giữ tên file).
- AC-04.d: main của `/` và `/vi/` có ≥ 4 `<picture>`, mỗi cái có `<source media="(prefers-color-scheme: dark)" srcset>` và `<img src>`; mọi URL trong `srcset`/`src` đó trỏ tới file có trong dist.
- AC-04.e: mọi `<img>` trong main của `/` và `/vi/` có `alt` không rỗng, `width` và `height`.

**AC-05 — trang tải về**
- AC-05.a: main của `/download/` và `/vi/download/` có ≥ 1 `<a href="https://github.com/dante241/sendrook/releases/latest">`.
- AC-05.b: text main chứa `.dmg`, `Apple silicon`, `Intel`, `.msi`, `.AppImage`, `.deb`.
- AC-05.c: có `<code>` mà text đúng nguyên văn `brew install dante241/tap/sendrook` và `<code>` đúng nguyên văn `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked`.
- AC-05.d: text main chứa `sendrook-<version>-<target>.tar.gz`, `.zip`, `.sha256`.
- AC-05.e: text main chứa `macOS 11`, `Windows 10`, `webkit2gtk-4.1`, `Rust 1.98`. Nguồn: `app/src-tauri/tauri.conf.json` `minimumSystemVersion: "11.0"` và deb depends `libwebkit2gtk-4.1-0`; `Cargo.toml` `rust-version = "1.98"`; "Windows 10" là quyết định D6 (không có nguồn trong repo).
- AC-05.f: text main chứa `Gatekeeper` và `SmartScreen` (cả en và vi); bản en chứa `Privacy & Security`.
- AC-05.g: biên không hard-code phiên bản: text main không khớp `\b\d+\.\d+\.\d+\b`; không `href` chứa `/releases/tag/` hoặc `/releases/download/v`.
- AC-05.h: link `releases/latest`, `brew install` chỉ tải được sau khi bản phát hành đầu tiên được publish (RELEASING bước 7) [manual] — cần release thật trên GitHub.

**AC-06 — bắt đầu nhanh**
- AC-06.a: main của `/docs/quick-start/` có `<a href="/download/">`; `/vi/docs/quick-start/` có `<a href="/vi/download/">`.
- AC-06.b: trong HTML của `<main>` (en và vi), chỉ số (index chuỗi) của thẻ `<a href="…download/">` đầu tiên < chỉ số đầu tiên của `sendrook init` < `sendrook send` < `sendrook run`.
- AC-06.c: biên: "dòng code" = mỗi phần tử `.ec-line` của Expressive Code (Starlight 0.43 dựng mỗi dòng một `<div class="ec-line">`, không có `\n` giữa các dòng), text đã bỏ thẻ và giải mã entity; `<pre>` không có `.ec-line` thì tách theo `\n`. Mọi dòng code của mọi trang `/docs/**` và `/vi/docs/**` bắt đầu bằng `sendrook <từ>` (từ không bắt đầu bằng `-`) dùng `<từ>` thuộc danh sách lệnh con của `enum Command` (AC-08.a).

**AC-07 — định dạng collection**
- AC-07.a: text main của `/docs/collection-format/` và bản vi chứa `sendrook.yaml`, `_collection.yaml`, `_folder.yaml`, `.req.yaml`, `environments/`, `.env.yaml`, `.sendrook/local.yaml`.
- AC-07.b: main có `<code>` mà text đúng `format_version: N`, N = giá trị `pub const CURRENT_FORMAT_VERSION: u32 = N;` đọc từ `crates/model/src/lib.rs` (hôm nay 11); biên: test đọc hằng số lúc chạy, không ghi cứng 11.
- AC-07.c: main có một `<pre>` mà text (bỏ mọi khoảng trắng) bằng nội dung `action/selftest/collections/selftest/health.req.yaml` (bỏ mọi khoảng trắng); bản vi có cùng code block.
- AC-07.d: text main (en) chứa `-2` và `read-only`; bản vi chứa `-2` và `chỉ đọc`.

**AC-08 — tài liệu CLI phủ mọi lệnh con**
- AC-08.a: danh sách lệnh con = tên biến thể của `enum Command { … }` trong `crates/cli/src/main.rs`, chuyển sang kebab-case chữ thường (`Init` → `init`, `FooBar` → `foo-bar`); bộ parse đếm độ sâu ngoặc nhọn (biến thể dạng struct `Init { dir: PathBuf, … }` có `}` riêng), chỉ lấy định danh ở độ sâu 1; hôm nay đúng 8: `init, send, run, load, import, export, mock, mcp`.
- AC-08.b: với mỗi lệnh `c`, `/docs/cli/` và `/vi/docs/cli/` có phần tử `id="sendrook-c"` và ≥ 1 `<code>` mà text bắt đầu bằng `sendrook c`.
- AC-08.c: biên: hàm `missingCommands(html, cliCommands(src))` với `src` = enum giả có thêm biến thể struct `Serve { port: u16 }` trả `["serve"]`; với trang thật và enum thật trả `[]`.
- AC-08.d: main của cả hai trang có `<table>` chứa ô `130` và các ô `0`, `1`, `2`.
- AC-08.e: text main chứa `SENDROOK_DATA_DIR`, `--lang`, `junit`, `json`, `html`.
- AC-08.f: mọi token `--<tên>` nằm trong một dòng code (định nghĩa AC-06.c) hoặc `<code>` mà text bắt đầu bằng `sendrook ` trên mọi trang `/docs/**`, `/vi/docs/**` là một cờ dài có thật: khai trong `crates/cli/src/{main,run,load,mock,mcp}.rs` dạng `#[arg(… long = "x" …)]` (→ `--x`) hoặc `#[arg(… long …)]` trên field `foo_bar` (→ `--foo-bar`), hoặc cờ toàn cục `.long("help" | "version" | "lang")` trong `main.rs`. Biên: `missingFlags(html, sources)` với trang giả có `sendrook run x --nope` trả `["--nope"]`; với trang thật trả `[]`. Dòng không bắt đầu bằng `sendrook ` (vd `claude mcp add --transport http …`) không bị kiểm.

**AC-09 — không request ra ngoài**
- AC-09.a: trong mọi `.html` của dist, giá trị của `script[src]`, `link[href]` với `rel` ∈ {stylesheet, preload, modulepreload, prefetch, preconnect, dns-prefetch, icon, apple-touch-icon, manifest}, `img[src|srcset]`, `source[src|srcset]`, `iframe[src]`, `video[src|poster]`, `audio[src]`, `object[data]`, `embed[src]` không bắt đầu bằng `http:`, `https:` hoặc `//`.
- AC-09.b: trong mọi `.css` của dist và mọi `<style>` inline, `url(...)` và `@import` không trỏ tới `http:`, `https:`, `//` (`data:` hợp lệ).
- AC-09.c: không file nào trong dist chứa (không phân biệt hoa thường) `google-analytics`, `googletagmanager`, `gtag(`, `plausible`, `umami`, `hotjar`, `clarity.ms`, `segment.com`, `fonts.googleapis`, `fonts.gstatic`, `cdn.jsdelivr`, `unpkg.com`, `cdnjs`.
- AC-09.d: link ngoài hợp lệ: `<a href="https://github.com/…">` và `<link rel="alternate"|"canonical"|"sitemap" href="https://sendrook.dev/…">` không bị báo.
- AC-09.e: biên: fixture có `<script src="https://x.test/a.js">` → finding `external`; fixture có `<a href="https://github.com/dante241/sendrook">` → không finding.
- AC-09.f: `layout.mjs` ghi mọi request (DevTools `Network.requestWillBeSent`) khi mở mọi trang: 0 request tới origin khác server cục bộ (`data:`/`blob:` bỏ qua); lỗi kiểu `external`.

**AC-10 — link nội bộ sống**
- AC-10.a: mọi `a[href]`, `link[href]`, `[src]`, `[srcset]` nội bộ (đường dẫn tương đối, bắt đầu `/` mà không `//`, hoặc `https://sendrook.dev/…`) trong mọi `.html` của dist trỏ tới file có thật: `X`, `X/index.html` hoặc `X.html` (bỏ `?query`).
- AC-10.b: `#id` (cùng trang hoặc trang khác) tồn tại dưới dạng `id="id"` ở trang đích.
- AC-10.c: biên: fixture `<a href="/nope/">` → finding `links`; `<a href="/docs/cli/#sendrook-zzz">` (trang có nhưng không có id) → finding `links`; `mailto:`, `https://github.com/…` → bỏ qua.

**AC-11 — bố cục + contrast (Chrome headless)**
- AC-11.a: `node site/scripts/layout.mjs` (dist mặc định) mở mọi trang × rộng 375, 768, 1280 (cao 900) × theme light, dark: 0 finding `hscroll` (`scrollWidth > clientWidth` của document).
- AC-11.b: 0 finding `overlap` (hộp chữ của hai phần tử hiển thị, không lồng nhau, giao nhau ≥ 2 px).
- AC-11.c: 0 finding `clip` (chữ bị cắt mà không có ellipsis).
- AC-11.d: 0 finding `contrast`: chữ thân (`p, li, td, th, h1–h6, a, dt, dd, label, figcaption, summary` trong `main`, `header`, `nav`, `footer`, không nằm trong `pre`/`code`) có tỉ lệ WCAG 2.x ≥ 4.5 so với nền thực (nền không trong suốt của tổ tiên gần nhất).
- AC-11.e: theme áp thật: độ sáng tương đối của nền `body` < 0.2 khi dark, > 0.8 khi light, mọi trang.
- AC-11.f: `REPORT.md` + `report.json` ở `--out` ghi số tổ hợp đã kiểm = (số trang) × 6 và 0 finding; exit 0; có finding → exit 1.
- AC-11.g: biên: `node site/scripts/layout.mjs --self-test` trên trang lỗi cố ý tìm đủ 5 loại `hscroll`, `overlap`, `clip`, `contrast`, `external` → exit 0; thiếu loại nào → exit 1.

**AC-12 — quy ước chữ + CSS logic**
- AC-12.a: text main của mọi trang dist (en + vi) không chứa U+2014 (em dash).
- AC-12.b: không file nào trong `site/src/**` chứa U+2014.
- AC-12.c: `site/src/**/*.css` và `<style>` trong `site/src/**/*.astro` không khớp `\b(margin|padding|border)-(left|right)\b`, `(^|[;{\s])(left|right)\s*:`, `text-align:\s*(left|right)`, `float:\s*(left|right)`.
- AC-12.d: biên: fixture `.a{margin-left:4px}` → finding `logical-css`; `.a{margin-inline-start:4px}` → không finding.

**AC-13 — dung lượng + ảnh lazy**
- AC-13.a: với `/` và `/vi/`: byte của `index.html` + mọi file từ `link[rel=stylesheet]`, `script[src]`, `link[rel=modulepreload]` cùng origin ≤ 153 600.
- AC-13.b: `<img>` đầu tiên trong main của `/` và `/vi/` không có `loading="lazy"`; mọi `<img>` khác trong main có `loading="lazy"`.
- AC-13.c: dist không có file `.woff`, `.woff2`, `.ttf`, `.otf`.
- AC-13.d: biên: fixture trang chủ tham chiếu 1 JS 160 000 byte → finding `weight`.

**AC-14 — CI + deploy**
- AC-14.a: `site.yml`: `on.push.branches == ["master"]`, `on.push.paths == ["site/**", ".github/workflows/site.yml"]`, `on.pull_request.paths` cùng giá trị, có khoá `on.workflow_dispatch`.
- AC-14.b: `permissions` cấp workflow `== {contents: read}`.
- AC-14.c: job `check` không có `if:`; các step `run` chứa lần lượt: `pnpm -C site install --frozen-lockfile`, `pnpm -C site check`, `pnpm -C site build`, `pnpm -C site check:dist`, `pnpm -C site check:layout`.
- AC-14.d: job `build`: `needs` có `check`; `if: github.event_name != 'pull_request'`; một step `uses: withastro/action@v6` với `with.path == "site"`.
- AC-14.e: job `deploy`: `needs` có `build`; `if: github.event_name != 'pull_request'`; `environment.name == "github-pages"`; `permissions` có `pages: write` và `id-token: write`; `concurrency == {group: pages, cancel-in-progress: false}` ở cấp job; một step `uses: actions/deploy-pages@v5`. Workflow không có `concurrency` cấp trên. Job `check` không có `pages: write`.
- AC-14.f: `ci.yml`: `on.push.paths-ignore` và `on.pull_request.paths-ignore` đều `== ["site/**", ".github/workflows/site.yml"]`; `on.push.branches == ["master", "main"]`; 2 test pin job `action` vẫn xanh: `run_cli` `action::selftest::ac27_e_ci_action_job_runs_the_action_on_selftest` (gate `ci-action-pin`) và `acceptance` (feature `acceptance`) `m6a::action::ac27_e_ci_action_job` (gate `ci-action-pin-acceptance`).
- AC-14.g: `site/public/CNAME` có nội dung đúng `sendrook.dev` (cho phép 1 `\n` cuối); dist có `CNAME` cùng nội dung.
- AC-14.h: `actionlint .github/workflows/site.yml .github/workflows/ci.yml` exit 0. (gate `actionlint`)
- AC-14.i: biên: `release.yml` không đổi (AC-01.h) và `python3 -m unittest discover -s tools/release -p test_acceptance.py` xanh. (gate `release-tools`)

**AC-15 — domain + deploy thật (D11, chờ user)**
- AC-15.a: sendrook.dev đã mua; DNS có 4 bản ghi A `185.199.108.153`, `185.199.109.153`, `185.199.110.153`, `185.199.111.153`, 4 bản ghi AAAA `2606:50c0:8000::153` … `2606:50c0:8003::153`, TXT xác minh domain của GitHub [manual] — tài khoản registrar + DNS thật.
- AC-15.b: GitHub Settings → Pages: Source = GitHub Actions, Custom domain = `sendrook.dev`, Enforce HTTPS bật [manual] — thao tác trên tài khoản GitHub.
- AC-15.c: push lên `master` → run `site.yml` xanh cả 3 job [manual] — cần push + runner GitHub.
- AC-15.d: `curl -sI https://sendrook.dev/` và `https://sendrook.dev/vi/` trả `200`, chứng chỉ hợp lệ (`.dev` bắt buộc HTTPS) [manual] — mạng + DNS thật.

### Luật trích (nguyên văn mọi mã luật ở cột Nguồn)

- AR-20: "**1 request = 1 file `*.req.yaml`**, folder = thư mục + `_folder.yaml`. Thứ tự con lưu ở `order:` của file cha → kéo-thả chỉ đổi 1 file." — ARCHITECTURE.md §4
- AR-21: "Tên file = slug của tên hiển thị; trùng thì thêm hậu tố `-2`. Đổi tên request = rename file (git hiểu là move)." — ARCHITECTURE.md §4
- AR-24: "`sendrook.yaml` có `format_version: 1`. Bản mới đọc được mọi bản cũ qua migration tiến (forward-only); gặp version cao hơn mình → mở chỉ-đọc + cảnh báo, không ghi đè." — ARCHITECTURE.md §4
- AR-72: "Log bằng `tracing`, ghi file local xoay vòng trong app-data. **Không telemetry.** Log không bao giờ chứa giá trị secret, header `Authorization`/`Cookie`, hay body (chỉ kích thước)." — ARCHITECTURE.md §9 (site: không analytics/tracker, D5)
- AR-112: "License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI." — ARCHITECTURE.md §14 (site: footer ghi license; astro, starlight là MIT)
- AR-123: "Thiếu bản dịch → rơi về `en`, rồi về `code`; không bao giờ hiện chuỗi rỗng. CI kiểm mọi key có ở `en` thì cũng có ở `vi` (báo key thiếu/thừa)." — ARCHITECTURE.md §15 (site: kiểm cặp trang en/vi, không để bản fallback thay bản vi)
- AR-126: "Layout chịu được độ dài chữ thay đổi (tiếng Việt dài hơn tiếng Anh ~30%): không cố định chiều rộng nút/tab theo chữ, cắt chữ có tooltip; CSS dùng thuộc tính logic (`margin-inline-start`…) để sẵn sàng RTL; font mặc định hiển thị đủ dấu tiếng Việt + CJK." — ARCHITECTURE.md §15
- Luật nền (không ở cột Nguồn): AR-121 ("**Một nguồn bản dịch: Project Fluent (`.ftl`)** ở `locales/<lang>/*.ftl` …") áp cho **app**; site tách khỏi app (D1) nên chuỗi của site nằm trong `site/src/i18n/*.ts` và nội dung docs, **không** thêm vào `locales/` (`crates/i18n/build.rs` nhúng mọi `.ftl` vào app, test parity đòi id giống nhau). AR-22 ("Ghi file **deterministic** …"), AR-23 (ghi atomic), AR-26 (body nhị phân lưu đường dẫn tương đối) được mô tả trong trang định dạng như kiến thức cho người dùng, không có mệnh đề riêng.

### Chuyển phase (mã của phase này nhưng không có AC ở đây)

| Mã | Chuyển sang | Lý do |
|----|-------------|-------|
| — | — | — |

## Hợp đồng chung (mọi task + test nghiệm thu được bám; đổi → báo orchestrator)

**Gói** (`site/package.json`, T1): `{"name": "sendrook-site", "private": true, "type": "module", "packageManager": "pnpm@10.28.1"}`; `dependencies`: `astro` `^7.5.3`, `@astrojs/starlight` `^0.43.4`; `devDependencies`: `@astrojs/check`, `typescript`; `scripts`: `"dev": "astro dev"`, `"build": "astro build"`, `"preview": "astro preview"`, `"check": "astro check"`, `"check:dist": "node scripts/check-dist.mjs --src src"`, `"check:layout": "node scripts/layout.mjs"`, `"test": "node --test \"tests/unit/*.test.mjs\""`. Node ≥ 22.23.4 (`engines.node`). Không thêm dependency nào khác trong phase (task sau T1 không đụng `package.json`/lockfile). pnpm 10 chặn build script của dependency: nếu `sharp`/`esbuild` cần, khai `pnpm.onlyBuiltDependencies` trong `site/package.json` (T1).

**Build ra đâu:** `site/astro.config.mjs` đặt `outDir: process.env.SITE_DIST || './dist'` và `cacheDir: process.env.SITE_DIST ? process.env.SITE_DIST + '-cache' : './node_modules/.astro'` (cache riêng mỗi build, D14). Mọi test/script đọc dist từ `process.env.SITE_DIST`, mặc định `<repo>/site/dist` (tính từ `import.meta.url`, không từ cwd). `[verify:]` của task dùng `SITE_DIST` riêng trong `/tmp` để các task chạy song song không ghi chung một thư mục build. T3–T6 chạy mỗi task trong worktree engine riêng (`engine_worktree open`), verify bắt đầu bằng `pnpm -C site install --frozen-lockfile --offline` (store pnpm đã có gói từ T1). **Luật dev:** build lỗi ở file nằm ngoài `[file:]` của task → báo lỗi (ghi vào kết quả task, báo orchestrator), KHÔNG sửa file đó (D14). Định dạng build `directory` (mặc định Astro): trang `/x/` → `dist/x/index.html`; link nội bộ luôn kết thúc bằng `/`.

**Đường dẫn (12 trang + 404):**

| en | vi | File nguồn en / vi | Task |
|----|----|--------------------|------|
| `/` | `/vi/` | `site/src/pages/index.astro` / `site/src/pages/vi/index.astro` | T3 |
| `/download/` | `/vi/download/` | `site/src/pages/download.astro` / `site/src/pages/vi/download.astro` | T4 |
| `/docs/` | `/vi/docs/` | `site/src/content/docs/docs/index.md` / `site/src/content/docs/vi/docs/index.md` | T1 |
| `/docs/quick-start/` | `/vi/docs/quick-start/` | `…/docs/docs/quick-start.md` / `…/docs/vi/docs/quick-start.md` | T5 |
| `/docs/cli/` | `/vi/docs/cli/` | `…/docs/docs/cli.md` / `…/docs/vi/docs/cli.md` | T6 |
| `/docs/collection-format/` | `/vi/docs/collection-format/` | `…/docs/docs/collection-format.md` / `…/docs/vi/docs/collection-format.md` | T5 |

`404.html` do Starlight sinh. Không trang nào khác.

**Astro + Starlight** (`site/astro.config.mjs`, T1): `site: 'https://sendrook.dev'`, không `base`; `integrations: [starlight({ title: 'Sendrook', defaultLocale: 'root', locales: { root: { label: 'English', lang: 'en' }, vi: { label: 'Tiếng Việt', lang: 'vi' } }, social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/dante241/sendrook' }], logo: { src: './src/assets/logo.svg' }, customCss: ['./src/styles/tokens.css', './src/styles/starlight.css'], sidebar: [{ label: 'Docs', translations: { vi: 'Tài liệu' }, items: [{ autogenerate: { directory: 'docs' } }] }] (Starlight 0.43 không nhận `autogenerate` cùng `translations` trong một nhóm) })]`. Starlight tự sinh cấu hình i18n của Astro tương đương D3 (`defaultLocale: 'en'`, `prefixDefaultLocale: false`); không thêm khối `i18n` cấp trên nếu Starlight báo trùng (xem NEEDS-CONFIRM N1). Thứ tự sidebar qua frontmatter `sidebar.order`: index 0, quick-start 1, cli 2, collection-format 3. Frontmatter mỗi trang docs có `title` + `description`.

**Khung trang tự viết** (T1): `site/src/layouts/Base.astro` props `{ lang: 'en' | 'vi'; title: string; description: string }`, slot = nội dung `<main>`; render `<html lang>`, `<title>`, `<meta name="description">`, `<link rel="alternate" hreflang="en|vi" href="https://sendrook.dev…">` của cặp, favicon `/favicon.svg`, `<header>` (logo → trang chủ, link Tải về, Tài liệu (`/docs/quick-start/`), GitHub, nút chuyển ngôn ngữ = `<a hreflang="vi|en" href="<trang cặp>">`), `<main>`, `<footer>` ("MIT OR Apache-2.0" + `<a href="https://github.com/dante241/sendrook">`). `site/src/i18n/ui.ts`: `export type Lang = 'en' | 'vi'`; `export const ui: Record<Lang, Record<string, string>>` (chuỗi header/footer/nút); `export function t(lang: Lang, key: string): string`; `export function localePath(lang: Lang, path: string): string` (`('vi','/download/')` → `/vi/download/`, `('en','/download/')` → `/download/`); `export function counterpart(pathname: string): string` (`/vi/docs/cli/` → `/docs/cli/`, `/download/` → `/vi/download/`, `/` → `/vi/`, `/vi/` → `/`). Chuỗi riêng của trang nằm trong module của task đó (`site/src/i18n/home.ts`, `site/src/i18n/download.ts`), không sửa `ui.ts`.

**Giao diện** (T1): `site/src/styles/tokens.css` chép giá trị màu/chữ từ `app/ui/src/lib/styles/tokens.css` (`--bg`, `--bg-2`, `--fg`, `--fg-2`, `--accent`, `--link`, `--focus`, `--font`, `--mono`, khoảng cách, bo góc) cho light + `@media (prefers-color-scheme: dark)` cho dark; một accent (`#0a64d6` / `#2472e0`), link dark `#7aacff`; font hệ thống, không webfont. `site/src/styles/site.css` cho trang tự viết; `site/src/styles/starlight.css` gán `--sl-color-*` / `--sl-font` từ token. Starlight giữ bộ chọn theme mặc định (auto theo `prefers-color-scheme`). Logo `site/src/assets/logo.svg` + favicon `site/public/favicon.svg` = copy `docs/design/sendrook-ui/logo/sendrook-app-icon.svg`. CSS chỉ dùng thuộc tính logic (AC-12.c). Không `cursor: pointer` tự thêm; chuyển động ≤ 200 ms và tắt khi `prefers-reduced-motion`.

**Trang chủ** (T3): `site/src/components/Home.astro` props `{ lang: Lang }`, dùng `Base`; phần tính năng `id="features"` (≥ 6 `<li>`); ảnh: hero + ≥ 3 ảnh tính năng, mỗi ảnh `<picture>` = `<source media="(prefers-color-scheme: dark)" srcset="<ảnh dark>">` + `<img src="<ảnh light>" alt width height>`, URL lấy qua `getImage()` của `astro:assets` từ `site/src/assets/screens/`; hero `loading="eager"` `fetchpriority="high"`, ảnh khác `loading="lazy"`. Hai trang `index.astro` chỉ render `<Home lang="en|vi" />`.

**Trang tải về** (T4): `site/src/components/Download.astro` props `{ lang: Lang }`; nội dung theo AC-05; lệnh lấy nguyên văn từ README dòng 14–15; không hard-code số phiên bản.

**Ảnh** (T2): `site/src/assets/screens/<tên gốc>.png` = copy byte-y-nguyên từ `agents/planning/sendrook/phases/M12A-ai-assistant/evidence/fidelity/app/` (tối thiểu `main-light.png`, `main-dark-dark.png` + 3 cặp light/dark tính năng, gợi ý `loadtest-*`, `git-*`, `apidesign-*` hoặc `assistant-*`). Không ảnh mockup. Chú thích ảnh không ghi Windows/Linux.

**Bộ kiểm dist** (T7): `node site/scripts/check-dist.mjs [--dist <dir>] [--src <dir>] [--only <kind,…>]`; kinds: `links`, `external`, `parity`, `locale-links`, `weight`, `fonts`, `emdash`, `logical-css` (`logical-css` và `emdash` phần nguồn chỉ chạy khi có `--src`); `parity` gồm cả luật fallback AC-02.e; `locale-links` theo AC-02.f (nút chuyển = `<a hreflang>`). In mỗi finding một dòng `<kind> <file>: <message>`, cuối in `N findings`; exit 1 khi có finding, 0 khi không. Export cho test: `export function checkDist({ dist, src, only }): Finding[]`, `type Finding = { kind: string; file: string; message: string }`; `file` = đường dẫn tương đối với dist (với kind nguồn: tương đối với `src`), phân cách `/`, vd `vi/download/index.html`. `message` là chữ tự do cho người đọc: test KHÔNG assert nội dung `message`, chỉ `kind` + `file` (+ `width`/`theme` ở bộ kiểm bố cục). Chỉ dùng thư viện chuẩn của Node.

**Bộ kiểm bố cục** (T8): `node site/scripts/layout.mjs [--dist <dir>] [--out <dir>] [--self-test]`; phục vụ dist bằng `node:http` trên `127.0.0.1:0`; Chrome từ `CHROME_PATH`, mặc định `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome` (macOS) hoặc `google-chrome` trên PATH (Linux); mỗi trang × `[375, 768, 1280]` × `['light', 'dark']` (`Emulation.setEmulatedMedia` `prefers-color-scheme`), cao 900; kinds `hscroll`, `overlap`, `clip`, `contrast`, `external`, `theme`; ghi `<out>/REPORT.md` + `<out>/`report.json` (`{ combos: number, findings: LayoutFinding[] }`, `type LayoutFinding = Finding & { width: number; theme: 'light' | 'dark' }`, `file` tương đối với dist như trên; `out` mặc định thư mục tạm); exit 1 khi có finding. Trên Linux (`process.platform === 'linux'`) Chrome chạy thêm `--no-sandbox`; Chrome không khởi động được hoặc không kết nối được DevTools → in lỗi và exit 2 (không bao giờ exit 0). Ý tưởng `pageChecks` lấy từ `tools/fidelity/responsive.js` (chép, không import, không sửa file đó). Chỉ dùng thư viện chuẩn của Node (WebSocket global).

**Danh sách lệnh CLI** (T6): `site/scripts/cli-commands.mjs` export `cliCommands(source: string): string[]` (biến thể của `enum Command { … }` ở độ sâu ngoặc 1 → kebab-case chữ thường, theo thứ tự khai báo; parse đếm `{`/`}`), `missingCommands(html: string, commands: string[]): string[]` (lệnh thiếu `id="sendrook-<c>"` hoặc thiếu `<code>` bắt đầu `sendrook <c>`), `cliFlags(sources: string[]): string[]` (cờ dài theo AC-08.f từ nội dung các file `crates/cli/src/{main,run,load,mock,mcp}.rs`, dạng `--x`) và `missingFlags(html: string, sources: string[]): string[]` (token `--x` trong dòng code/`<code>` bắt đầu `sendrook ` không có trong `cliFlags(sources)`, theo thứ tự xuất hiện, không trùng). Nguồn sự thật = file `crates/cli/src/main.rs` đọc như text (không build, không chạy `sendrook --help`).

**Workflow** (T9): `.github/workflows/site.yml` jobs `check` → `build` → `deploy` theo AC-14; `build` và `deploy` có nguyên văn `if: github.event_name != 'pull_request'`; `deploy` có `concurrency: { group: pages, cancel-in-progress: false }` ở cấp job (không đặt cấp workflow, để run PR không huỷ deploy đang chờ); `check` cài pnpm (`pnpm/action-setup@v4`, `package_json_file: site/package.json`) + Node 24 (`actions/setup-node@v4`, `cache: pnpm`, `cache-dependency-path: site/pnpm-lock.yaml`), đặt `CHROME_PATH: /usr/bin/google-chrome` cho `check:layout`. `ci.yml` chỉ thêm `paths-ignore` (không đổi job). `site/public/CNAME`.

**Test**: unit của task ở `site/tests/unit/<tên>.test.mjs` (`node:test`, chạy `node --test site/tests/unit/<file>`); workflow test `site/tests/unit/test_workflows.py` (unittest + PyYAML; trong PyYAML khoá `on` đọc thành `True`: dùng `doc.get('on', doc.get(True))`). Nghiệm thu T0 ở `site/tests/acceptance/` (`*.test.mjs` + `test_ci.py`), tên test theo mệnh đề (`ac05_c_install_commands_verbatim`), đọc dist từ `SITE_DIST`/`site/dist`, tự parse HTML bằng thư viện chuẩn (không thêm dependency).

### Sở hữu file

| File / thư mục | Task |
|----------------|------|
| `site/package.json`, `site/pnpm-lock.yaml`, `site/astro.config.mjs`, `site/tsconfig.json`, `site/src/content.config.ts`, `site/src/layouts/Base.astro`, `site/src/i18n/ui.ts`, `site/src/routeData.ts` (Starlight route middleware: trang 404 không có alternates, link site-title kết thúc bằng `/`), `site/src/styles/*`, `site/src/assets/logo.svg`, `site/public/favicon.svg`, `site/src/content/docs/docs/index.md`, `site/src/content/docs/vi/docs/index.md`, `.gitignore`, `site/tests/unit/scaffold.test.mjs` | T1 |
| `site/src/assets/screens/`, `site/tests/unit/screens.test.mjs` | T2 |
| `site/src/components/Home.astro`, `site/src/i18n/home.ts`, `site/src/pages/index.astro`, `site/src/pages/vi/index.astro`, `site/tests/unit/home.test.mjs` | T3 |
| `site/src/components/Download.astro`, `site/src/i18n/download.ts`, `site/src/pages/download.astro`, `site/src/pages/vi/download.astro`, `site/tests/unit/download.test.mjs` | T4 |
| `site/src/content/docs/{,vi/}docs/quick-start.md`, `…/collection-format.md`, `site/tests/unit/docs.test.mjs` | T5 |
| `site/src/content/docs/{,vi/}docs/cli.md`, `site/scripts/cli-commands.mjs`, `site/tests/unit/cli-docs.test.mjs` | T6 |
| `site/scripts/check-dist.mjs`, `site/tests/unit/check-dist.test.mjs` | T7 |
| `site/scripts/layout.mjs`, `site/tests/unit/layout.test.mjs` | T8 |
| `.github/workflows/site.yml`, `.github/workflows/ci.yml`, `site/public/CNAME`, `site/tests/unit/test_workflows.py` | T9 |
| `site/tests/acceptance/` | T0 |

## Decisions

| # | Quyết định | Ai quyết |
|---|-----------|----------|
| D1 | Website = phase M14 sau M13; domain sendrook.dev; site Astro tĩnh trong `site/` của repo này; deploy miễn phí bằng GitHub Pages; nội dung đầu: trang chủ, tải về, docs (bắt đầu nhanh, CLI, định dạng collection); tiếng Anh + tiếng Việt; tách khỏi app. | user 2026-12-21 |
| D2 | Astro 7 + `@astrojs/starlight` cho `/docs`; trang chủ và tải về là trang Astro tự viết. `site/` là dự án pnpm riêng (`package.json` có `packageManager` pnpm@10.28.1, lockfile riêng), không workspace chung với `app/ui`. `.gitignore` thêm `/site/node_modules`, `/site/dist`, `/site/.astro`. | auto |
| D3 | Tiếng Anh ở gốc, tiếng Việt dưới `/vi/` (i18n chỉ qua `locales` của Starlight với `root` = en, `vi` = vi; KHÔNG thêm khối `i18n` cấp trên của Astro: Starlight tự sinh cấu hình tương đương `defaultLocale: 'en'`, `prefixDefaultLocale: false`; sửa ở plan-review 1); mọi trang có ở cả hai ngôn ngữ, có nút chuyển ngôn ngữ; chữ tiếng Việt theo quy ước của app (không em dash, AR-121..126, CSS thuộc tính logic). | auto |
| D4 | Nhận diện từ `DESIGN.md` / `app/ui/src/lib/styles/tokens.css` (một accent, font hệ thống, light + dark theo `prefers-color-scheme`); logo từ `docs/design/sendrook-ui/logo/`; ảnh = ảnh chụp UI thật (light/dark), không mockup; giọng theo `PRODUCT.md` ("Quiet, precise, native"). Không có mockup → không AC fidelity; vẻ ngoài user duyệt ở ship ([manual]); phần đo được có test: không cuộn ngang / chồng / cắt chữ ở 375, 768, 1280 px, cả hai ngôn ngữ, cả hai theme; contrast chữ thân ≥ 4.5. | auto |
| D5 | Không tracking, không analytics, không request bên thứ ba: mọi trang build chỉ tải asset cùng origin (không font/CDN ngoài); link tới github.com là thẻ `<a>` thường. (AR-72) | auto |
| D6 | Trang tải về không ghi cứng phiên bản: link `https://github.com/dante241/sendrook/releases/latest`, tên asset theo RELEASING.md; hiện `brew install dante241/tap/sendrook`, `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked` (nguyên văn README dòng 15), yêu cầu OS (macOS 11+, Windows 10+, Linux webkit2gtk-4.1), ghi chú Gatekeeper/SmartScreen khi chưa ký. | auto |
| D7 | Docs CLI viết từ định nghĩa clap + `locales/{en,vi}/cli.ftl`, không từ README cũ; test đỏ khi một lệnh con của `crates/cli` thiếu ở trang CLI ở bất kỳ ngôn ngữ nào. Nguồn sự thật = `enum Command` trong `crates/cli/src/main.rs` đọc như text (không build binary). | auto |
| D8 | Docs định dạng collection theo ARCHITECTURE.md §4 (AR-20..AR-26) và `examples/` / `action/selftest/`; bắt đầu nhanh = cài đặt → mở/tạo workspace → gửi request → chạy bằng CLI. | auto |
| D9 | CI: `.github/workflows/site.yml` mới (push master, `paths: [site/**, .github/workflows/site.yml]` + `workflow_dispatch`): checkout → `withastro/action@v6` (`path: site`) → `actions/deploy-pages@v5`, quyền `contents: read`, `pages: write`, `id-token: write`, environment `github-pages`; ở PR đụng `site/**`, job `check` vẫn build site và chạy mọi bộ kiểm; chỉ job `build` (tạo artifact Pages) và `deploy` bị bỏ qua (sửa chữ ở plan-review 1). `ci.yml` thêm `paths-ignore` cho `site/**` và `site.yml`. `public/CNAME` = `sendrook.dev`; Astro `site: 'https://sendrook.dev'`. | auto |
| D10 | Kiểm không cần mạng: `pnpm -C site build`, `pnpm -C site check`, bộ kiểm link trong repo trên `site/dist` (mọi href/src nội bộ trỏ tới file đã build, cả hai ngôn ngữ), kiểm không request ngoài trên HTML/CSS (D5), kiểm cặp trang en/vi, kiểm bố cục bằng Chrome headless (script node trong `site/scripts/`, lấy ý `pageChecks` của `tools/fidelity`, không dùng URL fixture của nó) cho các độ rộng D4, ngân sách dung lượng (HTML+CSS+JS trang chủ, không tính ảnh, ≤ 150 KB; ảnh lazy trừ hero). Test là script node/`node:test` trong `site/`, không thêm binary test Rust, không đổi `app/ui`. | auto |
| D11 | Mua sendrook.dev, DNS (4 A 185.199.108-111.153 + 4 AAAA 2606:50c0:8000-8003::153, TXT xác minh), GitHub Settings → Pages source = Actions + custom domain + Enforce HTTPS, và push để chạy deploy đầu: mệnh đề [manual] (AC-15); phase ship được khi chúng còn NEEDS-CONFIRM. | NEEDS-CONFIRM (user) |
| D12 | `homepage` trong `Cargo.toml` / `tauri.conf.json` giữ `https://github.com/dante241/sendrook` (M13 đã pin); đổi sang sendrook.dev là thay đổi sau, khi domain đã chạy. | auto |
| D13 | Task thiết kế site dùng skill `impeccable` (`~/.omp/skills/impeccable/SKILL.md`) + luật anti-slop của `design-taste-frontend`; KHÔNG dùng `assp-skill` (chỉ cho 8 Sync Dev). | auto |
| D14 | Build song song: T3–T6 chạy mỗi task trong worktree engine riêng (`engine_worktree open`); verify bắt đầu bằng `pnpm -C site install --frozen-lockfile --offline`; `astro.config` dùng `cacheDir` riêng suy từ `SITE_DIST`; dev gặp lỗi build ở file ngoài `[file:]` của task → báo, không sửa file đó. Vì: 4 task build cả `site/src` dùng chung, file dở của task khác làm đỏ verify và đẩy dev sửa file không thuộc mình. | auto (plan-review 1) |
| D15 | `typescript` ghim `^6` trong `site/package.json`: npm `latest` 7.x là bản native không có API compiler, `@astrojs/check` đòi `^5 \|\| ^6`. | auto (plan-review 1) |
| D16 | `concurrency: pages` đặt ở job `deploy`, không ở cấp workflow: workflow chạy cả ở PR, group cấp workflow để run PR huỷ deploy đang chờ. | auto (plan-review 1) |
| D17 | Docs CLI kiểm cả cờ: mọi `--x` trong lệnh `sendrook …` của docs phải là cờ dài có thật trong `crates/cli/src/{main,run,load,mock,mcp}.rs` hoặc cờ toàn cục (`--help`, `--version`, `--lang`) (AC-08.f). Vì: README đã lệch clap (thiếu lệnh, thiếu reporter `html`). | auto (plan-review 1) |
| D18 | `layout.mjs --self-test --dist <dir>` chạy self-test trên trang trong `<dir>` (thay trang self-test có sẵn) để test được nhánh thiếu kind → exit 1 (AC-11.g). | auto, go |

## NEEDS-CONFIRM (trình gate 2)

**User:**
- D11 / AC-15: mua domain, DNS, bật Pages, Enforce HTTPS, push lần đầu. Ai: user. Khi nào: sau khi phase ship (không chặn ship).

**Writer (điểm phải tự chọn để viết hợp đồng; duyệt hoặc sửa):**
- N1: (đã giải ở plan-review 1 → D3) i18n chỉ qua `locales` của Starlight, không khối `i18n` cấp trên.
- N2: ảnh = bản copy byte-y-nguyên các ảnh chụp UI thật đã có ở `phases/M12A-ai-assistant/evidence/fidelity/app/` (Chrome headless, dữ liệu fixture, font dự phòng, giao diện macOS) thay vì chụp mới; dùng chung cho en và vi (UI tiếng Anh; chỉ có `main-vi` light, không có bản dark vi). Muốn ảnh UI tiếng Việt cho `/vi/` → thêm task chụp.
- N3: trang docs nằm dưới `/docs/…` nhờ đặt file ở `src/content/docs/docs/` (Starlight lấy đường dẫn từ vị trí file); có thêm trang tổng quan `/docs/` (T1) để Starlight có nội dung khi dựng khung.
- N4: trang chủ hiện ≥ 4 ảnh (hero + 3 tính năng); con số 4 là lựa chọn của writer để AC đo được.
- N5: chưa thêm dòng cho `site/**` vào bảng rule `.omp/rules` (ngoài phạm vi file của phase); review dùng `impeccable` + AC.
- N6: `check:layout` chạy trong CI trên `ubuntu-latest` với `/usr/bin/google-chrome` + `--no-sandbox` (AppArmor của ubuntu-24.04 có thể chặn sandbox); Chrome không chạy → exit 2, bước đỏ chứ không bị bỏ qua. Lần chạy `site.yml` thật đầu tiên chứng minh.

## 🗺 Bổ sung bản đồ (chép từ `research/scout-content.md` + `research/scout-tech.md`)

- Chưa có site: không `site/`, không workflow Pages, không CNAME. `.github/workflows/` chỉ có `ci.yml` (jobs `test`, `msrv`, `deny`, `action`; chạy mọi push/PR, không lọc path) và `release.yml` (tag `v*`; `tools/release/test_acceptance.py::test_ac12_b_triggers_and_permissions` pin trigger + quyền, không sửa).
- Không có dự án JS ở gốc; `app/ui` là dự án pnpm độc lập (`pnpm@10.28.1`). Thêm `pnpm-workspace.yaml` ở gốc phá lockfile + `--frozen-lockfile` của `app/ui`. Không thêm package của site vào `app/ui/package.json` (allowlist trong `acceptance_m2/contract.rs`).
- Chuỗi của site không vào `locales/`: `crates/i18n/build.rs` nhúng mọi `.ftl` vào app; parity test đòi id giống nhau.
- Nội dung site không được chép cụm khoá bí mật minisign (`app/src-tauri/tests/distribution.rs::ac10_g_no_minisign_secret_key_in_tracked_files` quét mọi file tracked).
- `ci.yml` job `action` bị pin bởi `crates/cli/tests/run_cli/action/selftest.rs::ac27_e_ci_action_job_runs_the_action_on_selftest` và `acceptance_m5a/m6a/action.rs::ac27_e_ci_action_job`: chỉ thêm `paths-ignore` ở `on`, không đụng job.
- `tools/fidelity/responsive.js`: `pageChecks()` (clip/overlap/hscroll, không export), `launch()`, `connect()`, `SETTLE`; chờ `html[data-fixture-ready]` và URL `?fixture=` nên không trỏ được vào site → chép ý vào `site/scripts/layout.mjs`.
- Chrome 159 có ở `/Applications/Google Chrome.app`; không có lychee/linkinator/vnu → bộ kiểm link tự viết.
- Starlight với `locales.root` tự đặt i18n của Astro; bản vi thiếu → Starlight hiện bản en kèm thông báo (fallback) → AC-02.e bắt.
- `.dev` nằm trong HSTS preload: site không vào được tới khi GitHub cấp chứng chỉ (AC-15.d). Custom domain với source Actions đặt trong Settings; `public/CNAME` vô hại.
- Nguồn nội dung: tagline README dòng 3; điểm bán hàng `PRODUCT.md`; lệnh cài đặt README dòng 9–18; asset + caveat `RELEASING.md` dòng 23, 42–43; lệnh/cờ CLI `crates/cli/src/main.rs` (`Command`), `run.rs`/`load.rs`/`mock.rs`/`mcp.rs` (`*Args`), help `locales/{en,vi}/cli.ftl` (`cli-<cmd>-about`, `cli-help-import|export`), exit code + biến môi trường `docs/knowledge/modules/cli.md`; định dạng ARCHITECTURE §4 + `action/selftest/**` + `CURRENT_FORMAT_VERSION` (`crates/model/src/lib.rs`).
- Quy ước tiếng Việt (từ `locales/vi/*.ftl`): giữ thuật ngữ sản phẩm tiếng Anh (workspace, collection, request, environment, mock server, MCP, plugin), dịch hành động, dùng dấu "…".
- Muốn đổi lệnh cài đặt → sửa README + RELEASING trước, rồi `Download.astro`. Muốn thêm lệnh con CLI → clap + `cli.ftl` en/vi → trang `/docs/cli/` (test T6 đỏ tới khi có).

## Plan-review notes (điền sau Step 3.5 nếu có chạy)

**Vòng 1 (4 lens, đều NEEDS-FIX; findings ở `research/plan-review-1-*.md`) → đã sửa:**
- phụ thuộc: T3–T6 worktree riêng + install `--offline` + `cacheDir` riêng + luật "lỗi build ngoài `[file:]` → báo, không sửa" (D14); test T5 chỉ kiểm 4 trang của mình (AC-06.c toàn docs ở T0/TZ); skill T1 `impeccable, design-taste-frontend`, T2 `karpathy-guidelines`; gate `accept-ci`, `workflows-unit` thêm `env -u SITE_DIST`.
- hợp đồng + mệnh đề: AC-02.e thêm `<h1>`/`<title>` trùng bản en + thông báo fallback Starlight (kind `parity` của T7 có fixture); `Finding.file` tương đối với dist, layout thêm `width`/`theme`, test không assert `message`; nút chuyển ngôn ngữ = `<a hreflang>` (AC-02.f); AC-06.b/.c định nghĩa dòng = `.ec-line`, vị trí link = index trong HTML `<main>`; `if: github.event_name != 'pull_request'` nguyên văn.
- nguồn + phủ: T3 kiểm AC-03.e/.f chỉ ở `/`, `/vi/`; T4 nhận `[AC: AC-03,AC-05]` cho `/download/`, `/vi/download/`; AC-08.f + `cliFlags`/`missingFlags` (D17), parse enum đếm ngoặc, fixture `Serve { port: u16 }`; AC-03.b không phân biệt hoa thường; AC-05.e ghi nguồn; D9 sửa chữ; gate thêm pin thứ hai `ci-action-pin-acceptance`.
- verify + rủi ro: `typescript` `^6` (D15, AC-01.a); `concurrency` chỉ ở job `deploy` (D16, AC-14.e); `layout.mjs` `--no-sandbox` trên Linux, Chrome lỗi → exit 2; D3 chỉ dùng `locales.root` (giải N1).

---

**Phase DONE khi mọi AC PASS, ghi ở M14-VERIFICATION.md (NEEDS-CONFIRM → `ship.md` Step 2.6). AC FAIL → không ship.**
