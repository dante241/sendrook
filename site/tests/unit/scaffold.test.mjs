// Site scaffold: a private pnpm package with a pinned toolchain, no shared workspace at the repo root,
// the site origin without a base path, ignored build outputs (install and type check run as their own
// gate steps), and, on the /docs/ <-> /vi/docs/ pair, the html lang, hreflang alternates and language switch.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { join, resolve } from 'node:path';

const siteDir = fileURLToPath(new URL('../../', import.meta.url));
const repoDir = resolve(siteDir, '..');
const distDir = process.env.SITE_DIST || join(siteDir, 'dist');
const ORIGIN = 'https://sendrook.dev';

const readJson = (p) => JSON.parse(readFileSync(p, 'utf8'));
const readText = (p) => readFileSync(p, 'utf8');

function majorOf(range) {
  const m = /(\d+)/.exec(range ?? '');
  return m ? Number(m[1]) : NaN;
}

function attrs(tag) {
  const out = {};
  for (const m of tag.matchAll(/([a-zA-Z:-]+)\s*=\s*("([^"]*)"|'([^']*)'|([^\s"'>]+))/g)) {
    out[m[1].toLowerCase()] = m[3] ?? m[4] ?? m[5];
  }
  return out;
}

function tags(html, name) {
  return [...html.matchAll(new RegExp(`<${name}\\b[^>]*>`, 'gi'))].map((m) => attrs(m[0]));
}

function body(html) {
  const i = html.search(/<body\b/i);
  assert.ok(i >= 0, 'page has a <body>');
  return html.slice(i);
}

function page(path) {
  const file = join(distDir, path, 'index.html');
  assert.ok(existsSync(file), `built page ${path} exists at ${file}`);
  return readText(file);
}

test('ac01_a_package_json_is_a_private_pnpm_module_with_pinned_toolchain', () => {
  const pkg = readJson(join(siteDir, 'package.json'));
  assert.equal(pkg.private, true);
  assert.equal(pkg.type, 'module');
  assert.equal(pkg.packageManager, 'pnpm@10.28.1');

  assert.ok(pkg.dependencies?.astro, 'dependencies.astro');
  assert.equal(majorOf(pkg.dependencies.astro), 7, 'astro major 7');
  assert.ok(pkg.dependencies?.['@astrojs/starlight'], 'dependencies.@astrojs/starlight');

  assert.ok(pkg.devDependencies?.['@astrojs/check'], 'devDependencies.@astrojs/check');
  const ts = pkg.devDependencies?.typescript;
  assert.ok(ts, 'devDependencies.typescript');
  assert.match(ts, /^\^6(\.|$)/, 'typescript range is ^6');
  assert.equal(majorOf(ts), 6);

  assert.deepEqual(
    {
      build: pkg.scripts?.build,
      check: pkg.scripts?.check,
      'check:dist': pkg.scripts?.['check:dist'],
      'check:layout': pkg.scripts?.['check:layout'],
      test: pkg.scripts?.test,
    },
    {
      build: 'astro build',
      check: 'astro check',
      'check:dist': 'node scripts/check-dist.mjs --src src',
      'check:layout': 'node scripts/layout.mjs',
      test: 'node --test "tests/unit/*.test.mjs"',
    },
  );

  assert.ok(existsSync(join(siteDir, 'pnpm-lock.yaml')), 'site/pnpm-lock.yaml exists');
});

test('ac01_b_repo_root_has_no_shared_workspace_or_package_json', () => {
  assert.equal(existsSync(join(repoDir, 'pnpm-workspace.yaml')), false, 'no root pnpm-workspace.yaml');
  assert.equal(existsSync(join(repoDir, 'package.json')), false, 'no root package.json');
});

test('ac01_f_astro_config_sets_site_origin_without_base', () => {
  const cfg = readText(join(siteDir, 'astro.config.mjs'));
  assert.match(cfg, /\bsite\s*:\s*['"]https:\/\/sendrook\.dev['"]/);
  assert.doesNotMatch(cfg, /^\s*base\s*:/m, 'no base option');
  assert.doesNotMatch(cfg, /^\s*i18n\s*:/m, 'locales come from Starlight only, no top-level i18n block');
});

test('ac01_g_gitignore_ignores_site_build_outputs', () => {
  const lines = readText(join(repoDir, '.gitignore')).split(/\r?\n/).map((l) => l.trim());
  for (const entry of ['/site/node_modules', '/site/dist', '/site/.astro']) {
    assert.ok(lines.includes(entry), `.gitignore has ${entry}`);
  }
  assert.doesNotThrow(() =>
    execFileSync('git', ['check-ignore', '-q', 'site/dist/index.html'], { cwd: repoDir, stdio: 'ignore' }),
  );
});

const PAIRS = [
  { path: '/docs/', lang: 'en', pair: '/vi/docs/', en: '/docs/', vi: '/vi/docs/' },
  { path: '/vi/docs/', lang: 'vi', pair: '/docs/', en: '/docs/', vi: '/vi/docs/' },
];

for (const p of PAIRS) {
  const slug = p.lang === 'en' ? 'docs' : 'vi_docs';

  test(`ac02_b_${slug}_html_lang_is_${p.lang}`, () => {
    const html = tags(page(p.path), 'html')[0];
    assert.ok(html, 'has <html>');
    assert.equal(html.lang, p.lang);
  });

  test(`ac02_c_${slug}_has_hreflang_alternates_for_both_locales`, () => {
    const alternates = tags(page(p.path), 'link').filter((l) => (l.rel ?? '').split(/\s+/).includes('alternate'));
    const byLang = Object.fromEntries(alternates.filter((l) => l.hreflang).map((l) => [l.hreflang, l.href]));
    assert.equal(byLang.en, `${ORIGIN}${p.en}`);
    assert.equal(byLang.vi, `${ORIGIN}${p.vi}`);
  });

  test(`ac02_d_${slug}_language_switch_points_to_the_paired_page`, () => {
    const b = body(page(p.path));
    const targets = [...tags(b, 'a').map((a) => a.href), ...tags(b, 'option').map((o) => o.value)];
    assert.ok(targets.includes(p.pair), `an <a href> or <option value> in <body> targets ${p.pair}`);
  });
}
