# M13 T15 — secret audit (AC-17, D2/D21)

Date: 2026-12-21. Tool: gitleaks 8.30.1 (installed via `brew install gitleaks`). Skill: `first-push-secret-audit`.
Remote: `https://github.com/dante241/sendrook` (public). Values below are redacted; no secret is reproduced here.

## First push (AC-17.d)
- The first push to `origin/master` (remote head `887a1492`) ALREADY happened, approved by the user on 2026-12-21, after a full-history audit before the push.
- That pre-push audit found only known test fixtures: the AWS docs example key `AKIA…EXAMPLE`, the RFC 7515 JWT example keys, self-generated test certs/keys, and a fake `sk_live_…` value in UI fixture data. No real secret.
- Remote tree check: `git ls-tree -r --name-only origin/master | rg -i '\.env$|mcp\.json|\.key$|\.DS_Store'` → 0 paths.
- Later pushes (local HEAD `bdaea2ed` is 19 commits ahead) follow this same audit; push is done by the orchestrator after the gate [manual — GitHub credential].

## Commands and results
| Check | Command | Result |
|---|---|---|
| History scan, no allowlist | `gitleaks git --redact --no-banner -f json -r /tmp/gl-hist.json .` | 1185 commits, ~47 MB, 55 findings, all known fixtures (below) |
| History scan, with `.gitleaksignore` (AC-17.a) | `gitleaks git --redact --no-banner .` | 1185 commits, `no leaks found`, exit 0 |
| Tracked paths (AC-17.b) | `git ls-files \| rg -i '(\.key$\|(^\|/)\.env($\|\.)\|(^\|/)\.mcp\.json$\|^\.omp/mcp\.json$)'` | none (7088 tracked files) |
| Private-key files | `git ls-files \| rg '\.pem$'` | 4 files, all `crates/auth/tests/fixtures/jwt/*` test keys (allowlisted below) |
| Release signing key content | Python scan of all 7088 tracked files for the content of `~/.tauri/sendrook.key` (raw base64, decoded body lines) and for the minisign header `rsign encrypted secret key` | key content: 0 hits; header phrase: 2 hits, both the spec/guard text (`M13-CONTEXT.md` AC-10.g, `app/src-tauri/tests/acceptance_m5a/m13/distribution.rs` marker built with `concat!`), not a key |
| Release signing key in history | `git log --all -S <first 40 chars of key lines>` | 0 commits |
| `~/.tauri/` | lives outside the repo; `sendrook.key`, `sendrook.key.password` never tracked | now also ignored: `*.key`, `*.key.password`, `.tauri/` |
| Large files (> 1 MB, tracked) | Python size scan | 4 M1B evidence PNGs (6.7–7.1 MB, `M1B-macos-polish/evidence/native/menu-*.png`), `tools/fidelity/screens.json` (1.9 MB); no secrets, binaries only |
| Uncommitted change | `agents/planning/sendrook/RUN-REPORT.md` | planning text, no token pattern |

`.gitignore` additions (outside the 8sync-managed block): `*.key`, `*.key.password`, `.tauri/`, `.omp/mcp.json`, `.mcp.json`, `.cursor/mcp.json`, `.claude/settings.local.json` (`.env`, `.env.*`, `!.env.example` were already there).

## Allowlist (`.gitleaksignore`, 55 fingerprints, all test fixtures)
Fingerprint form `commit:file:rule:line`; full values in `.gitleaksignore`. Reason per group:

