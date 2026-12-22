# DECISIONS (8sync managed — append-only)

_empty_

## 2026-11-15 — Sendrook architecture (gate 1)
- Rust Cargo workspace; core crates không phụ thuộc UI, GUI (Tauri 2 + Svelte 5 + CodeMirror 6) và CLI là adapter mỏng.
- Workspace lưu YAML, 1 request = 1 file (git-friendly); history/cookie ở SQLite app-data; secret ở OS keychain.
- HTTP: reqwest + rustls; script: rquickjs với API tập con `pm.*`.
- Lý do + phase: agents/planning/sendrook/PROJECT.md (Key Decisions).
- 2026-11-15: ARCHITECTURE.md (AR-01…AR-112) đã chốt — luật cứng mọi phase. HTTP đổi sang hyper + tokio-rustls (thay reqwest); chuẩn hành vi Postman; workspace trust; MIT OR Apache-2.0.
- 2026-11-16: i18n (Fluent, vi + en) làm từ M1 (UC38), không để M2 — user chốt khi đóng M0.
- 2026-11-16: Commit trong `/feature go` giữ dạng `<type>: M<x> - T<n> …` của skill feature (user chốt; luật ckit cấm mã kế hoạch chỉ áp cho comment/test trong code).
- 2026-11-16: Tên test nghiệm thu mang mã kế hoạch (`ac_NN_*`, `acceptance_m1`) được giữ nguyên, và `.serena/` vẫn được track trong git — user chốt khi đóng M1.

## 2026-12-22 — M14 website (chi tiết: phases/M14-website/M14-CONTEXT.md)
- Site tĩnh `site/` (dự án pnpm riêng): Astro + Starlight cho `/docs`, trang chủ và tải về tự viết.
- Tiếng Anh ở `/`, tiếng Việt ở `/vi/` (chỉ `locales` của Starlight); mọi trang có cả hai ngôn ngữ.
- Không tracking, không analytics, không request ra ngoài: mọi asset cùng origin.
- Deploy GitHub Pages bằng `.github/workflows/site.yml`; `ci.yml` có `paths-ignore` cho `site/**` và `site.yml`.
- Ảnh trên site là ảnh chụp UI thật (light/dark), không mockup; trang tải về không ghi cứng phiên bản (`releases/latest`).
- Bố cục kiểm bằng Chrome headless (375/768/1280 px, hai ngôn ngữ, hai theme); docs CLI kiểm với `enum Command` của clap.
- Domain sendrook.dev, DNS, Pages source + HTTPS, push đầu: user làm tay (AC-15 NEEDS-CONFIRM); `homepage` trong manifest giữ link GitHub tới khi domain chạy.
