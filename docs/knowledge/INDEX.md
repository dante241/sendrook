# Knowledge map — Sendrook

Long-lived notes on how the code works. Anchored by symbol names (no line numbers). Rules live in `agents/planning/sendrook/ARCHITECTURE.md`; link, don't copy.

| Area | File | Covers |
|---|---|---|
| Workspace files | [modules/workspace.md](modules/workspace.md) | `sendrook-workspace`: on-disk layout, slugs, `FileIndex`, atomic save |
| HTTP transport | [modules/http.md](modules/http.md) | `sendrook-http`: own HTTP/1.1 codec, h2, TLS, proxies, redirects, body encode/decode/spill |
| Send pipeline | [flows/send-request.md](flows/send-request.md) | CLI → `Engine` → `sendrook_http::send` → response |
