I couldn't save the report to `agents/planning/sendrook/phases/M14-website/research/scout-tech.md`, because this session has no file-write tool. The full report is below, so the main agent can save it as-is. I couldn't run a shell either (no git status, pnpm or du), so lines marked [INFERENCE] are unchecked.

**Summary (≤25 lines)**
- **No root pnpm project.** There is no root `package.json`, `pnpm-workspace.yaml` or lockfile. `app/ui` is a standalone pnpm project with its own lockfile, `packageManager: "pnpm@10.28.1"`, and installs with `pnpm -C app/ui`. A separate `site/` pnpm project with its own lockfile won't affect `app/ui` or CI.
- **The root `node_modules/` only holds vitest/vite cache.** It has `.vite/vitest`, `.vitest-cache` and two `_metadata.json` files, no packages. It is not in `.gitignore` (only `/app/ui/node_modules` is). New ignore lines are needed: `/site/node_modules`, `/site/dist`, `/site/.astro`.
- **`ci.yml` runs on every push to master/main and every PR, with no path filters.** A site-only commit would run the 3-OS Rust+UI matrix plus `msrv`, `deny` and `action`. It needs `paths-ignore: [site/**, .github/workflows/site.yml]`. `release.yml` runs only on `v*` tags and manual runs, so it is unaffected.
- **The repo gates don't look at `site/`.** cargo-deny only covers Cargo, the layering tests only walk `crates/`, and the old-architecture-path test reads README/agents/`docs`/`.omp`. The one scan of all tracked files looks for a minisign secret key and is harmless. The dependency allowlist test in `contract.rs` only reads `app/ui/package.json`, and `check-tag` reads `app/ui/package.json` by default. `site/package.json` is free of all of these.
- **Versions:** Astro is at 7.5.3 (npm latest, MIT) and needs Node ≥ 22.23.4. Starlight is `@astrojs/starlight` 0.43.4 (MIT), needs astro ^7.2.10, and ships Vietnamese UI strings.
- **CI Node risk:** CI pins `node-version: 22`, which picks the latest 22.x and is fine only if that is ≥ 22.23.4. `withastro/action@v6` defaults to Node 24.
- **Recommendation: Starlight, inside a plain Astro site.** Starlight gives docs i18n with English as the unprefixed root and `vi` under `/vi/`, sidebar, Pagefind search and fallback notices. Home and download stay custom Astro pages. The cost is a larger install (pagefind, expressive-code, mdx, sharp).
- **Deploy:** a new `.github/workflows/site.yml` using `actions/checkout`, then `withastro/action@v6` with `path: site`, then `actions/deploy-pages@v5`. Permissions are `contents: read`, `pages: write`, `id-token: write`, with an environment named `github-pages`.
- **Repo settings:** Settings → Pages → Source must be "GitHub Actions".
- **Custom domain:** GitHub's docs say a CNAME file is ignored when publishing from Actions. The domain must be set in Settings → Pages (or through the Pages API). `public/CNAME` does no harm.
- **DNS for sendrook.dev:** four A records `185.199.108-111.153` and four AAAA records `2606:50c0:8000-8003::153`. Verifying the domain first with a TXT record is recommended.
- **`.dev` HTTPS:** `.dev` is on the HSTS preload list, so the site won't load until GitHub issues the certificate. Tick "Enforce HTTPS" as soon as it's offered.
- **Verification tools:** the `tools/fidelity` scripts only work on the app's fixtures. Their wait loop requires `html[data-fixture-ready]` and builds `/?fixture=` URLs, so they can't point at an arbitrary site URL. Their in-page clip/overlap/hscroll check (`pageChecks`) could be reused. Chrome 159 is installed. No lychee, linkinator, vnu or html-validate was found under `/opt/homebrew/bin`.

---

# M14-website: technical scout for an Astro site in `site/` and its CI gate

## 1. Repo facts

