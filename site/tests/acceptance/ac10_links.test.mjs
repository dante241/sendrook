import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { DIST, checkDist, findAll, fixture, internalPath, parse, resolveFile, srcsetUrls, walk } from './lib.mjs';

const ids = new Map();
const idsOf = (file) => {
  if (!ids.has(file)) ids.set(file, new Set(findAll(parse(readFileSync(file, 'utf8')), (e) => e.attrs.id !== undefined).map((e) => e.attrs.id)));
  return ids.get(file);
};
// URL path a dist html file is served at: `a/index.html` -> `/a/`, `404.html` -> `/404.html`.
const urlOf = (f) => '/' + (f.endsWith('index.html') ? f.slice(0, -'index.html'.length) : f);

function refs(doc) {
  const out = [];
  for (const el of findAll(doc, () => true)) {
    if ((el.tag === 'a' || el.tag === 'link') && el.attrs.href !== undefined) out.push(el.attrs.href);
    if (el.attrs.src !== undefined) out.push(el.attrs.src);
    if (el.attrs.srcset !== undefined) out.push(...srcsetUrls(el.attrs.srcset));
  }
  return out;
}

function broken() {
  const errors = { files: [], ids: [] };
  for (const f of walk(DIST).filter((x) => x.endsWith('.html'))) {
    const from = urlOf(f);
    for (const ref of refs(parse(readFileSync(join(DIST, f), 'utf8')))) {
      const t = internalPath(ref, from);
      if (!t) continue;
      const target = resolveFile(t.pathname);
      if (!target) errors.files.push(`${f}: ${ref}`);
      else if (t.hash && target.endsWith('.html') && !idsOf(target).has(t.hash)) errors.ids.push(`${f}: ${ref}`);
    }
  }
  return errors;
}

let result;
const once = () => (result ??= broken());

test('ac10_a_internal_references_resolve_to_files', () => {
  assert.ok(walk(DIST).some((f) => f.endsWith('.html')), 'dist has html');
  assert.deepEqual(once().files, []);
});

test('ac10_b_fragments_exist_on_target_page', () => {
  assert.ok(walk(DIST).some((f) => f.endsWith('.html')), 'dist has html');
  assert.deepEqual(once().ids, []);
});

test('ac10_c_broken_links_are_reported_external_and_mailto_ignored', () => {
  const page = (body) => `<!doctype html><html lang="en"><head><title>x</title></head><body><main>${body}</main></body></html>`;
  const dist = fixture({
    'index.html': page('<a href="/nope/">x</a>'),
    'docs/cli/index.html': page('<h2 id="sendrook-run">run</h2>'),
    'a/index.html': page('<a href="/docs/cli/#sendrook-zzz">x</a>'),
    'b/index.html': page('<a href="mailto:a@b.c">m</a><a href="https://github.com/dante241/sendrook">g</a><a href="/docs/cli/#sendrook-run">ok</a>'),
  });
  const r = checkDist(['--dist', dist, '--only', 'links']);
  const files = r.findings.filter((x) => x.kind === 'links').map((x) => x.file);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.ok(files.includes('index.html'), `/nope/ reported\n${r.stdout}`);
  assert.ok(files.includes('a/index.html'), `#sendrook-zzz reported\n${r.stdout}`);
  assert.ok(!files.includes('b/index.html'), `mailto/external/valid id not reported\n${r.stdout}`);
});
