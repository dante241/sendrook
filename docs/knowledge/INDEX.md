# Knowledge map — Sendrook

Long-lived notes on how the code works. Anchored by symbol names (no line numbers). Rules live in `agents/planning/sendrook/ARCHITECTURE.md`; link, don't copy.

| Area | File | Covers |
|---|---|---|
| Workspace files | [modules/workspace.md](modules/workspace.md) | `sendrook-workspace`: on-disk layout, slugs, `FileIndex`, atomic save |
| HTTP transport | [modules/http.md](modules/http.md) | `sendrook-http`: own HTTP/1.1 codec, h2, TLS, proxies, redirects, body encode/decode/spill |
| Engine | [modules/engine.md](modules/engine.md) | `sendrook-engine`: session, tree ops + undo, drafts/conflicts, watcher reload, response paging, path guard |
| Desktop shell | [modules/app.md](modules/app.md) | `sendrook-app` (Tauri): commands, capabilities, bindings, menu, startup, user settings |
| UI | [modules/ui.md](modules/ui.md) | `app/ui` Svelte: stores, editor/viewer, IPC mock, data-testid |
| Translations | [modules/i18n.md](modules/i18n.md) | `sendrook-i18n`: Fluent locales, `Translator` fallback, error codes |
| Send pipeline | [flows/send-request.md](flows/send-request.md) | CLI / app `request_send` → `Engine::execute` → `sendrook_http::send` → response |
| Open workspace | [flows/open-workspace.md](flows/open-workspace.md) | open/switch in UI → engine install + watcher → `workspace://changed` |
