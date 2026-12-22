import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { DIST, byTag, checkDist, fixture, parse, srcsetUrls, walk } from './lib.mjs';

const REMOTE = /^(https?:|\/\/)/i;
const LINK_RELS = ['stylesheet', 'preload', 'modulepreload', 'prefetch', 'preconnect', 'dns-prefetch', 'icon', 'apple-touch-icon', 'manifest'];
const ATTRS = {
  script: ['src'], img: ['src', 'srcset'], source: ['src', 'srcset'], iframe: ['src'], video: ['src', 'poster'],
  audio: ['src'], object: ['data'], embed: ['src'],
};
const TRACKERS = [
  'google-analytics', 'googletagmanager', 'gtag(', 'plausible', 'umami', 'hotjar', 'clarity.ms', 'segment.com',
  'fonts.googleapis', 'fonts.gstatic', 'cdn.jsdelivr', 'unpkg.com', 'cdnjs',
];
const htmlFiles = () => walk(DIST).filter((f) => f.endsWith('.html'));

function cssRemoteRefs(css) {
  const refs = [];
  for (const m of css.matchAll(/url\(\s*(['"]?)([^'")]*)\1\s*\)/gi)) refs.push(m[2]);
  for (const m of css.matchAll(/@import\s+(?:url\(\s*)?(['"]?)([^'")\s;]+)/gi)) refs.push(m[2]);
  return refs.filter((r) => REMOTE.test(r.trim()));
}

test('ac09_a_request_attributes_are_same_origin', () => {
  const files = htmlFiles();
  assert.ok(files.length > 0, 'dist has html');
  for (const f of files) {
    const doc = parse(readFileSync(join(DIST, f), 'utf8'));
    for (const [tag, attrs] of Object.entries(ATTRS)) {
      for (const el of byTag(doc, tag)) {
        for (const a of attrs) {
          const v = el.attrs[a];
          if (v === undefined) continue;
          const urls = a === 'srcset' ? srcsetUrls(v) : [v.trim()];
          for (const u of urls) assert.ok(!REMOTE.test(u), `${f}: <${tag} ${a}="${v}"> is remote`);
        }
      }
    }
    for (const link of byTag(doc, 'link')) {
      const rels = (link.attrs.rel ?? '').toLowerCase().split(/\s+/);
      if (rels.some((r) => LINK_RELS.includes(r))) assert.ok(!REMOTE.test((link.attrs.href ?? '').trim()), `${f}: <link rel="${link.attrs.rel}" href="${link.attrs.href}"> is remote`);
    }
  }
});

test('ac09_b_css_urls_and_imports_are_same_origin', () => {
  assert.ok(htmlFiles().length > 0, 'dist has html');
  for (const f of walk(DIST).filter((x) => x.endsWith('.css'))) {
    assert.deepEqual(cssRemoteRefs(readFileSync(join(DIST, f), 'utf8')), [], `${f}: remote url()/@import`);
  }
  for (const f of htmlFiles()) {
    for (const style of byTag(parse(readFileSync(join(DIST, f), 'utf8')), 'style')) {
      assert.deepEqual(cssRemoteRefs(style.children.join('')), [], `${f}: remote url()/@import in <style>`);
    }
  }
});

test('ac09_c_no_tracker_or_cdn_strings', () => {
  assert.ok(htmlFiles().length > 0, 'dist has html');
  for (const f of walk(DIST)) {
    const body = readFileSync(join(DIST, f), 'latin1').toLowerCase();
    for (const t of TRACKERS) assert.ok(!body.includes(t), `${f}: contains "${t}"`);
  }
});

test('ac09_d_plain_external_links_are_allowed', () => {
  const dist = fixture({
    'index.html':
      '<!doctype html><html lang="en"><head><title>x</title>' +
      '<link rel="alternate" hreflang="vi" href="https://sendrook.dev/vi/">' +
      '<link rel="canonical" href="https://sendrook.dev/">' +
      '<link rel="sitemap" href="https://sendrook.dev/sitemap-index.xml">' +
      '</head><body><main><a href="https://github.com/dante241/sendrook">GitHub</a></main></body></html>',
  });
  const r = checkDist(['--dist', dist, '--only', 'external']);
  assert.deepEqual(r.findings.filter((x) => x.kind === 'external'), [], r.stdout + r.stderr);
  assert.equal(r.status, 0, r.stdout + r.stderr);
});

test('ac09_e_remote_script_is_reported', () => {
  const dist = fixture({
    'index.html': '<!doctype html><html lang="en"><head><title>x</title><script src="https://x.test/a.js"></script></head><body><main>x</main></body></html>',
  });
  const r = checkDist(['--dist', dist, '--only', 'external']);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.ok(r.findings.some((x) => x.kind === 'external' && x.file === 'index.html'), r.stdout + r.stderr);
});
