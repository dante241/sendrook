import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { PAGES, SITE, checkDist, fixture, page, walk } from './lib.mjs';

const SRC = join(SITE, 'src');
const EM_DASH = '\u2014';
const PHYSICAL = [
  /\b(margin|padding|border)-(left|right)\b/,
  /(^|[;{\s])(left|right)\s*:/m,
  /text-align:\s*(left|right)/,
  /float:\s*(left|right)/,
];
const utf8 = new TextDecoder('utf-8', { fatal: true });
const asText = (buf) => {
  try {
    return utf8.decode(buf);
  } catch {
    return null; // binary file (image)
  }
};

test('ac12_a_no_em_dash_in_page_text', () => {
  for (const p of PAGES) assert.ok(!page(p).mainText.includes(EM_DASH), `${p}: main text has an em dash`);
});

test('ac12_b_no_em_dash_in_site_sources', () => {
  const files = walk(SRC);
  assert.ok(files.length > 0, 'site/src has files');
  for (const f of files) {
    const t = asText(readFileSync(join(SRC, f)));
    if (t !== null) assert.ok(!t.includes(EM_DASH), `site/src/${f} has an em dash`);
  }
});

test('ac12_c_authored_css_uses_logical_properties', () => {
  const blocks = [];
  for (const f of walk(SRC)) {
    const body = readFileSync(join(SRC, f), 'utf8');
    if (f.endsWith('.css')) blocks.push([f, body]);
    if (f.endsWith('.astro')) for (const m of body.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) blocks.push([f, m[1]]);
  }
  for (const [f, css] of blocks) for (const re of PHYSICAL) assert.doesNotMatch(css, re, `site/src/${f}: physical property`);
});

test('ac12_d_logical_css_check_flags_physical_only', () => {
  const dist = fixture({ 'index.html': '<!doctype html><html lang="en"><head><title>x</title></head><body><main>x</main></body></html>' });
  const bad = fixture({ 'a.css': '.a{margin-left:4px}\n' });
  const good = fixture({ 'a.css': '.a{margin-inline-start:4px}\n' });
  const rb = checkDist(['--dist', dist, '--src', bad, '--only', 'logical-css']);
  assert.equal(rb.status, 1, rb.stdout + rb.stderr);
  assert.ok(rb.findings.some((x) => x.kind === 'logical-css' && x.file === 'a.css'), rb.stdout + rb.stderr);
  const rg = checkDist(['--dist', dist, '--src', good, '--only', 'logical-css']);
  assert.equal(rg.status, 0, rg.stdout + rg.stderr);
  assert.deepEqual(rg.findings, []);
});
