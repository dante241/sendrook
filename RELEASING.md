# Releasing Sendrook

One tag `vX.Y.Z` builds everything: `.github/workflows/release.yml` creates a **draft** GitHub release with the desktop app for macOS (Apple silicon + Intel), Windows and Linux, the updater manifest `latest.json`, the `sendrook` CLI archives, and pushes the Homebrew formula. How it works inside: [docs/knowledge/flows/release.md](docs/knowledge/flows/release.md).

## Secrets

Repository secrets read by `release.yml` (Settings › Secrets and variables › Actions). `GITHUB_TOKEN` is provided by GitHub.

| Group | Secret | Value | Missing → |
|---|---|---|---|
| Updater signing | `TAURI_SIGNING_PRIVATE_KEY` | contents of `~/.tauri/sendrook.key` | app build fails (`createUpdaterArtifacts` needs it) |
| | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | contents of `~/.tauri/sendrook.key.password` | same |
| macOS signing + notarization | `APPLE_CERTIFICATE` | base64 of the Developer ID Application `.p12` | app is ad-hoc signed (`signingIdentity: "-"`), not notarized |
| | `APPLE_CERTIFICATE_PASSWORD` | password of that `.p12` | |
| | `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <name> (<team id>)` | |
| | `APPLE_ID` | Apple ID used for notarization | not notarized |
| | `APPLE_PASSWORD` | app-specific password of that Apple ID | |
| | `APPLE_TEAM_ID` | team id | |
| Windows signing | `WINDOWS_CERTIFICATE` | base64 of the code-signing `.pfx` | msi is unsigned (SmartScreen warns) |
| | `WINDOWS_CERTIFICATE_PASSWORD` | password of that `.pfx` | |
| Homebrew | `HOMEBREW_TAP_TOKEN` | token with contents write access to `dante241/homebrew-tap` | formula is written but not pushed |

Signing and notarization wait for the Apple Developer ID and Windows certificates: until those secrets exist, the macOS app is ad-hoc signed and not notarized (Gatekeeper blocks the first open until the user allows it in System Settings › Privacy & Security) and the msi is unsigned. The updater signature does not depend on them.

## The updater signing key

> **Warning:** if `TAURI_SIGNING_PRIVATE_KEY` is lost, installed apps can never receive an update again. Every installed app trusts only the public key it shipped with (`plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`); a new key pair means every user must download and install the app by hand.

- The key lives at `~/.tauri/sendrook.key`, its password in `~/.tauri/sendrook.key.password` (public key: `~/.tauri/sendrook.key.pub`). Keep an offline backup of the key **and** its password (e.g. a password manager plus an encrypted drive); the GitHub secret cannot be read back.
- Never commit the key or its password, never paste them into an issue, a chat or a log.
- If the password was ever printed in a log or terminal transcript, rotate the password, not the key: the key file is base64 of a minisign secret key, so re-encrypt it in place (`base64 -d ~/.tauri/sendrook.key > /tmp/k && minisign -C -s /tmp/k && base64 < /tmp/k | tr -d '\n' > ~/.tauri/sendrook.key && rm /tmp/k`), write the new password to `~/.tauri/sendrook.key.password`, then update both `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The public key stays the same, so installed apps keep updating. Take the backup again afterwards.

## Cut a release

1. Bump the version in **both** places to the same `X.Y.Z` (no pre-release suffix such as `-beta.1`: the msi rejects it and `release.py check-tag` refuses it):
   - `[workspace.package].version` in `Cargo.toml` (the app takes its version from it; `tauri.conf.json` has no `version`);
   - `"version"` in `app/ui/package.json`.
2. `cargo update -w` so `Cargo.lock` carries the new version of every workspace crate (the CLI job builds with `--locked`).
3. Add the release section to `CHANGELOG.md` (move the `Unreleased` entries under `## [X.Y.Z] - <date>`).
4. Commit everything, including `Cargo.lock`; check locally: `python3 tools/release/release.py check-tag vX.Y.Z`.
5. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`. (Actions › release › Run workflow does the same for the version on the chosen branch.)
6. The workflow creates the draft release `Sendrook vX.Y.Z`. Check its assets, named without the version so the website's `releases/latest/download/<file>` links always resolve: `Sendrook_aarch64.dmg` and `Sendrook_x64.dmg` with `Sendrook_aarch64.app.tar.gz` / `Sendrook_x64.app.tar.gz` (+ `.sig`), `Sendrook_x64.msi` (+ `.sig`), `Sendrook_amd64.AppImage` (+ `.sig`), `Sendrook_amd64.deb`, `latest.json`, and `sendrook-X.Y.Z-<target>.tar.gz` / `.zip` with a `.sha256` for the four CLI targets.
7. Publish the draft promptly. The `homebrew` job has already pushed `Formula/sendrook.rb` to the tap while the release is still a draft, and its download URLs return 404 until the release is published, so `brew install dante241/tap/sendrook` fails in the meantime. Installed apps also see the new version only after publishing: the updater reads `releases/latest/download/latest.json`, which skips drafts and pre-releases.

A failed job can be rerun from the Actions page; the CLI upload uses `--clobber`, and the formula is committed only when it changed.

## Local build

An ad-hoc signed macOS build without the release key:

```sh
pnpm -C app/ui install --frozen-lockfile
CI=true pnpm -C app/ui tauri build --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

`CI=true` skips the Finder AppleScript that lays out the dmg window (it needs automation access to Finder). Without `createUpdaterArtifacts: false` the build needs `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in the environment. The CLI alone: `cargo build --release --locked -p sendrook-cli`.