### pnpm / Node
| Fact | Evidence |
|---|---|
| No root JS project (no `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `.npmrc`, `.nvmrc`) | glob: all missing |
| `app/ui` is standalone: `"packageManager": "pnpm@10.28.1"`, lockfile `app/ui/pnpm-lock.yaml` | `app/ui/package.json` |
| CI and release install it with `pnpm/action-setup@v4` (`package_json_file: app/ui/package.json`), `actions/setup-node@v4` (`node-version: 22`, `cache: pnpm`, `cache-dependency-path: app/ui/pnpm-lock.yaml`), then `pnpm -C app/ui install --frozen-lockfile` | `ci.yml` job `test`, `release.yml` job `app` |
| Root `node_modules/` contains only `.vite/vitest/<hash>/_svelte_metadata.json`, `deps___vitest__/_metadata.json` and `.vitest-cache/` (vitest/vite cache, no packages). It probably comes from a vitest run with the repo root as working directory [INFERENCE] | glob |
| `.gitignore` ignores only `/app/ui/node_modules` and `/app/ui/dist`. The root `node_modules/` isn't ignored, so it is probably showing up as untracked [INFERENCE] | `.gitignore` |
| Cargo workspace members are `["crates/*", "app/src-tauri"]`, so `site/` is invisible to Cargo | `Cargo.toml` |
| Default branch: `master` (ci.yml accepts master or main) | `.git/HEAD` |

**Will a separate `site/` project disturb anything?** No, if it has its own `site/package.json` and `site/pnpm-lock.yaml`, and **no** root `pnpm-workspace.yaml` is added. A root workspace file would change how pnpm resolves `app/ui` and require a single root lockfile, which breaks the `cache-dependency-path` and `--frozen-lockfile` setup.

Copy the same `"packageManager": "pnpm@10.28.1"` into `site/package.json`. Keep it `"private": true`, and a `version` isn't needed: `release.py check-tag` defaults to `--package-json app/ui/package.json`.

### Workflows
| Workflow | Triggers | Permissions | Needs a filter? |
|---|---|---|---|
| `ci.yml` (`test` matrix ubuntu/macos/windows, `msrv` 1.98, `deny`, `action` self-test) | `push: branches [master, main]`, `pull_request` (all paths) | default | **Yes:** add `paths-ignore: ['site/**', '.github/workflows/site.yml']` to both triggers. Trap: if any ci job is ever a required status check, a skipped workflow leaves it pending. No branch protection was found [INFERENCE: not checkable offline]. |
| `release.yml` | `push: tags ["v*"]`, `workflow_dispatch` | `contents: write` | No. `tools/release/test_acceptance.py::test_ac12_b_triggers_and_permissions` pins its triggers and permissions, so don't edit it. |
| new `site.yml` | `push: branches [master]` + `paths: ['site/**', '.github/workflows/site.yml']`, `pull_request` with the same paths (build only), `workflow_dispatch` | workflow-level `contents: read`, plus `pages: write` and `id-token: write` on the deploy job | Its own paths filter keeps Rust changes from rebuilding the site |

### Gates a new `site/` folder would hit
- **cargo-deny** (`deny.toml`, `ci.yml` job `deny`, `check licenses bans`): Cargo only. npm licences aren't gated, but Astro and Starlight are both MIT anyway.
- **`app/src-tauri/tests/distribution.rs::ac10_g_no_minisign_secret_key_in_tracked_files`** uses `git ls-files` to scan every tracked file for the minisign secret-key phrase (plain or base64). Site content must not quote that phrase, including in docs about updater signing.
- **`crates/engine/tests/layering/arch.rs::ac01_h_no_living_doc_points_at_the_old_architecture_path`** scans README, agents/*, `docs/**` and `.omp/**`. `site/` isn't covered.
- **Layering tests** (`m12r.rs`, `spawns.rs`, `statics.rs`, `moved/proto_mqtt.rs`, `model/tests/m2_model.rs`, `acceptance_m2/contract.rs`) walk only `crates/`.
- **`acceptance_m2/contract.rs`** has a dependency allowlist for `app/ui/package.json` (only `dompurify`, `marked` and `axe-core` added). Never put site packages in `app/ui`.
- **`app/ui/src/dev/fixture-m5a.test.ts`** checks decision codes in mask reasons, fidelity only.
- **ckit pre-commit hook:** gitleaks scans staged content. Don't commit any `.env` (already ignored).
- **`.omp/rules` index:** no row covers `site/**`, so review gives site files no architecture rule. Optionally add a row; `ui-contrast-layout` fits.
- **`.gitignore` additions needed:** `/site/node_modules`, `/site/dist`, `/site/.astro`. Optionally `/node_modules` for the stray vitest cache.

### Verification tooling
- **`tools/fidelity/capture.js`:** `capture({screens, port=5191, evidence})` builds `http://localhost:${port}/?fixture=…&theme=…&lang=…` and works only with `screens.json` pairs. It can't target an arbitrary URL.
- **`tools/fidelity/responsive.js`:** has `--url <base>` and `run({base, …})`, but still loads `${base}/?fixture=<screen>…` and polls `html[data-fixture-ready]`, so a non-fixture page times out after 20 s (`READY_MS`).
  - Reusable parts: `pageChecks()` (clip/overlap/hscroll, defined in the file but not exported), `launch()`, `connect()`, `SETTLE`, and the DevTools-protocol plumbing with `CHROME_PATH`.
  - A site gate would need a small new script, or a `--pages` mode that skips the fixture wait.
- **Chrome:** `/Applications/Google Chrome.app` is installed (Framework version 159.0.8154.113).
- **Not found:** lychee, linkinator, vnu and html-validate under `/opt/homebrew/bin` (and lychee under `/usr/local/bin`).
- **Link-check options:** `lychee` (brew, or `lycheeverse/lychee-action` in CI) or `linkinator` as a site devDependency. Astro's build already fails on broken imports but not on broken `<a href>`. Starlight ships no link validator; the community plugin `starlight-links-validator` [INFERENCE: not verified this session] would catch internal doc links at build time.
- **omp headless browser:** usable against `pnpm -C site preview` (default port 4321) or `astro dev`.

## 2. Web facts (fetched 2026-12-22)

### Versions
- **astro 7.5.3** is npm `latest`, MIT, with `engines: { node: ">=22.23.4", npm: ">=9.6.5", pnpm: ">=7.1.0" }`. It depends on vite ^8.4.2, rolldown ~1.5.0 and shiki ^4.6.1, with sharp ^0.35.4 as an optional dependency (https://registry.npmjs.org/astro/latest).
- Recent release history: Astro 7.0.0 came out on 2026-06-22, 7.4 on 2026-10-15 (it raised the minimum Node to 22.22.0), and 7.5 on 2026-12-10 (astro.build/blog/astro-750).
- **@astrojs/starlight 0.43.4** is MIT with peer `astro ^7.2.10`. Its dependencies include pagefind ^1.5.2, @astrojs/mdx ^8, @astrojs/sitemap, astro-expressive-code ^0.44, and i18next ^27.
- **Node:** use Node ≥ 22.23.4. In `site.yml`, either keep the action default (Node 24) or pass `node-version: 22` and confirm the resolved 22.x is ≥ 22.23.4.

### Astro i18n routing (plain pages)
```js
// site/astro.config.mjs
export default defineConfig({
  site: 'https://sendrook.dev',            // no `base` (custom apex domain)
  i18n: { defaultLocale: 'en', locales: ['en', 'vi'],
          routing: { prefixDefaultLocale: false } }, // en at /, vi at /vi/
});
```
- Pages live in `src/pages/` (English) and `src/pages/vi/`.
- `astro:i18n` provides `getRelativeLocaleUrl` and `getAbsoluteLocaleUrl` for the language switcher and hreflang.
- Content collections (`src/content.config.ts`, `glob()` loader) can hold docs per locale if Starlight isn't used.

### Starlight vs plain Astro
| | Starlight | Plain Astro |
|---|---|---|
| Docs navigation, sidebar, table of contents, prev/next | built in | hand-built |
| Search | Pagefind, static, works on Pages | none |
| i18n | `locales` with a `root` locale (English unprefixed) and `vi: { label: 'Tiếng Việt', lang: 'vi' }`; Vietnamese UI strings built in; a "not yet translated" fallback notice | hand-built switcher and strings |
| Code blocks | Expressive Code (copy button, frames) | Shiki |
| Landing and download pages | Its splash template is limited, so use plain `src/pages/*.astro` beside it; both can live in one project | free |
| Size | larger (pagefind binary, mdx, expressive-code) | smaller |
| Licence | MIT | MIT |

Starlight with a root locale:
```js
integrations: [starlight({ title: 'Sendrook',
  defaultLocale: 'root',
  locales: { root: { label: 'English', lang: 'en' }, vi: { label: 'Tiếng Việt', lang: 'vi' } } })]
```
English docs go directly in `src/content/docs/`, Vietnamese in `src/content/docs/vi/`. Starlight builds Astro's i18n configuration from this itself (`getAstroI18nConfig`), so don't also set the top-level `i18n` key [INFERENCE: avoid duplicate config].

### GitHub Pages deploy (Astro docs, deploy/github)
```yaml
# .github/workflows/site.yml (shape)
permissions: { contents: read, pages: write, id-token: write }
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7     # the repo uses @v4 elsewhere
      - uses: withastro/action@v6
        with: { path: site }          # node-version defaults to 24; pnpm detected from site/pnpm-lock.yaml
  deploy:
    if: github.event_name != 'pull_request'
    needs: build
    runs-on: ubuntu-latest
    environment: { name: github-pages, url: '${{ steps.deployment.outputs.page_url }}' }
    steps:
      - id: deployment
        uses: actions/deploy-pages@v5
```
- `withastro/action` installs, builds and uploads the Pages artifact. It needs the lockfile committed.
- **Settings → Pages → Build and deployment → Source = "GitHub Actions"** must be set by hand or through the API (`build_type: workflow`).
- **Custom domain:** with an Actions source, "no CNAME file is created, and any existing CNAME file is ignored and is not required". Set the domain in Settings → Pages → Custom domain. Astro's guide still suggests `public/CNAME`, which is harmless.
- **Domain verification:** verify first to prevent takeover (a TXT record `_github-pages-challenge-dante241.sendrook.dev` [INFERENCE: name format from GitHub's verify flow]).
- **Apex DNS** (GitHub docs table):
  - A `@`: 185.199.108.153, 185.199.109.153, 185.199.110.153, 185.199.111.153
  - AAAA `@`: 2606:50c0:8000::153, 2606:50c0:8001::153, 2606:50c0:8002::153, 2606:50c0:8003::153
  - optional `www` CNAME → `dante241.github.io`
  - No wildcard records.
  - DNS can take up to 24 h to propagate, and "Enforce HTTPS" up to 24 h to become available.
- **`.dev` is HSTS-preloaded** (the whole TLD, known Google-registry policy; not re-fetched this session). Browsers refuse plain HTTP, so the site is unreachable until GitHub's certificate is issued. Plan a "DNS + cert" manual step and accept that it can't pass in CI.

## 3. Risks
- **Disk and time** [INFERENCE: not measured, no shell]:
  - Astro + Starlight `site/node_modules` is roughly 150–250 MB (astro 3.2 MB unpacked plus rolldown/vite/shiki, sharp with libvips around 30 MB, pagefind binary, expressive-code). Plain Astro is roughly 100–150 MB.
  - The pnpm content-addressed store shares files with `app/ui` only where versions match; astro wants vite ^8.4.2 while `app/ui` pins 8.3.8.
  - First install takes about 30–90 s on a warm network, and a build of a few dozen pages takes seconds. Pagefind indexing adds a few seconds.
- **Node mismatch:** setup-node `22` resolves to the latest 22.x. If it's below 22.23.4, the Astro engines check warns or fails. Use Node 24, the action default.
- **Required checks:** `paths-ignore` on `ci.yml` makes a site-only PR show no ci run. That's fine unless branch protection requires the ci jobs.
- **Pages limits:** 1 GB site, 100 GB/month soft bandwidth, 10 builds/hour [INFERENCE: GitHub's documented limits, not re-fetched]. Downloads must link to GitHub Releases, never be hosted on Pages.
- **i18n fallback:** a Vietnamese page that hasn't been translated yet shows English plus a notice in Starlight. Plain Astro gives a 404 unless `fallback: { vi: 'en' }` is set.
- **Install instructions drifting from the release:** the download page duplicates README and `RELEASING.md` facts (tap `dante241/homebrew-tap`, `cargo install --locked --git https://github.com/dante241/sendrook`, asset names). Link to `releases/latest` rather than hard-coding versions.

## Bổ sung bản đồ (map additions)

**Entry points**
- `.github/workflows/ci.yml`: jobs `test`, `msrv`, `deny`, `action`.
- `.github/workflows/release.yml`: jobs `meta`, `app`, `cli`, `homebrew`.
- `tools/release/release.py` (`check-tag`, `package`, `formula`) and its tests `tools/release/test_acceptance.py` / `test_release.py`.
- `app/ui/package.json` (`packageManager`).
- `.gitignore`.
- `tools/fidelity/responsive.js`: `pageChecks`, `launch`, `connect`, `run({base})`.
- `tools/fidelity/capture.js`: `capture({screens, port, evidence})`.

**To do X, change A → B**
| To… | Change |
|---|---|
| Add the site | new `site/{package.json, pnpm-lock.yaml, astro.config.mjs, src/…}` plus a `.gitignore` entry for `/site/{node_modules,dist,.astro}` |
| Keep Rust CI off site changes | `ci.yml` `on.push` / `on.pull_request` gain `paths-ignore: ['site/**', '.github/workflows/site.yml']` |
| Deploy | new `.github/workflows/site.yml` (withastro/action@v6 `path: site` → deploy-pages@v5), Pages source set to Actions, custom domain set in Settings |
| Run locally | `pnpm -C site install && pnpm -C site build && pnpm -C site preview` (port 4321) |
| Gate the site in CI | `site.yml` build job: `astro check` (needs `@astrojs/check` + typescript), `astro build`, then a link check (lychee-action, or linkinator on `site/dist`) |

**Traps**
- No root `pnpm-workspace.yaml`: it would break `app/ui`'s lockfile and `--frozen-lockfile`.
- Never add site dependencies to `app/ui/package.json`; the dependency allowlist test in `contract.rs` fails.
- Don't touch the triggers or permissions of `release.yml`; `test_ac12_b_triggers_and_permissions` pins them.
- The CNAME file is ignored with an Actions source; set the domain in repository settings.
- `.dev` is HTTPS-only, so the site is down until the certificate is issued.
- The `tools/fidelity` scripts are bound to `?fixture=` and `data-fixture-ready`.
- Site text must not contain the minisign secret-key phrase (`ac10_g` scans every tracked file).
- Starlight with `locales.root` sets Astro's i18n itself; don't add a second top-level `i18n` block.