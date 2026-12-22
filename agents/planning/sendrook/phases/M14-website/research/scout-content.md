I couldn't save the report to `agents/planning/sendrook/phases/M14-website/research/scout-content.md` because this session has no tool that can write files. The full report is below so you can save it as is.

# Scout: content and assets for the M14 website (sendrook.dev)

## Summary
- **No website exists yet.** There is no `site/` folder, no Pages workflow, no `CNAME`, and no Astro. sendrook.dev appears only in `ROADMAP.md` (M14 line) and `STATE.md`. `.github/workflows/` holds only `ci.yml` and `release.yml`. The domain matches the app identifier `dev.sendrook.app`, which appears in `tauri.conf.json`, `crates/engine/src/paths.rs` (`APP_IDENTIFIER`) and `crates/cli/src/main.rs`.
- **No release is out yet.** The repo has no tags and HEAD (`49fbd6c`) is local and unpushed. So `releases/latest` and `brew install dante241/tap/sendrook` fail today. The download page must not promise or hard-code a version, and its links will 404 until the first tag is published.
- **Copy can be reused as is.** `README.md` (install, CLI, workspace format), `PRODUCT.md` (purpose and voice), CHANGELOG `[Unreleased] › Added` (features, but in Vietnamese) and the en/vi `cli.ftl` help strings (CLI reference in both languages) cover most of the text.
- **Brand assets exist:**
  - Logo SVGs and a 1024 px icon in `docs/design/sendrook-ui/logo/`.
  - Colour, type and spacing tokens in `DESIGN.md` and `app/ui/src/lib/styles/tokens.css`.
  - 59 design mockup PNGs at 1440×900.
  - Headless-Chrome captures of the real UI, light, dark and Vietnamese.
- **The README is out of date.** Its CLI section lists only `init`, `send`, `run` and `mcp`. The binary also has `load`, `import`, `export` and `mock`, and `run` also offers an `html` reporter. The website docs should come from the clap and `cli.ftl` definitions, not from the README.

## Files
- `PRODUCT.md`: users, purpose, personality ("Quiet, precise, native"), anti-references, no em dashes.
- `DESIGN.md`: YAML frontmatter with colours, typography, radii and spacing, plus rules such as One Accent, no ghost cards and motion of 200 ms or less.
- `README.md`: install section, CLI examples, exit codes, MCP setup, workspace format and an example `.req.yaml`. Licence line: "MIT OR Apache-2.0".
- `RELEASING.md`: list of release assets (step 6); the Gatekeeper and SmartScreen caveat; Homebrew 404 until the draft is published (step 7).
- `CHANGELOG.md`: written in Vietnamese. `[Unreleased]` has `### Changed` from line 8 and `### Added` from line 20 (updates, installers, CLI distribution, AI assistant, agent mode, MCP server, WASM plugins, themes, templates, variable cards…). There is no `## [0.1.0]` section yet.
- `ARCHITECTURE.md`:
  - §4 file format (AR-20…AR-26).
  - AR-72: no telemetry.
  - AR-112: licence MIT OR Apache-2.0.
  - AR-121…AR-126: i18n through Fluent `.ftl`, Vietnamese strings about 30% longer, logical CSS properties.
- `Cargo.toml` `[workspace.package]`: `version = "0.1.0"`, `rust-version = "1.98"`, `license`, `repository`/`homepage` = `https://github.com/dante241/sendrook`. `homepage` could later point to `https://sendrook.dev`; it is also set in `tauri.conf.json` `bundle.homepage`.
- `app/src-tauri/tauri.conf.json`:
  - `productName` = "Sendrook"; `shortDescription` = "Local-first API client".
  - `copyright` = "Copyright © 2026 Sendrook contributors. MIT OR Apache-2.0."
  - `minimumSystemVersion` = "11.0".
  - deb depends on `libwebkit2gtk-4.1-0` and `libgtk-3-0`.
  - Updater endpoint: `https://github.com/dante241/sendrook/releases/latest/download/latest.json`.
- `.github/workflows/release.yml`:
  - App builds: aarch64 and x86_64 apple-darwin, x86_64-pc-windows-msvc, x86_64-unknown-linux-gnu (ubuntu-22.04).
  - CLI builds: the same four targets.
  - Homebrew job pushes to `dante241/homebrew-tap`.
