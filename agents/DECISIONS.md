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
