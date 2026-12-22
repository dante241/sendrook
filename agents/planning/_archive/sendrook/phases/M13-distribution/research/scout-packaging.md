# M13 scout — packaging, signing, updater, release, Homebrew, cargo install

Scope: UC25. Sources: repo files, crate source `~/.cargo/registry/src/index.crates.io-*/tauri-utils-2.10.2/src/config.rs`
(the config keys tauri 2.12.5 accepts), upstream `plugins-workspace/v2/plugins/updater`, v2.tauri.app docs.
Every web claim has a link. [INFERENCE] = not checked against source or a run.

## 1. Current state

- `app/src-tauri/tauri.conf.json`
  - `productName` = "Sendrook", `mainBinaryName` = "sendrook-app", `identifier` = "dev.sendrook.app".
    - The tauri CLI prints a warning (not an error) for an identifier ending in `.app`
      ([tauri-cli build.rs](https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-cli/src/build.rs)).
    - KEEP the identifier. `run()` feeds it to `sendrook_engine::default_data_dir`, so a change moves every user's data folder.
  - `build.beforeBuildCommand` = `pnpm -C ../ui build`; `frontendDist` = `../ui/dist`.
  - `app.macOSPrivateApi` = true. The transparent window needs it, which rules out the App Store but is fine for a notarized dmg (app.md traps).
  - `bundle`: `{active:true, targets:"all", icon:[32x32.png,128x128.png,128x128@2x.png,icon.icns,icon.ico]}`.
    - `"all"` = deb, rpm, appimage, nsis, msi, app, dmg (doc comment on `BundleConfig.targets`).
    - Missing today: `createUpdaterArtifacts`, `macOS.*`, `windows.*`, `linux.*`, `publisher`, `homepage`, `category`,
      `shortDescription`, `copyright`, `plugins.updater`.
  - `app/src-tauri/icons/` also holds `icon.png` (not listed in `icon`; Linux uses the png entries).
- `app/src-tauri/Cargo.toml` (`sendrook-app`, lib `sendrook_app`, bin `sendrook-app`)
  - `tauri` with feature `macos-private-api`; plugins `tauri-plugin-dialog` 2.8, `-notification` 2.8, `-opener` 2.7; `tauri-build` 2.7.
  - macOS-only deps: objc2 / objc2-app-kit / block2. Features: `acceptance` only.
  - No updater or process plugin.
- `app/src-tauri/build.rs`
  - Creates `../ui/dist`.
  - `AppManifest::new().commands(COMMANDS)`: an explicit IPC allowlist. Every new command goes into `COMMANDS` and into a capability.
- `app/ui/package.json`
  - `"tauri": "TAURI_APP_PATH=../src-tauri tauri"`, `@tauri-apps/cli` 2.12.4, `@tauri-apps/api` 2.12.4, pnpm 10.28.1.
  - So builds run as `pnpm -C app/ui tauri build …`.
- `.github/workflows/ci.yml`, jobs:
  - `test`: matrix `os: [ubuntu-latest, macos-latest, windows-latest]`.
    - Linux step: `apt-get install -y libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev`.
    - Steps: dtolnay/rust-toolchain@stable, Swatinem/rust-cache@v2, pnpm/action-setup@v4, setup-node@v4 (node 22);
      UI check/test/build; `cargo fmt`; `cargo fetch --locked`; clippy `--all-features`; `cargo test --workspace`;
      `cargo test --release --workspace --all-features`.
  - `msrv`: toolchain 1.98, `cargo check`.
  - `deny`: `EmbarkStudios/cargo-deny-action@v2` with `check licenses bans`. Advisories are NOT checked in CI.
  - `action`: self-test of the composite `action.yml`.
  - No tags or release triggers anywhere.
- `deny.toml`
  - Licenses allowed: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, ISC, BSD-2/3, Unicode-3.0, Zlib,
    CDLA-Permissive-2.0, MPL-2.0, CC0-1.0, plus the MIT-0 exception for borrow-or-share.
  - `[bans] wildcards="deny"`, `deny=[aws-lc-rs]`.
- Workspace `Cargo.toml` `[workspace.package]`
  - version 0.1.0, edition 2024, rust-version 1.98, license "MIT OR Apache-2.0",
    **repository = "https://github.com/sendrook/sendrook" → change to https://github.com/dante241/sendrook** (and add `homepage`).
  - That string appears nowhere else in the repo (grep).
  - No git dependencies. Path deps all live inside the repo.