| Rule | Files (commit) | Count | Why it is a fixture |
|---|---|---|---|
| private-key | `crates/auth/tests/fixtures/jwt/rsa_rfc7515_a2.pem`, `ec_p256_rfc7515_a3.pem` (76f6d1c2) | 2 | RFC 7515 Appendix A.2 / A.3 published example keys |
| private-key | `crates/auth/tests/fixtures/jwt/ec_p256_sec1.pem`, `ec_p384.pem` (76f6d1c2) | 2 | SEC1 encoding of the RFC 7515 A.3 key; self-generated P-384 test key used only by JWT signing tests |
| private-key | `crates/engine/tests/leaks.rs:642`, `crates/engine/tests/runner/masked_read.rs:145,405` (7f9d334a), `crates/engine/src/ai/context/tests.rs:26` (99da4a20), `M12A…/research/ship-review-security.md:17` (db3f0b80) | 5 | truncated/placeholder PEM bodies (`MIIEvQ…` stub or `{PEM_BODY}`) proving the masker redacts PEM blocks; not a usable key |
| generic-api-key | `crates/auth/tests/fixtures/sigv4/**` (277c09b9) | 5 | AWS SigV4 public test-suite vectors (`get-vanilla-with-session-token`, `post-sts-header-before`): example session token and signatures |
| generic-api-key | `crates/auth/tests/oauth1.rs:96` (76f6d1c2), `crates/auth/tests/acceptance_m3b/oauth.rs:29` (fdf550b0) | 2 | RFC 5849 OAuth 1.0 example token (`nnch…`) |
| jwt / generic-api-key | `crates/engine/tests/leaks.rs` (15a5bd6b, 8), `crates/engine/tests/acceptance_m3b/leaks.rs` (fdf550b0, 3), `M3B-CONTEXT.md:198` (e5193df6, 2), `M3B-engine-plan.json:419` (ff3444c9, 2) | 15 | leak-masking test values: dummy `abcd1234…` API key, `xoxb-1234567890-…` dummy Slack token, `eyJ…abcdefghijk` JWT with a fake signature |
| generic-api-key | `M12A-CONTEXT.md:34` (a906df14), `M12B-CONTEXT.md:34` (4b17324d), `M12C-CONTEXT.md:42` (5647ddbf), `crates/engine/src/fixture/ai.rs:167` (fad88f53), `app/ui/src/dev/fixture-data.ts:375` (5b3c35ea) | 5 | fake JWT `eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl` (signature decodes to the word "signature") in spec text and fixtures |
| generic-api-key | `app/ui/…/headers-from.test.ts:190` (02c1b200), `template.test.ts:306` (d0e480d0), `tests/acceptance/m3b/leaks.test.ts:36` (fdf550b0), `tests/acceptance/m4r/request.test.ts:262` (dced0707), `tests/acceptance/m12b/helpers.ts:53,54` (5c041502) | 6 | UI test placeholders (`abcdefgh12345678`, `tok_ABCdef0123456789…` / `tok_ZYXwvu…` sequences) |
| generic-api-key | `crates/engine/src/fixture/tests.rs:437` (5aebaf21), `crates/engine/tests/codes_m4c/m7a.rs:168` (b6eda271) | 2 | RFC 6455 WebSocket handshake example `Sec-WebSocket-Key` / `Accept` values |
| generic-api-key | `crates/engine/tests/chain.rs:869` (493075c9) | 1 | env-var NAME `SR_M3_SHIP_CHAIN_SECRET`, not a value |
| generic-api-key | `docs/design/sendrook-ui/logo/Logo2.dc.html:7` (b52e2ab7) | 1 | random design-tool element UUID (`data-key`), not a credential |
| stripe-access-token | `app/ui/src/dev/fixture-data.ts:119` (65fdbba2), `app/ui/src/dev/screens/editor-details.ts:9` (02c1b200) | 2 | fake `sk_live_51Hx…` in UI dev fixture data (mockup screen), never a Stripe account key |
| curl-auth-header | `crates/engine/tests/import.rs:502` (fc4e94c9), `crates/engine/tests/acceptance_m4/import.rs:385` (1e2667f5) | 2 | curl import test: `Bearer abcdef0123456789abcdef` against `x.test` |
| curl-auth-user | `crates/import/tests/curl.rs:103,118` (1123e4ba), `crates/import/tests/acceptance_m4/curl.rs:47` (1e2667f5), `crates/import/tests/fixtures/user.txt:1` (08dbb1bd), `M4-CONTEXT.md:38` (6203726e) | 5 | curl `-u alice:pw` / `alice:s3cret` parser fixtures and spec text |

Total: 55. BLOCK: none — no real secret in the tree or in history.

## Internal, non-secret info that is public
- Commit author email on all 1186 commits: `tung.nguyen@onlinecrm.vn` (work email; may not be linked to the GitHub account `dante241`).
- Machine path `/Users/<user>/…` appears in one tracked file, `AGENTS.md` (tracked although listed in `.gitignore`).
