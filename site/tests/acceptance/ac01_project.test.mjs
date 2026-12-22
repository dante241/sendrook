import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { DIST, PAGES, REPO, SITE, walk } from './lib.mjs';

const major = (range) => Number(/(\d+)/.exec(range ?? '')?.[1]);

test('ac01_a_package_json_contract', () => {
  const pkg = JSON.parse(readFileSync(join(SITE, 'package.json'), 'utf8'));
  assert.equal(pkg.private, true);
  assert.equal(pkg.type, 'module');
  assert.equal(pkg.packageManager, 'pnpm@10.28.1');
  assert.equal(major(pkg.dependencies?.astro), 7, 'astro major 7');
  assert.ok(pkg.dependencies?.['@astrojs/starlight'], '@astrojs/starlight in dependencies');
  assert.ok(pkg.devDependencies?.['@astrojs/check'], '@astrojs/check in devDependencies');
  assert.match(pkg.devDependencies?.typescript ?? '', /^\^6(\.|$)/, 'typescript range ^6');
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
  assert.ok(existsSync(join(SITE, 'pnpm-lock.yaml')), 'site/pnpm-lock.yaml exists');
});

test('ac01_b_no_root_js_workspace', () => {
  assert.equal(existsSync(join(REPO, 'pnpm-workspace.yaml')), false, 'no root pnpm-workspace.yaml');
  assert.equal(existsSync(join(REPO, 'package.json')), false, 'no root package.json');
});

test('ac01_e_dist_has_exactly_twelve_pages_and_404', () => {
  const html = walk(DIST).filter((f) => f.endsWith('.html') && !f.startsWith('_astro/') && !f.startsWith('pagefind/'));
  const expected = [...PAGES.map((p) => p.slice(1) + 'index.html'), '404.html'].sort();
  assert.deepEqual(html, expected);
});

test('ac01_f_astro_config_site_without_base', () => {
  const cfg = readFileSync(join(SITE, 'astro.config.mjs'), 'utf8');
  assert.match(cfg, /\bsite\s*:\s*(['"`])https:\/\/sendrook\.dev\1/, "site: 'https://sendrook.dev'");
  assert.doesNotMatch(cfg, /(^|[\s{,])base\s*:/m, 'no base option');
});

test('ac01_g_gitignore_ignores_site_outputs', () => {
  const lines = readFileSync(join(REPO, '.gitignore'), 'utf8').split(/\r?\n/).map((l) => l.trim());
  for (const l of ['/site/node_modules', '/site/dist', '/site/.astro']) assert.ok(lines.includes(l), `.gitignore line ${l}`);
  const r = spawnSync('git', ['check-ignore', '-q', 'site/dist/index.html'], { cwd: REPO });
  assert.equal(r.status, 0, 'git check-ignore -q site/dist/index.html');
});
