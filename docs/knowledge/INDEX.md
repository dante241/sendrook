# Knowledge map — Sendrook

Long-lived notes on how the code works. Anchored by symbol names (no line numbers). Rules live in `agents/planning/sendrook/ARCHITECTURE.md`; link, don't copy.

| Area | File | Covers |
|---|---|---|
| Model | [modules/model.md](modules/model.md) | `sendrook-model`: `gen` feature (`Id::new`), request vs `ResolvedRequest` vs `SentRequest`, header origins, variables/environments, `SendContext`, `VarScopes`, template DTOs, `Auth` / `WireAuth`, secret/OAuth2/cookie/network DTOs |
| Auth schemes | [modules/auth.md](modules/auth.md) | `sendrook-auth` (pure): Basic, Digest, SigV4, JWT, OAuth1, OAuth2 (sans-IO) + PKCE; time/nonce injected; test vectors; layering |
| Templates | [modules/template.md](modules/template.md) | `sendrook-template` (pure): `tokenize`/`resolve`/`analyze`/`references`, dynamic/`process.env`/`response(…)` tokens, warnings |
| Workspace files | [modules/workspace.md](modules/workspace.md) | `sendrook-workspace`: on-disk layout, slugs, `FileIndex`, atomic save, example files + `format_version: 2`, variables/container headers/`environments/*.env.yaml` + `format_version: 3`, auth/secret rows + `format_version: 4`, `.gitignore` |
| HTTP transport | [modules/http.md](modules/http.md) | `sendrook-http`: own HTTP/1.1 codec, h2, TLS + client certs, proxies (`ProxyResolver`, PAC, `NO_PROXY`), cookie jar, per-hop wire auth (Digest/SigV4), redirects, body encode/decode/spill, header origins on the wire |
| Engine | [modules/engine.md](modules/engine.md) | `sendrook-engine`: `EngineShared` + `WorkspaceRegistry`, session, tree ops + undo, drafts/conflicts, watcher, response snapshots, filter/diff worker, examples + docs, console, variables/environments/inherited headers/chaining + chain cache, `vars_revision`, settings revision, per-window local state, secret store (`SecretStore`), auth resolve + OAuth2 tokens, cookie jar persistence, network options, plaintext-secret scan |
| Desktop shell | [modules/app.md](modules/app.md) | `sendrook-app` (Tauri): commands (incl. `env_*`, `vars_context`, `item_config_*`, `secret_*`, `auth_oauth2_*`, `cookie_*`), capabilities, bindings, windows + tab ownership, targeted events (`auth://<flow_id>`, `cookies://changed`), menu, startup, worker mode |
| UI | [modules/ui.md](modules/ui.md) | `app/ui` Svelte: command catalog, palette, shortcuts, stores, editor/viewer, environments + prompt dialog, template highlight, inherited headers, auth editor + OAuth2 panel, secret column + unlock, cookies dialog, network settings, leak quick-fix, response tools, docs/examples, console, accessibility, IPC mock, data-testid |
| Translations | [modules/i18n.md](modules/i18n.md) | `sendrook-i18n`: Fluent locales, `Translator` fallback, error/warning codes |
| Tests | [modules/tests.md](modules/tests.md) | feature-gated acceptance suites, layering/purity checks, release-only perf budgets, shared tokenizer fixture, UI acceptance harness |
| Send pipeline | [flows/send-request.md](flows/send-request.md) | CLI `send` flags / app `request_send` (prompt check) → `Engine::run` (chained dependencies, interpolation, inherited headers) → console → `sendrook_http::send` → snapshot → owner's `response://<tab>` |
| Open workspace | [flows/open-workspace.md](flows/open-workspace.md) | open/switch in a window → registry (shared engine per root) + watcher → per-window local state → `workspace://changed` |
| Detach tab | [flows/detach-tab.md](flows/detach-tab.md) | `window_detach` → hidden target → `window_ready` → owner change → `window://detached`; window close |
| Response tools | [flows/response-tools.md](flows/response-tools.md) | snapshot rotation → filter (JSONPath / jq worker) / diff documents → examples save/open → docs |
| Accessibility | [modules/ui.md#accessibility-keyboard--screen-reader](modules/ui.md#accessibility-keyboard--screen-reader) | keyboard tree/tabs/splitters, modal focus, live regions, contrast tests, manual screen-reader checks |