- `.github/workflows/ci.yml`: runs on every push to master/main and on every PR, with no `paths` filter. A site-only commit therefore runs the full Rust and UI matrix.
- `LICENSE-MIT`, `LICENSE-APACHE` at the repo root.
- `docs/design/sendrook-ui/logo/`: `sendrook-app-icon.svg` (purple gradient `#7B6CF6`→`#3A2BB8`, white mark, rx 22 squircle), `sendrook-app-icon-1024.png`, `sendrook-mono.svg`, `sendrook-mono-dark.svg`, `Logo2.dc.html`.
- `app/src-tauri/icons/`: `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.icns`, `icon.ico`.
- `docs/design/sendrook-ui/screens/*.png`: 59 mockups at 1440×900 (Design System pages are taller), rendered with fallback fonts rather than SF Pro (`UI-HANDOFF.md` §1). Marketing candidates: `Main`, `MainDark`, `MainVi`, `Welcome(Dark)`, `Runner(Dark)`, `Git(Dark)`, `GraphQL(Dark)`, `Realtime(Dark)`, `Grpc`, `McpClient`, `Assistant(Dark)`, `LoadTest`, `ApiDesign`, `Environments(Dark)`, `History(Dark)`, `Import(Dark)`, `CommandPalette(Dark)`, `Extensions`, `CodeSnippet`, `ScriptsTests`.
- `agents/planning/sendrook/phases/*/evidence/fidelity/app/*.png`: captures of the real UI (Svelte fixture screens in headless Chrome at device scale 1; `tools/fidelity/README.md`). The latest full set is in `M12A-ai-assistant/evidence/fidelity/app/`: `main-light`, `main-dark-dark`, `main-vi`, `welcome-*`, `settings-*`, `palette-*`, `git-*`, `apidesign-*`, `loadtest-*`, `extensions-*`, `assistant-*`, `auth-types-light`. `M10-git-collab` has graphql, realtime, grpc, mcp, import, cookies and code-snippet. `M13`: `update-light`.
- `docs/design/sendrook-ui/tokens/tokens.json` (146 tokens, 73 dark overrides) and `mac.css`; the app's own token sheet is `app/ui/src/lib/styles/tokens.css` (plus `components.css`, `base.css`).
- `crates/cli/src/main.rs`: `Cli`, `Command::{Init, Send, Run, Load, Import, Export, Mock, Mcp}`, `SendArgs`, `ImportArgs`, `ExportArgs`. Help text is attached in `command()` with `mut_arg`. Flags live in `run.rs` `RunArgs`, `load.rs` `LoadArgs`, `mock.rs` `MockArgs` and `mcp.rs` `McpArgs`.
- `docs/knowledge/modules/cli.md`: the full exit-code table for every command, environment variables (`SENDROOK_DATA_DIR`, `SENDROOK_SECRET_STORE`, `SENDROOK_SECRETS_PASSPHRASE`) and the `--lang` order.
- `locales/en/cli.ftl`, `locales/vi/cli.ftl`: per-command and per-flag help in both languages (`cli-<cmd>-about`, `cli-help-import|export`, `cli-send-*`, `cli-run-*`, `cli-load-*`, `cli-mock-*`, `cli-mcp-*`).
- `action.yml` and `docs/knowledge/flows/github-action.md`: the GitHub Action "Sendrook run" (inputs `path`, `env`, `trust`, `args`, `working-directory`, `sendrook-path`, `artifact-name`), for a "CI" docs page.
- `action/selftest/`: a small real workspace for format docs:
  - `sendrook.yaml`: `format_version: 6`, `order`.
  - `collections/selftest/_collection.yaml`
  - `health.req.yaml`: GET `{{baseUrl}}/health` with assertion `status eq 200`.
  - `environments/ci.env.yaml`
- `crates/model/src/lib.rs`: `CURRENT_FORMAT_VERSION = 11`, `CREATE_FORMAT_VERSION = 1`. `docs/knowledge/modules/model.md` gives `min_format_version` per request kind (7 GraphQL/WS/SSE, 8 gRPC/MCP, 9 Socket.IO, 10 MQTT/SOAP, 11 plugin auth).
- `agents/PREFERENCES.md`: empty (`_empty_`). There are no written Vietnamese wording rules beyond what the existing `.ftl` files show.

## Architecture (how a site relates)
- The AR rules govern the app and crates. None of them covers a web folder. The relevant spirit:
  - AR-72 no telemetry: the site should have no analytics or trackers.
  - AR-112 licence.
  - AR-121…AR-126 i18n: en and vi, logical CSS, Vietnamese strings about 30% longer.
  - PRODUCT/DESIGN voice: plain, no em dashes, no marketing colour.
