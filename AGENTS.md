# AGENTS.md — guidance for AI working in `sendrook`

> Managed by **ckit**. AI tooling (omp, claude-code, cursor, opencode) MUST
> read this file at the start of every session.

<!-- ckit:skills:begin -->
## 🚨 Rules always-on → `~/.omp/agent/APPEND_SYSTEM.md`

Code-intel-first (codegraph · codebase-memory-mcp · serena qua `xd://` TRƯỚC grep/read) · memory + `agents/STATE.md` · loop C/D/E · doc-hygiene — **định nghĩa đầy đủ, KHÔNG lặp ở đây**: omp nhúng `~/.omp/agent/APPEND_SYSTEM.md` vào MỌI system prompt (không compact). Đọc file đó là luật bất biến.

## 🧩 Skills — CORE đọc ngay · SPECIALIST + on-demand đọc khi task khớp

Mỗi skill = 1 directory (Agent Skills open standard) có `SKILL.md` (frontmatter `name`+`description`). Project-local: `.omp/skills/<name>/`; global: `~/.omp/skills/<name>/`. Mỗi skill liệt kê 1 lần.

### ⛔ CORE always-on — mở `SKILL.md` NGAY, trước tool call đầu tiên (thứ tự = ưu tiên, đọc top-down)

  1. `/Users/tungnt2401/.omp/skills/codegraph/SKILL.md`
  2. `/Users/tungnt2401/.omp/skills/karpathy-guidelines/SKILL.md`
  3. `/Users/tungnt2401/.omp/skills/ponytail/SKILL.md`
  4. `/Users/tungnt2401/.omp/skills/8sync-cli/SKILL.md`

### 🧩 SPECIALIST always-on — biết khả năng, đọc body KHI task khớp

`impeccable` BẮT BUỘC mở body ngay khi có việc UI/design/redesign/audit (kèm `references/house/*`); `assp` copy/offer; `taste` chống slop; `image-routing` ảnh/diff/PDF.

- `assp-skill` — `/Users/tungnt2401/.omp/skills/assp-skill/SKILL.md`
- `impeccable` — `/Users/tungnt2401/.omp/skills/impeccable/SKILL.md`
- `design-taste-frontend` — `/Users/tungnt2401/.omp/skills/taste-skill/SKILL.md`
- `image-routing` — `/Users/tungnt2401/.omp/skills/image-routing/SKILL.md`
- `locate-anything` — `/Users/tungnt2401/.omp/skills/locate-anything/SKILL.md`

### 🔎 On-demand — tên = trigger; mở `SKILL.md` khi description khớp task

omp tự liệt kê mọi skill (name + description) trong system prompt — không lặp ở đây; đọc `skill://<name>` khi description khớp task.
<!-- ckit:skills:end -->

## Stack (auto-detected)
- Rust 2024 Cargo workspace (`crates/model|workspace|http|import|i18n|template|engine|cli` + app Tauri `app/src-tauri` = `sendrook-app`), MSRV 1.98; verify: `cargo fmt --all --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo deny check licenses bans` (acceptance + perf: `cargo test --release --workspace --all-features`).
- UI Svelte 5 + Vite + TypeScript (`app/ui`, pnpm); verify: `pnpm -C app/ui check && pnpm -C app/ui test && pnpm -C app/ui test:acceptance && pnpm -C app/ui build`.

## Project memory (đọc TRƯỚC khi bắt đầu bất kỳ task)

| File | Mục đích |
|---|---|
| `agents/PROJECT.md`     | facts cố định (stack, entrypoint, conventions) |
| `agents/KNOWLEDGE.md`   | append-only: AI học được gì về codebase |
| `agents/DECISIONS.md`   | append-only: quyết định kiến trúc |
| `agents/PREFERENCES.md` | append-only: user style preferences |
| `agents/STATE.md`       | việc đang dở, next-step concrete |
| `agents/NOTES.md`       | quick notes appended via `ckit note` |

Session memory được omp tự quản (retain/recall/auto-compact). Không cần capture tay.

## Conventions

- Cite code dạng `path/to/file.rs:23-58` hoặc `file.rs:23`.
- Commit + push + PR qua `ckit ship "msg"` (không git push thô).
- Screenshot UI / PDF / diff: ưu tiên `ckit shot|pdf-img|diff-img` thay vì
  dump text (tiết kiệm token 3-10×).
- Tìm symbol/file: `ckit find <kw>` (không gọi `rg`/`fd` thô).
- Ghi nhớ ý tưởng nhanh: `ckit note "..."` (append vào `agents/NOTES.md`).
