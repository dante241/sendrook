# DECISIONS (8sync managed — append-only)

_empty_

## 2026-11-15 — Sendrook architecture (gate 1)
- Rust Cargo workspace; core crates không phụ thuộc UI, GUI (Tauri 2 + Svelte 5 + CodeMirror 6) và CLI là adapter mỏng.
- Workspace lưu YAML, 1 request = 1 file (git-friendly); history/cookie ở SQLite app-data; secret ở OS keychain.
- HTTP: reqwest + rustls; script: rquickjs với API tập con `pm.*`.
- Lý do + phase: agents/planning/sendrook/PROJECT.md (Key Decisions).