- The app's Fluent `.ftl` files are UI-only (`build.rs` embeds every `.ftl` under `locales/` into the binary). Website strings must not go into `locales/`. They would ship inside the app and break the parity tests, which require identical ids in en and vi.
- `app/ui` uses pnpm 10.28.1 with Node 22 in CI. A `site/` would be a separate pnpm project; do not add it to the `app/ui` lockfile.

## Facts the site must state (verbatim sources)
- **Tagline and purpose** (README line 3): "Local-first API client (Postman / Insomnia alternative) written in Rust. Collections are plain YAML files you can commit to git; the same engine powers the desktop app and the `sendrook` CLI."
- **Selling points** (PRODUCT.md): opens fast, light on memory, no account or cloud sync, one request per text file so collections diff and merge cleanly, the same collection runs in CI.
- **Desktop platforms:**
  - macOS `.dmg` for Apple silicon and Intel; minimum macOS 11.0.
  - Windows `.msi` (x86_64).
  - Linux `.AppImage` and `.deb` (x86_64; built on ubuntu-22.04; deb needs libwebkit2gtk-4.1).
  - Download link: `https://github.com/dante241/sendrook/releases/latest`.
- **Updates:** the app checks once a day, can be turned off in Settings › Privacy, has Check for Updates… in the app menu, and installs only when you ask. It sends nothing else (CHANGELOG).
- **Unsigned-build caveat** (RELEASING): until the certificates exist, the macOS app is ad-hoc signed and not notarized. Gatekeeper blocks the first open until the user allows it in System Settings › Privacy & Security. The `.msi` is unsigned, so SmartScreen warns.
- **CLI install** (README, exact):
  ```sh
  brew install dante241/tap/sendrook                                              # macOS, Linux x86_64
  cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked  # from source, Rust 1.98+
  ```
  Or download `sendrook-<version>-<target>.tar.gz` (`.zip` on Windows), check it against its `.sha256`, and put `sendrook` on your `PATH`. CLI targets: macOS arm64 and x86_64, Linux x86_64, Windows x86_64.
- **Build from source:** Rust 1.98+, `cargo build --release`.
- **Licence:** MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
- **Privacy:** no account, no telemetry (AR-72). The AI assistant is off by default and has no Sendrook server. The MCP server is off by default, loopback only.

## Docs sources to adapt
- **Quick start:**
  1. Install.
  2. `sendrook init my-api --name "My API"`.
  3. Write or open a `.req.yaml`.
  4. `sendrook send …`.
  5. `sendrook run my-api --env Staging`.
  6. Optionally use the GitHub Action.

  The README has no app-side quick start; Welcome/Onboarding mockups exist.
- **CLI reference:** commands and about-strings from `cli.ftl` (en/vi), flags from the clap structs, exit codes from `docs/knowledge/modules/cli.md`. JSON documents: `sendrook.send/1`, `sendrook.run/1`, `sendrook.load/1`. MCP client setup: README (Claude Code `claude mcp add --transport http sendrook http://127.0.0.1:7731/mcp …`, Claude Desktop JSON).
- **Collection format:**
  - Layout: README "Workspace format" plus ARCHITECTURE §4 (adds `environments/*.env.yaml` and `.sendrook/local.yaml`).
  - Rules: one request per file, slug file names with `-2` on clashes, deterministic YAML, atomic writes, forward-only `format_version` (current 11; a newer file opens read-only).
  - Example files: `action/selftest/**`.
  - Settings inheritance: `timeout_ms`, `follow_redirects`, `max_redirects`, `verify_tls`, `proxy`, `client_cert`, `spill_bytes`; the closest one wins.
- **Importers and exporters:**
  - Import: Postman, Insomnia, OpenAPI 3, Swagger 2.0, Bruno, HAR, curl.
  - Export: code snippets, Postman, HAR, OpenAPI 3 (`cli-help-import|export`).

## Feature list for a features section (from ROADMAP, all shipped)
- **Core:** HTTP/1.1 (exact header case and order), HTTP/2, timing breakdown, history, command palette, diff and filters (JSONPath/jq).
- **Variables and auth:**
  - Environments and variables, secrets in the keychain.
  - Auth: Basic, Bearer, OAuth2 PKCE, AWS SigV4, JWT, OAuth1, device code.
  - Cookies, proxy/PAC/CA/client certificates.
