# Flow: release

A version tag `vX.Y.Z` runs `.github/workflows/release.yml`, which builds the desktop app on three OSes, the `sendrook` CLI for four targets and the Homebrew formula, all into one **draft** GitHub release. The maintainer checklist (secrets, version bump, publishing, the signing key) is `RELEASING.md` at the repo root; this note is how the pieces fit. The app side of updates: [app-update.md](app-update.md).

```mermaid
sequenceDiagram
  participant G as git push vX.Y.Z / workflow_dispatch
  participant M as job meta
  participant A as job app (4 runners)
  participant C as job cli (4 runners)
  participant H as job homebrew
  participant R as draft release vX.Y.Z
  participant T as dante241/homebrew-tap
  G->>M: Cargo.toml [workspace.package].version → tag v<version>
  M->>M: release.py check-tag (no pre-release, tag = v<version>, app/ui/package.json same version)
  M->>A: outputs tag, version
  A->>R: tauri-action: bundles + updater .sig + latest.json (releaseDraft, uploadUpdaterJson)
  A->>C: needs app (the release exists)
  C->>C: cargo build --release --locked -p sendrook-cli --target <triple>
  C->>R: release.py package → sendrook-<version>-<triple>.tar.gz|.zip + .sha256 (gh release upload --clobber)
  C->>H: needs cli
  H->>R: gh release download *.tar.gz.sha256
  H->>H: release.py formula → sendrook.rb (3 brew targets)
  H->>T: HOMEBREW_TAP_TOKEN set → commit Formula/sendrook.rb when changed, push
```

## Steps
1. **meta**: reads the version from `Cargo.toml` with `tomllib`, so a manual run (ref = a branch) releases the same tag a tag push would. `release.py check-tag` (`check_tag`) refuses a `-` in tag or version (the msi accepts no pre-release), a tag other than `v<version>`, and an `app/ui/package.json` `version` that differs.
2. **app** (matrix: `aarch64-apple-darwin` and `x86_64-apple-darwin` on `macos-latest`, `x86_64-pc-windows-msvc` on `windows-latest`, `x86_64-unknown-linux-gnu` on `ubuntu-22.04` with the webkit2gtk-4.1 packages): `pnpm -C app/ui install --frozen-lockfile`, then `tauri-apps/tauri-action` with `projectPath: app`, `tauriScript: pnpm -C app/ui tauri`, `releaseDraft: true`, `prerelease: false`, `uploadUpdaterJson: true`, `releaseAssetNamePattern: '[name]_[arch][ext]'`. The pattern drops the version from asset names (`Sendrook_aarch64.dmg`, `Sendrook_x64.dmg`, `Sendrook_x64.msi`, `Sendrook_amd64.AppImage`, `Sendrook_amd64.deb`, plus `Sendrook_<arch>.app.tar.gz` and the `.sig` files), so `releases/latest/download/<file>` always resolves and the website links each installer directly; `[arch]` is tauri-action's own: `aarch64` / `x64` on macOS, `x64` on Windows, `amd64` for the AppImage and deb. `latest.json` URLs are built from the same uploaded names. Bundles come from `tauri.conf.json` `bundle.targets` (`app`, `dmg`, `msi`, `appimage`, `deb`); `createUpdaterArtifacts: true` makes the `.app.tar.gz` / `.msi` / `.AppImage` updater payloads and their `.sig`, signed with `TAURI_SIGNING_PRIVATE_KEY`. tauri-action merges the per-platform entries into `latest.json`.
3. **Windows signing**: only when `WINDOWS_CERTIFICATE` is set: the step imports the `.pfx` into `Cert:\CurrentUser\My`, writes its thumbprint into `app/src-tauri/tauri.windows-sign.json` (placeholder `__WINDOWS_CERTIFICATE_THUMBPRINT__`, `timestampUrl`, `digestAlgorithm`) and passes it as `--config` through `SIGN_ARGS`. Without the secret the msi is unsigned.
4. **macOS signing**: `bundle.macOS` has `signingIdentity: "-"` (ad-hoc), `hardenedRuntime: true`, `entitlements: ./Entitlements.plist` (the two JIT keys the plugin runtime needs, [modules/plugin.md](../modules/plugin.md#traps)), `minimumSystemVersion: 11.0`. The `APPLE_*` secrets, when present, give tauri the Developer ID identity and notarization credentials.
5. **cli**: `cargo build --release --locked` per target (so `Cargo.lock` must carry the bumped version), then `release.py package` (`package`): a `.tar.gz` (`sendrook` mode 755 + `LICENSE-MIT` + `LICENSE-APACHE`, uid/gid 0) or for Windows a `.zip` (`sendrook.exe`), and `<archive>.sha256` in `sha256sum` format. Printed archive path → `gh release upload --clobber`.
6. **homebrew**: downloads the `.tar.gz.sha256` files from the draft, `release.py formula` (`formula`, template `FORMULA`) writes `class Sendrook` with `on_macos` arm/intel and `on_linux` intel URLs `https://github.com/dante241/sendrook/releases/download/v<version>/<archive>` for `BREW_TARGETS`; a missing or non-64-hex sha fails the job. The push step runs only when `HOMEBREW_TAP_TOKEN` is set and commits only a changed formula.
7. **Publish** (by hand): the draft is invisible to users. Publishing makes the tap URLs resolve and makes `releases/latest/download/latest.json` (the updater endpoint) point at this release.

## Version source
- The app version is the `sendrook-app` package version = `[workspace.package].version`; `tauri.conf.json` has no `version` key (a test pins that). `app/ui/package.json` must match because `check-tag` compares it.
- Bump = both versions + `cargo update -w` + commit `Cargo.lock`.

## Want to change X → touch
| Want | Change |
|---|---|
| New bundle format | `bundle.targets` in `tauri.conf.json` → `app` distribution tests → asset list in `RELEASING.md` |
| New CLI target | `cli` matrix in `release.yml`; for Homebrew also `BREW_TARGETS` + `FORMULA` in `tools/release/release.py` → `tools/release/test_release.py` |
| New secret | `env:` of the step that needs it → the secrets table in `RELEASING.md` (a check compares the two) |
| Formula content | `FORMULA` in `release.py` → `test_release.py`; `brew style` / `brew audit --strict --formula` on the output |

## Traps
- The `homebrew` job pushes the formula while the release is still a draft: the tap points at URLs that 404 until someone publishes.
- `latest.json` of a draft or pre-release is never served by `releases/latest/download/…`; an app only sees a release once it is published and newest.
- `cli` depends on `app` because tauri-action creates the release; uploading first would fail with no release for the tag.
- Asset names have no version on purpose: the download page (`site/src/i18n/download.ts`) links `releases/latest/download/Sendrook_<arch>.<ext>`. Changing `releaseAssetNamePattern`, a matrix target or a bundle format breaks those links; update `download.ts` and `site/tests/unit/download.test.mjs` with it. A second WiX language would give two `Sendrook_x64.msi` and collide.
- Pre-release versions are refused on purpose (WiX/msi versions are numeric); do not loosen `check_tag` without a separate pre-release channel.
- Losing `TAURI_SIGNING_PRIVATE_KEY` ends updates for every installed app: the public key is baked into the app (`plugins.updater.pubkey`).

## Verify
- `python3 -m unittest discover -s tools/release -p 'test_*.py' -v` (release tool, workflow read as YAML).
- `cargo test -p sendrook-app --test it distribution::` (bundle config, entitlements, updater config, no secret key in tracked files).
- Real run: tag push on GitHub, then the asset list in `RELEASING.md`.
