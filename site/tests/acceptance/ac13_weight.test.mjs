import assert from 'node:assert/strict';
import { statSync } from 'node:fs';
import { test } from 'node:test';
import { DIST, byTag, checkDist, fixture, internalPath, page, pageFile, resolveFile, walk } from './lib.mjs';

const BUDGET = 153_600;
const rels = (l) => (l.attrs.rel ?? '').toLowerCase().split(/\s+/);

test('ac13_a_home_html_css_js_within_150kb', () => {
  for (const p of ['/', '/vi/']) {
    const { doc } = page(p);
    const refs = [
      ...byTag(doc, 'link').filter((l) => rels(l).includes('stylesheet') || rels(l).includes('modulepreload')).map((l) => l.attrs.href),
      ...byTag(doc, 'script').map((s) => s.attrs.src),
    ].filter(Boolean);
    const files = new Set();
    for (const r of refs) {
      const t = internalPath(r, p);
      if (!t) continue;
      const f = resolveFile(t.pathname);
      assert.ok(f, `${p}: ${r} exists in dist`);
      files.add(f);
    }
    let total = statSync(pageFile(p)).size;
    for (const f of files) total += statSync(f).size;
    assert.ok(total <= BUDGET, `${p}: ${total} bytes > ${BUDGET}`);
  }
});

test('ac13_b_hero_eager_other_images_lazy', () => {
  for (const p of ['/', '/vi/']) {
    const imgs = byTag(page(p).main, 'img');
    assert.ok(imgs.length > 0, `${p}: main has images`);
    assert.notEqual(imgs[0].attrs.loading, 'lazy', `${p}: hero image is lazy`);
    for (const img of imgs.slice(1)) assert.equal(img.attrs.loading, 'lazy', `${p}: <img src="${img.attrs.src}"> not lazy`);
  }
});

test('ac13_c_no_font_files', () => {
  const files = walk(DIST);
  assert.ok(files.length > 0, 'dist exists');
  assert.deepEqual(files.filter((f) => /\.(woff2?|ttf|otf)$/i.test(f)), []);
});

test('ac13_d_heavy_home_is_reported', () => {
  const dist = fixture({
    'index.html': '<!doctype html><html lang="en"><head><title>x</title><script type="module" src="/_astro/big.js"></script></head><body><main>x</main></body></html>',
    '_astro/big.js': 'x'.repeat(160_000),
  });
  const r = checkDist(['--dist', dist, '--only', 'weight']);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.ok(r.findings.some((x) => x.kind === 'weight'), r.stdout + r.stderr);
});