- **Interop:** import and export (above).
- **Scripts and runs:**
  - Scripts with a `pm.*` subset; workspace trust.
  - Runner GUI and CLI: data files, JUnit/JSON/HTML reports.
  - Load testing (GUI and CLI); scheduled monitors.
- **Protocols:** GraphQL including subscriptions, WebSocket, SSE, Socket.IO, gRPC (reflection, streaming), MCP client, MQTT 3.1.1/5, SOAP/WSDL.
- **API design and git:** OpenAPI design and lint with sync to collections; mock server; git inside the app.
- **Extensibility and AI:**
  - Themes (built-ins: Sendrook Default and Nord), templates and snippets.
  - WASM plugins (sandboxed, permissions).
  - AI assistant (bring your own provider: gateway, Anthropic, OpenAI-compatible, Ollama) with agent mode; local MCP server.
- **Platform:** macOS, Windows, Linux; English and Vietnamese UI.

## Gaps
- **No real-OS screenshots.** No native window, traffic lights or vibrancy, and nothing from Windows or Linux. Mockups and fidelity captures use fallback fonts. There is also no Open Graph image, no favicon set made for the web (only app icons and logo SVGs), no GIF or video, and no wordmark or lockup file separate from the icon.
- **Mixed language.** The CHANGELOG and much of the design docs are in Vietnamese. English feature copy must be written; the README and `cli.ftl` en are the only English prose sources.
- **The CHANGELOG has no released version** and `release.yml` uses releaseBody "See CHANGELOG.md…". A site "what's new" or release-notes page would show nothing until the first tag.
- **No release exists**, so there is no stable download URL or version string. Link to `releases/latest` and let it 404 until then, or show a "coming soon" state.
- **No written Vietnamese style guide** (PREFERENCES is empty). From `locales/vi/*.ftl`, the convention is: keep product terms in English (workspace, collection, request, environment, mock server, MCP, plugin), translate actions ("Kiểm tra cập nhật…", "Cài đặt…", "Ghi chú phát hành"), and use the typographic ellipsis "…".
- **The brand colour differs from the UI accent.** The icon gradient is purple `#7B6CF6`→`#3A2BB8`; the UI accent is blue `#0A64D6` (dark `#2472E0`). Decide which drives the site.
- **The README CLI section is out of date** (no `load`, `import`, `export`, `mock`; `run` reporters lack `html`).

## Bổ sung bản đồ
- **Entry points:**
  - Site copy: `README.md` (Install, CLI, Workspace format), `PRODUCT.md`.
  - Brand: `DESIGN.md` frontmatter, `docs/design/sendrook-ui/logo/*`.
  - Screenshots: `docs/design/sendrook-ui/screens/*.png` and `agents/planning/sendrook/phases/M12A-ai-assistant/evidence/fidelity/app/*.png`.
  - CLI reference: `crates/cli/src/main.rs` (`Command`, `command()`) and `locales/{en,vi}/cli.ftl`.
  - Format: ARCHITECTURE §4, `action/selftest/`.
- **To do X, change A then B:**
  - New CLI flag shown on the site: clap struct field, then `cli-*` keys en and vi, then the site CLI page (copy, or generate from `cli.ftl`).
  - Install command changes: `RELEASING.md` and README Install first, then the site download page. Keep them identical.
  - Site domain: add `site/public/CNAME` (or a Pages custom domain), then optionally update `Cargo.toml` `homepage` and `tauri.conf.json` `bundle.homepage` (the bundle metadata, the About link).
  - Site deploy: a new `.github/workflows/pages.yml` with `paths: [site/**]`, and `paths-ignore: [site/**]` on `ci.yml`, or every site edit runs the full three-OS Rust matrix.
- **Traps:**
  - Do not put website strings in `locales/`. `crates/i18n/build.rs` embeds every `.ftl` into the app, and the parity tests require the same ids in en and vi.
  - `release.yml` triggers on `v*` tags only; a Pages workflow must not reuse the `contents: write` permissions pattern (Pages needs `pages: write` and `id-token: write`).
  - `brew` links 404 while a release is still a draft (RELEASING step 7).
  - Mockup PNGs show fallback fonts and a macOS-only design; do not caption them as Windows or Linux.
  - Copy rules: no em dashes (PRODUCT, DESIGN), no `cursor: pointer`, and no decorative motion over 200 ms if the site follows DESIGN.md. These are app rules; whether they bind the site is a decision for the plan.
  - Root `LICENSE-*` cover the site too; screenshots and logos have no separate licence note.