- `crates/cli/Cargo.toml`
  - `sendrook-cli`, `[[bin]] name="sendrook"`.
  - Deps: engine, load, mcp-server, mock, model, platform, report, anyhow, clap, ctrlc. **No tauri, no UI.**

## 2. tauri-plugin-updater v2

- **Version:** latest 2.x is **2.14.1** (2026-10-28). It requires `tauri ^2.12` and the Rust minimum is 1.94; the repo MSRV of 1.98 is fine.
  - Sources: [lib.rs](https://lib.rs/crates/tauri-plugin-updater),
    [dure#369](https://github.com/hebbianai/dure/issues/369),
    [Cargo.toml](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/updater/Cargo.toml).
  - Add `tauri-plugin-updater = "2.14"` to `[workspace.dependencies]`.
  - Put it in the app's `[target.'cfg(any(target_os="macos", windows, target_os="linux"))'.dependencies]`.
  - Also add `tauri-plugin-process` (`app.restart()` is already in tauri core: `AppHandle::restart`, used by `app_restart`, so process is not required).
- **Dependencies and licenses:**
  - Default features `["rustls-tls","system-proxy","zip"]`; `rustls-tls = reqwest/rustls-no-provider + rustls{ring}`.
    → **no aws-lc-rs**, so the ban holds. Never enable `native-tls`.
  - New crates: reqwest 0.13, minisign-verify 0.3, infer 0.22, semver, time, tempfile, base64 0.23, zip 9 (Windows), tar/flate2, osakit (macOS).
  - All of these are MIT or Apache-2.0 [INFERENCE for osakit / minisign-verify; check with `cargo deny check licenses`].
  - Plugin license: MIT OR Apache-2.0 (workspace).
- **Rust API** ([docs](https://v2.tauri.app/plugin/updater/)):
  - Registration: `app.handle().plugin(tauri_plugin_updater::Builder::new().build())`
    (or `Builder::new().pubkey(..).target(..)`).
  - Check: `use tauri_plugin_updater::UpdaterExt;`, then
    `app.updater()?.check().await? -> Option<Update>`, or
    `app.updater_builder().endpoints(vec![Url])?.pubkey(..).timeout(..).header(..)?.version_comparator(..).on_before_exit(..).build()?.check()`.
  - Install: `Update{version, current_version, body, date, target, download_url, raw_json}`,
    then `update.download_and_install(on_chunk(usize, Option<u64>), on_finish).await` (or `download` + `install(bytes)`).
  - Windows quits the app automatically during install.
  - `tauri_plugin_updater::target()` gives the default `os-arch` key.
  - The official "Updater command" sample keeps the pending update in `PendingUpdate(Mutex<Option<Update>>)` and reports progress through `ipc::Channel`.
    → Fits "check automatically, download only on click": `update_check` stores the `Update`, `update_install` downloads it.
  - JS bindings are not needed if the work stays in Rust commands, and then no `updater:default` capability is needed.
- **Config:** `plugins.updater = {pubkey: "<content of .key.pub>", endpoints: [...], dangerousInsecureTransportProtocol?: bool, windows: {installMode: "passive"|"basicUi"|"quiet"}}`.
  - `pubkey` must be the key content, not a file path.
  - Endpoint variables: `{{current_version}}`, `{{target}}`, `{{arch}}`.
  - Use `https://github.com/dante241/sendrook/releases/latest/download/latest.json`: the only URL contacted.
    It redirects to `objects.githubusercontent.com` [INFERENCE: reqwest follows the redirect].
- **Build artifacts:** set `bundle.createUpdaterArtifacts: true` (the `"v1Compatible"` value exists but is not needed). Outputs:
  - macOS: `Sendrook.app.tar.gz` + `.sig`
  - Linux: `*.AppImage.sig` (the AppImage itself is reused)
  - Windows: `*.msi.sig` / `*-setup.exe.sig`
- **Keys and env vars:**
  - `pnpm -C app/ui tauri signer generate -w ~/.tauri/sendrook.key` writes a minisign key pair (`.key` + `.key.pub`) and asks for a password.
  - At build time: `TAURI_SIGNING_PRIVATE_KEY` (key content or path) + `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. `.env` files are ignored.
  - CI secrets: `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Losing the private key means no further updates for installed apps.
- **`latest.json` (static):**
  `{version, notes?, pub_date? (RFC 3339), platforms: {"darwin-aarch64": {signature, url}, "darwin-x86_64", "linux-x86_64", "windows-x86_64"}}`.
  - `signature` = content of the `.sig` file.
  - Every platform entry is validated before the version is read.
  - A dynamic server can answer 204 instead.
- **Testability:**
  - `UpdaterBuilder::endpoints` checks the scheme: release builds return `Error::InsecureTransportProtocol` for non-https endpoints
    unless `dangerousInsecureTransportProtocol` is set; debug builds only warn (`updater.rs` doc comment on `endpoints`).
    The download URL is never enforced, only warned about.
  - CI runs `cargo test --release`, so a test against `http://127.0.0.1` fails there.
    Options: `#[cfg(debug_assertions)]` on that test, or a test-only plugin config with `dangerousInsecureTransportProtocol:true`
    (set through the `tauri::test` mock context config), or a local https server (rcgen is already a dev-dep).
  - Upstream's own tests use `tauri::test::mock_app()` + `restore_update(json)` + `update.verify(bytes)` with a throwaway key pair.
    `UpdaterBuilder::new` is internal, so app tests go through `app.updater_builder()` after the plugin is registered on a mock app [INFERENCE].
  - Recommended: keep the decision logic (once/day, Settings switch, last-check timestamp) in a pure function or a small port,
    tested without network; plus one http round-trip test (debug-only or https) against a local server serving `latest.json` signed by a test key.

## 3. macOS (dmg, signing, notarization, entitlements)

- **Config keys** under `bundle.macOS` (tauri-utils `MacConfig`):
  - `signingIdentity` (env override `APPLE_SIGNING_IDENTITY`)
  - `hardenedRuntime` (default **true**)
  - `entitlements` (path to plist)
  - `minimumSystemVersion`, `infoPlist` (or an `Info.plist` next to `tauri.conf.json`), `providerShortName`, `exceptionDomain`, `files`
  - `dmg: {windowSize, appPosition, applicationFolderPosition, background}`
- **Ad-hoc:** `"signingIdentity": "-"` ([docs](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)). Gatekeeper still blocks downloads (user must allow in Privacy & Security).
  - Keep `"-"` in the base config; CI overrides it with `APPLE_SIGNING_IDENTITY` when the secret exists [INFERENCE: env wins over config].
- **CI certificate:** `APPLE_CERTIFICATE` (base64 .p12) + `APPLE_CERTIFICATE_PASSWORD` (+ `KEYCHAIN_PASSWORD` if you import the keychain manually); tauri-action imports it when these are set.
- **Notarization env**, two alternatives:
  - App Store Connect API: `APPLE_API_ISSUER` + `APPLE_API_KEY` + `APPLE_API_KEY_PATH`
  - Apple ID: `APPLE_ID` + `APPLE_PASSWORD` (app-specific password) + `APPLE_TEAM_ID`
  - `--skip-stapling` skips stapling. A Developer ID certificate requires notarization.
- **Entitlements file** (new `app/src-tauri/Entitlements.plist`, referenced as `"entitlements": "./Entitlements.plist"`):
  `com.apple.security.cs.allow-jit` = true, `com.apple.security.cs.allow-unsigned-executable-memory` = true.
  - Why both: wasmtime 51 Cranelift does not use `MAP_JIT`, so `allow-jit` alone is not enough (ROADMAP "M11B → M13", `docs/knowledge/modules/plugin.md` traps).
  - The only place that builds `wasmtime::Config` is `crates/plugin/src/runtime.rs` (`Runtime::new`).
  - Without the entitlements, the hardened-runtime build dies on the first plugin call.
  - Check whether WKWebView needs anything else: it does not for a non-sandboxed app. No App Sandbox entitlement (not an App Store build).
- **Verify on the built app:**
  - `codesign -d --entitlements :- target/release/bundle/macos/Sendrook.app` (shows both keys)
  - `codesign -dv --verbose=4 …` (flags `0x10002(adhoc,runtime)` for ad-hoc + hardened)
  - `codesign --verify --deep --strict …`
  - signed build only: `spctl -a -vv`
  - Real proof: run the ad-hoc + hardened build and call the `examples/plugins/token-auth` plugin (M11B AC-37 manual).

## 4. Windows msi (WiX) and Linux AppImage/deb

- **Targets:** replace `"all"` with `["app","dmg","msi","appimage","deb"]`. This drops rpm and nsis; each OS builds only its own subset.
  - The updater on Windows then uses the msi (tauri-action `updaterJsonPreferNsis` default false).
- **Windows** `bundle.windows`:
  - `digestAlgorithm` ("sha256"), `certificateThumbprint`, `timestampUrl`, `tsp`
  - `signCommand` (`{cmd,args}` or a string with `%1`, e.g. Azure Artifact Signing `artifact-signing-cli … %1`, relic for Key Vault)
  - `wix: {upgradeCode, language, template, fragmentPaths, …}`, `webviewInstallMode`, `allowDowngrades` (default true)
  - [docs](https://v2.tauri.app/distribute/sign/windows/)
  - **TRAP:** a `signCommand` whose tool is missing on the runner breaks every build.
    Keep signing keys out of the base config; pass them via `tauri build --config tauri.windows-sign.json`
    (or the `TAURI_CONFIG` env var) only when the secret exists.
  - Fix `wix.upgradeCode` (a UUID) now so later msi versions upgrade in place.
  - msi builds only on Windows (`windows-latest` has WiX available to the bundler).
  - MSI versions must be numeric: a semver pre-release such as `0.1.0-beta.1` fails the WiX bundle. Use plain `x.y.z` tags [INFERENCE: known WiX limit].
  - Unsigned msi → SmartScreen warning (EV no longer bypasses it since 2024).
- **Linux** `bundle.linux`:
  - `appimage: {bundleMediaFramework, files}`
  - `deb: {depends, files, section, priority, desktopTemplate, …}`
  - `publisher` / `homepage` / `category` feed deb fields (Maintainer falls back to `publisher` when there are no `authors`).
  - Runner `ubuntu-22.04` (older glibc → wider AppImage compatibility).
    apt: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf xdg-utils`
    ([pipeline doc](https://v2.tauri.app/distribute/pipelines/github/));
    also keep `libsoup-3.0-dev libjavascriptcoregtk-4.1-dev` from ci.yml. AppImage tooling may need `libfuse2 file`.
  - The updater works only when the app runs as an AppImage; deb installs are not auto-updated.

## 5. Release workflow (`.github/workflows/release.yml`, new)

- Trigger `on: push: tags: ['v*']` (+ `workflow_dispatch`); `permissions: contents: write`.
- **Job `app`** with `tauri-apps/tauri-action@v1` (latest v1.0.1, 2026-12-17, node24; [action.yml](https://raw.githubusercontent.com/tauri-apps/tauri-action/dev/action.yml)).
  - Inputs: `tagName` (e.g. `v__VERSION__`), `releaseName`, `releaseBody`, `releaseDraft` (true recommended, publish after the CLI job),
    `prerelease`, `projectPath` (`app/src-tauri` or `app/ui`, see trap below), `tauriScript` (`pnpm -C app/ui tauri`), `args`,
    `uploadUpdaterJson` (default **true** → `latest.json`), `updaterJsonPreferNsis`, `uploadUpdaterSignatures`,
    `releaseAssetNamePattern`, `retryAttempts`, `uploadWorkflowArtifacts`.
  - Outputs: `releaseId`, `releaseHtmlUrl`, `artifactPaths`, `appVersion`.
  - v1.0.1 fixed silent overwrites when several jobs upload `latest.json` at once (#1358).
  - Matrix (from the official doc):
    - `macos-latest` + `--target aarch64-apple-darwin`
    - `macos-latest` + `--target x86_64-apple-darwin` (rustup targets `aarch64-apple-darwin,x86_64-apple-darwin`); or one `--target universal-apple-darwin` (needs `{{target}}` handling, i.e. a custom updater target)
    - `ubuntu-22.04`
    - `windows-latest`
  - Env: `GITHUB_TOKEN`, `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`, `APPLE_*` (empty when not configured → ad-hoc).
  - Windows sign overlay as in §4.
  - Trap: `projectPath` must not be gitignored, and the action finds the tauri dir itself. The UI must be built: `beforeBuildCommand` does it, after `pnpm -C app/ui install --frozen-lockfile`.
- **Job `cli`**: matrix
  `{macos-latest: aarch64-apple-darwin, x86_64-apple-darwin; ubuntu-22.04: x86_64-unknown-linux-gnu (+ ubuntu-22.04-arm: aarch64); windows-latest: x86_64-pc-windows-msvc}`.
  - `cargo build --release --locked -p sendrook-cli --target $T`.
  - Package `sendrook-$VER-$T.tar.gz` (zip on Windows), `shasum -a 256 > .sha256`, upload with `gh release upload "$TAG" … --clobber`.
  - Linux does NOT need webkit for the CLI: `sendrook-cli` does not depend on tauri.
- **Job `homebrew`** (`needs: [app, cli]`): renders the formula (§6) and pushes it to `dante241/homebrew-tap` with a `HOMEBREW_TAP_TOKEN` (PAT with write access).
- **Validating locally:**
  - `brew install actionlint` (v1.7.12), then `actionlint .github/workflows/*.yml` (syntax, expressions, shellcheck on `run:`).
  - `gh workflow run` only works after the workflow is pushed to the default branch, and needs the remote (not configured yet).
  - Dry run: push a `v0.1.0-rc` tag to a fork or use `workflow_dispatch` with `releaseDraft:true`. Beware the MSI pre-release limit; use e.g. `v0.0.1` for a dry run.
  - `act` (nektos) cannot run macOS or Windows runners.

## 6. Homebrew (tap `dante241/homebrew-tap`)

- Install command: `brew install dante241/tap/sendrook`. The repo must be named `homebrew-tap`; files go in `Formula/sendrook.rb` and `Casks/sendrook.rb`.
- **CLI formula, binary:**
  - `class Sendrook < Formula`, `desc`, `homepage`, `version`, `license any_of: ["MIT","Apache-2.0"]`.
  - Per arch: `on_macos { on_arm { url …-aarch64-apple-darwin.tar.gz; sha256 … }; on_intel {…} }; on_linux { on_intel {…}; on_arm {…} }`.
  - `def install; bin.install "sendrook"; end`; `test do; system bin/"sendrook", "--version"; end`.
  - The formula must be rendered with all sha256 values; `mislav/bump-homebrew-formula-action@v4` updates only one url/sha256
    (inputs `formula-name`, `formula-path`, `homebrew-tap`, `tag-name`, `download-url`, `download-sha256`, `push-to`, `create-pullrequest`, secret `COMMITTER_TOKEN`;
    [README](https://github.com/mislav/bump-homebrew-formula-action)).
    → Use a small script in the release workflow that fills a template from the `.sha256` assets and commits to the tap.
- **Alternative, source formula:** url = the tag archive, `depends_on "rust" => :build`, `system "cargo", "install", *std_cargo_args(path: "crates/cli")`.
  - The mislav action fits this exactly, but user installs compile wasmtime / Cranelift for minutes.
- **Cask for the app dmg:** `cask "sendrook"` with `url …/Sendrook_#{version}_aarch64.dmg`, `app "Sendrook.app"`, `arch arm: "aarch64", intel: "x64"`.
  - A formula and a cask with the same token in one tap are ambiguous; name the cask `sendrook-app`, or skip the cask until signed (an unsigned app trips Gatekeeper).
- **Checks that run locally without a remote:**
  - `brew tap-new dante241/tap --no-git`, copy the formula into `$(brew --repo dante241/tap)/Formula/`, then:
  - `brew style dante241/tap/sendrook`
  - `brew audit --new --formula dante241/tap/sendrook` (`--online` needs published URLs)
  - `brew install dante241/tap/sendrook` (needs reachable release assets; before publishing, point `url` at `file:///…tar.gz` in a scratch copy)
  - `brew test dante241/tap/sendrook`
  - `brew install ./sendrook.rb` from a bare path is refused by recent Homebrew [INFERENCE].

## 7. `cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked`

- Works: the package name is `sendrook-cli` (bin `sendrook`); all path deps are in the repo; no git deps; the lockfile is committed (CI uses `cargo fetch --locked`).
- Already proven in practice: composite `action.yml` runs `cargo install --locked --path "$GITHUB_ACTION_PATH/crates/cli"` (flow doc `docs/knowledge/flows/github-action.md`; asserted by `crates/cli/tests/run_cli/action.rs`).
- Build scripts in the CLI tree: only `crates/i18n/build.rs`, which reads `../../locales/**.ftl` inside the checkout. That is fine for `--git`/`--path` but would break `cargo publish` (not planned).
- `app/src-tauri` is a workspace member, so its manifest is parsed but not built. Its `build.rs` (needs `../ui/dist`) runs only for the app.
- Users need Rust ≥ 1.98 (`rust-version`) and a C toolchain (rusqlite `bundled`, ring).
- After the repository move, the action could use the release binary (`sendrook-path` input) instead of the minutes-long `cargo install`. Optional M13 nicety.

## 8. Local macOS build: time and disk

- Command from the repo root: `pnpm -C app/ui tauri build --bundles app,dmg` (add `--no-sign` to skip signing).
- **Do NOT pass `--target aarch64-apple-darwin` locally.** It builds into `target/aarch64-apple-darwin/release`, a full second release tree (several GB, ~10–20 min [INFERENCE]).
  Without `--target` it reuses `target/release` from `cargo test --release`; features differ (dev-dep `tauri/test`), so expect a partial rebuild (~3–8 min [INFERENCE]).
- `createUpdaterArtifacts:true` + `pubkey` without `TAURI_SIGNING_PRIVATE_KEY` makes the build fail [INFERENCE: tauri-cli errors when it cannot sign].
  For local builds either export a throwaway key or override:
  `--config '{"bundle":{"createUpdaterArtifacts":false}}'`.
- The dmg step uses hdiutil + Finder AppleScript (`bundle_dmg.sh`). Under the omp daemon (no GUI session or Automation permission) it may hang or fail [INFERENCE; the M12T notes show daemon limits].
  Fallback: `--bundles app`, then `hdiutil create`, or run in Terminal.app.
- Expected size: wasmtime / Cranelift adds ~8–12 MB to the release binary (M11B NC1 estimate); dmg ~30–60 MB [INFERENCE].
- Output: `target/release/bundle/{macos/Sendrook.app, dmg/Sendrook_0.1.0_aarch64.dmg}`.

## Bổ sung bản đồ

**Entry points**
- `app/src-tauri/tauri.conf.json` (bundle / plugins)
- `app/src-tauri/build.rs` (`COMMANDS` allowlist)
- `app/src-tauri/src/lib.rs`: `build_app_with` (plugin chain `.plugin(tauri_plugin_dialog::init())…`), `run()` (identifier → data dir), `app_restart`
- `crates/model/src/user.rs`: `UserSettings` (add the update switch + last-check time)
- `crates/plugin/src/runtime.rs`: `Runtime::new` (the only `wasmtime::Config`)
- `.github/workflows/ci.yml`, `deny.toml`, `Cargo.toml` `[workspace.package]`, `action.yml`

**To do X → edit A → B → C**
- **Add the updater:**
  1. `[workspace.dependencies] tauri-plugin-updater = "2.14"` → app Cargo.toml (desktop cfg) → `.plugin(tauri_plugin_updater::Builder::new().build())` in `build_app_with`.
  2. New `commands/update.rs` (`update_check`, `update_install` with `Channel`) → `COMMANDS` in `build.rs` → capability (`settings.json` or `default.json`) → regenerate specta bindings (drift test).
  3. Then UI Settings switch → `UserSettings.updates` (`#[serde(default)]`; struct literals break when a field is added, a M11B trap) → i18n `locales/*/settings.ftl`.
  4. Run `cargo deny check licenses bans`.
- **Turn on signing:** `Entitlements.plist` + `bundle.macOS{signingIdentity:"-", hardenedRuntime:true, entitlements}`
  → release.yml env `APPLE_*` → Windows overlay json + `signCommand` placeholders → secrets list in docs.
- **Release:** bump `[workspace.package].version` (+ `app/ui/package.json` version; tauri reads the version from `Cargo.toml` when `tauri.conf.json` has none) → tag `vX.Y.Z` → release.yml.

**Traps**
- Keep identifier `dev.sendrook.app` (it decides the data dir).
- `targets:"all"` also builds rpm and nsis.
- msi rejects pre-release versions.
- Updater rejects http endpoints in release builds, which `cargo test --release` hits.
- `pubkey` is key content, not a path.
- Losing the private key ends updates.
- `signCommand` in the base config breaks unsigned builds.
- `--target` locally doubles the target dir.
- The dmg AppleScript step may fail under the daemon.
- The mislav action can't do per-arch binaries.
- Never enable the updater's `native-tls` feature; the default rustls with ring keeps the aws-lc-rs ban.
- CI's deny job doesn't check advisories; the updater adds reqwest 0.13 and zip 9.
- The `macOSPrivateApi` feature must stay in the base config (tauri-build feature-match trap).
