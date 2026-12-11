# Flow: send a request

One pipeline for CLI and app: `Engine::execute(id, ctx, cancel)` (CLI) and `Engine::send_for_tab(tab, id, ctx, cancel)` (app) both call `Engine::run` in `crates/engine/src/send.rs`, which sends the chained dependencies first and then the request, each through `send_one` → private `resolve` → `interpolate` (`vars.rs`). Every send, dependency or not, is recorded in the console. Variables, chaining and the cache: [modules/engine.md](../modules/engine.md#variables-environments-chaining).

```mermaid
sequenceDiagram
  participant CLI as sendrook send
  participant UI as responses.send (app/ui)
  participant A as request_send (commands/request.rs)
  participant E as Engine
  participant C as ConsoleStore
  participant H as sendrook_http::send
  CLI->>E: EngineShared::new(SharedOptions{secret_store per SENDROOK_SECRET_STORE, network: Env + --cacert}), open_request_file(path), secret_unlock_blocking(SENDROOK_SECRETS_PASSPHRASE)?, cookies_import_json(--cookie-jar)?, find_environment_blocking(--env), read_env_file(--env-file)
  CLI->>E: execute_blocking(id, SendContext{environment, env_file_vars, overrides: --var, strict}, cancel); then cookies_export_json → --cookie-jar file
  UI->>UI: commitEdits(), listenWindow response://<tabId>
  UI->>A: ipc.call('request_send', {tabId, id: requestId, promptAnswers})
  A->>E: check_tab, send_context → missing_prompts(id, ctx)
  E-->>A: unanswered prompts (request + dependencies it would send)
  A-->>UI: non-empty → Err template.prompt_required {keys, default:<key>} (no Started, nothing sent)
  UI->>UI: PromptVariablesDialog → answers → request_send again once (Cancel → nothing sent)
  A->>A: start_send (caller owns the tab; cancels a previous send in it), emit Started to caller, spawn finish_send
  A->>E: send_for_tab(tabId, requestId, ctx, cancel) → run(id, ctx, cancel, Some(tabId))
  E->>E: send_files (local.yaml active_env + .env), chain::plan (targets, cycles, prompts, dependencies to send)
  loop each dependency (post-order, once), then the request
    E->>E: secret_fills: values of the secrets this send references (session SecretCache, else the store off the lock; locked → secret.locked, nothing sent)
    E->>E: interpolate: draft-or-saved request, scopes (+ secret values), merged headers + origins, effective_auth + auth fields, prompts, template resolve, strict
    E->>E: resolve: settings user.defaults < workspace < collection < folders < request; fill_path_params; relative paths joined to root
    E->>E: check_files (body/multipart, unless allow_outside_workspace) + check_cert (tree client cert; default cert moved out) on blocking pool → workspace.path_outside{path}: begin + finish(Failed) = one console entry, nothing sent
    E->>E: apply_auth (session lock released): static auth headers/query, JWT/OAuth1 signature, OAuth2 access_token (token request = own console entry, same client cert), WireAuth for Digest/SigV4; generated values → secrets
    E->>C: begin(Origin{workspace, request, tab_id}, method, url, headers, warnings, secrets) → Running entry (redacted) → console://changed
    E->>E: network::send_options (CA paths, proxy resolver, client-cert rules + store passphrases) + cookies::jar
    E->>H: send(ResolvedRequest, SendOptions, cancel or child token) on engine runtime (per hop: jar Cookie, wire auth, Set-Cookie stored before redirects)
    H-->>E: Outcome (SentRequest headers carry their origin)
    E->>E: cookies::after_send (jar changed → save 0600 + CookiesChanged)
    E->>C: finish(Completed{sent, response, body prefix} | Failed(err) | Cancelled) → console://changed
    E->>E: ChainCache insert (request id, environment) when completed
  end
  E-->>CLI: ExecutionResult::{Completed{response, sent, warnings}, Cancelled}
  E->>E: send_for_tab: ResponseSnapshot → ResponseStore::rotate(tabId) (current → previous)
  E-->>A: Option<ResponseView{snapshot_id, previous_snapshot_id, source: live, warnings, …}>
  A->>A: end_send → current owner of tabId (may have changed by detach)
  A-->>UI: emit_to(owner) response://<tabId>: Completed(view) / Cancelled / Failed(ErrorInfo)
```

- `tabId` (UI-generated, `newTabId`) names the response slot and the event; `requestId` names what is resolved. They are different values.
- **Prompt lifecycle:** the app never sends a prepare command: `request_send` checks prompts synchronously (`send_context` → `Engine::missing_prompts`) before `Started`. `responses.send` restores the tab's previous state, asks through `promptVariables` (the `PromptVariablesDialog` mounted once in `App`), and calls `request_send` once more with the answers. Answers live for that one send: never written to drafts, `local.yaml`, settings or the console (they are masked there as secrets). The CLI never asks: a prompt variable needs `--var key=value`, else `template.prompt_required`, exit 1, nothing sent.
- **Environment per send:** `SendContext.environment` is `Active` in both the app and a CLI run without `--env`, so both read `active_env` from `.sendrook/local.yaml` at send time (no `local.yaml`, as in CI → no environment). The environment is captured once per send; chained dependencies run under the same one, and the chain cache is keyed by it.
- **Provenance:** each wire header carries `HeaderOrigin` (`collection`/`folder` with id + name, `request`, `auto`, `auth` with the id/name of the effective auth's owner, `cookie_jar`) from `merge_headers` / `apply_auth` / the transport jar through `ResolvedHeader` into `SentRequest.headers`; the Sent tab shows it (`originLabel`). The editor's inherited-header list (`request_inherited_headers`), inherited auth (`request_inherited_auth`) and highlight (`vars_context`) are presentation of the current tree, not of a past send; never recompute a sent header's origin from them.
- **Auth:** `effective_auth` takes the request's own auth unless it is `Inherit`, else the first non-`Inherit` auth among folders (inner → outer) then the collection (`ancestors_auth`); nothing found = `Auth::None`. Auth fields are interpolated with the request's scopes (`TemplateField::Auth { key }`). `apply_auth` runs after the session lock is released, after the path checks (`check_files`, `check_cert`) and before `console.begin`; an OAuth2 token fetch/refresh is its own console entry; an interactive grant (authorization code / device code) without a usable token fails with `auth.oauth2_login_required` (the CLI never opens a browser). A header the request already sends wins over the auth's (`auth.header_overridden` warning). `preview` (cURL export, auto headers) never fetches a token and shows generated values as `***`; a token kept in memory or the store (`warm_preview`) shows as `Bearer ***`.
- **Secrets:** secret values reach the send only as `scopes` values and are added to the send's `secrets`, so the console entry, warnings and errors carry `***`; `SentRequest` returned to the caller still has them (same as prompt answers).
- **Cookies & network:** the jar comes from `cookies::jar` (one per workspace, `<data_dir>/cookies/<workspace_id>.json`; the CLI has no `data_dir`, so its jar is in memory unless `--cookie-jar`); each hop adds matching cookies (origin `cookie_jar`) and stores `Set-Cookie` before following a redirect. `Secure` cookies are sent only over `https` — loopback `http` included. Proxy choice per URL comes from `NetworkSettings.proxy_mode` (`ProxyMode::{Off, System, Env, Manual, Pac}`) via `ProxyResolver`; `no_proxy` and per-node `RequestSettings.proxy` / `client_cert` are applied in `sendrook-http`.
- **Warnings:** template/path warnings are returned (`ExecutionResult.warnings`, `ResponseView.warnings`, console entry), never fatal unless `strict`. A header warning's `index` counts the merged wire list in a send, the request's own rows in `vars_context`.
- Side-effect-free consumers of the same resolve: `Engine::auto_headers` (`request_auto_headers`, active environment) and `Engine::export_snippet` (`request_export_snippet`, copy cURL / code snippet, chosen environment) use `preview` — dynamic and prompt tokens kept literal, no warnings turned into errors, no chained sends; `export_snippet` then masks credentials (`export_mask`, see [modules/engine.md](../modules/engine.md#import--export)).
- The console entry is redacted when recorded (`console_redact.rs`); warnings are kept even when the send fails or is cancelled. `SentRequest` returned to the caller is **not** redacted — only the console copy is.
- **History:** a send from a tab that reached `sendrook_http::send` (completed, or failed with a transport error) is recorded after its console entry ends, masked, on the blocking pool; the response event does not wait for it and carries `ResponseView.history_id`. Dependencies, OAuth2 token requests, cancelled sends, sends refused before the wire and the CLI are not recorded. See [history.md](history.md).
- `open_request_file`: the nearest `MANIFEST` workspace is used only if `FileIndex::path(id)` resolves to this exact file, else standalone (root = file dir).
- The app reads the body afterwards in pages (`response_text` / `response_bytes` / `response_search`) and filters/compares it by `snapshot_id` ([response-tools.md](response-tools.md)); see [modules/engine.md](../modules/engine.md).

## CLI `sendrook send`
- Flags (`SendArgs`): `-i/--include`, `--timing`, `--env <NAME_OR_ID>` (`find_environment_blocking`: id, else case-insensitive name; `env.not_found` / `env.ambiguous`), repeatable `--var KEY=VALUE` (`var_parser`: split at the first `=`, empty value allowed, later key wins; empty key or no `=` → clap error), `--env-file PATH` (`read_env_file`; `vars.env_file_invalid {path, line?}`), `--strict` (any template warning → `template.strict`, before any network, dependencies included), `--cookie-jar PATH` (JSON jar loaded before the send — a missing file is an empty jar — and written back only after a completed send by `write_private`: temp file `.<name>.tmp` beside it, 0600 on unix, renamed over the target, so an existing world-readable file becomes owner-only; IO failure → `cli.cookie_jar`), repeatable `--cacert PEM` (extra trusted CAs; the CLI always uses `ProxyMode::Env`: `HTTP(S)_PROXY` / `ALL_PROXY` / `NO_PROXY`). Help texts come from `cli.ftl` (`cli-send-env`, `cli-send-var`, `cli-send-env-file`, `cli-send-strict`, `cli-send-cookie-jar`, `cli-send-cacert`).
- Secrets in the CLI (`secret_store` in `crates/cli/src/main.rs`): `SENDROOK_SECRET_STORE` = `os` or unset (with `SENDROOK_SECRETS_PASSPHRASE`: engine default, OS keychain else `.sendrook/secrets.age`; without it: the keychain alone via `keychain()`, no keychain → `UnavailableStore`), `file` (age file only; needs the passphrase, else `UnavailableStore`), `none` (`UnavailableStore`). An unavailable store keeps `{{name}}` with warning `vars.secret_unavailable` (exit 0; `--strict` → exit 1, nothing sent), never `secret.locked`. `SENDROOK_SECRETS_PASSPHRASE` unlocks the age file through `secret_unlock_blocking` (wrong → `secret.bad_passphrase`); the CLI never prompts.
- Output: stdout = response body bytes only (`-i` adds status + headers); warnings go to stderr, one translated line each (`print_warnings`: `[code] message`, code + args only, never values); with `--strict` the blocking warnings are printed before the `error[template.strict]` line.
- Exit codes: 0 success (warnings included), 1 engine/output error (`error[<code>]: <translated>` on stderr), 130 cancelled (Ctrl-C), 2 clap usage error.

## Want to change X → touch
| Want | Change |
|---|---|
| New pipeline step (scripts) | `interpolate` / `resolve` / `apply_auth` in the engine — keep `run` the one path for GUI and CLI and `preview` the one path for previews |
| New request setting | field on `RequestSettings` → `overlay` → `effective`/`EffectiveSettings` → `SettingsSources` + `explain` → use in `sendrook-http` → `RequestSettings.svelte` → `settings.ftl` en + vi |
| Record more in the console | `ConsoleStore::begin` / `finish` (+ redaction in `Secrets`) → `ConsoleEntry` model → `ConsolePanel.svelte` |
| New CLI flag | field on `SendArgs` (`Command::Send`) → help text via `mut_arg` in `command` + key in `cli.ftl` en + vi → map it into `SendContext` in `send` → engine reads it in `run`/`interpolate` → errors reach stderr via `Translator::error`, warnings via `print_warnings` (`Translator::diagnostic`). CLI may only call `sendrook-engine` + `sendrook-model` (`crates/engine/tests/layering.rs`) |
| New per-send input from the app | field on `SendContext` (model) → `send_context` in `commands/request.rs` → `responses.send` (`request_send` args) → regen bindings |

## Traps
- `execute_blocking` / `find_environment_blocking` inside a tokio runtime return `engine.blocking_in_async` (call the async versions there).
- `Request.url` stores no query; params hold **decoded** values and the transport encodes them — storing encoded values double-encodes (`%20` → `%2520`).
- A path starting with `/` replaces the root in `root.join`; the guard must see absolute paths, `..` and symlinks (it canonicalizes both sides). Paths produced by templates are checked after interpolation.
- The CLI deletes a spilled body file itself; in the app the `ResponseSnapshot` owns it and its wire file (deleted when rotated out twice, on `close_response`, or engine drop — after the last reader — and on app quit by `on_exit` → `remove_response_files`, since a quitting app drops nothing). Dependency responses never reach a snapshot: `run` deletes their body files (`discard`).
- The response event goes to the tab's owner **when the send ends**, not to the window that started it; a tab cannot be detached while its send runs (`window.transfer_failed`).
- `request_send` must stay listener-before-send: `responses.send` listens on `response://<tab>` before each `request_send` call, including the retry with answers.
- No token fetch, keychain call or proxy/PAC lookup under the session lock: `apply_auth`, `secret_fills` and `network::send_options` run off it (a blocking keychain prompt or a 5 s PAC would freeze every window of the workspace).
- The cookie jar file is written by `cookies::after_send` only when the jar changed; `--cookie-jar` in the CLI is a separate JSON import/export (`cookies_import_json` / `cookies_export_json`), not the workspace's `cookies/<workspace_id>.json`.
- A send refused before the auth (path outside the workspace) must still leave one `Failed` console entry; the OAuth2 token request must not run first, it would present an unchecked client cert.
- Headless CI without a keychain: `os` mode without a passphrase must read as unavailable (warning), not locked (`secret.locked` would fail every run that cannot prompt).

## Verify
`cargo test -p sendrook-engine --test send_m1 --test path_outside --test execute --test console --test snapshots --test vars_send --test chain --test headers --test secrets_send --test auth --test oauth2 --test cookies --test network`, `cargo test -p sendrook-cli` (unit tests of `secret_store` / `write_private`) `--test vars_cli --test auth_net_cli`, `cargo test -p sendrook-cli --features acceptance --test acceptance_m3b`, `cargo test -p sendrook-app --test ipc --test windows`, `pnpm -C app/ui test src/lib/stores/responses src/lib/components/prompt`; smoke: `sendrook init demo` then `sendrook send <file> -i --timing --env Dev --var id=42 --cookie-jar jar.json`.
