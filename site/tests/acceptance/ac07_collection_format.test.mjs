import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byTag, page, readRepo, text } from './lib.mjs';

const PAGES = ['/docs/collection-format/', '/vi/docs/collection-format/'];

test('ac07_a_names_every_file_of_the_format', () => {
  const names = ['sendrook.yaml', '_collection.yaml', '_folder.yaml', '.req.yaml', 'environments/', '.env.yaml', '.sendrook/local.yaml'];
  for (const p of PAGES) for (const n of names) assert.ok(page(p).mainText.includes(n), `${p}: main has ${n}`);
});

test('ac07_b_format_version_matches_the_model_constant', () => {
  const m = /pub const CURRENT_FORMAT_VERSION: u32 = (\d+);/.exec(readRepo('crates/model/src/lib.rs'));
  assert.ok(m, 'CURRENT_FORMAT_VERSION found in crates/model/src/lib.rs');
  const want = `format_version: ${m[1]}`;
  for (const p of PAGES) {
    assert.ok(byTag(page(p).main, 'code').some((c) => text(c).trim() === want), `${p}: <code>${want}</code>`);
  }
});

test('ac07_c_example_request_is_the_selftest_file', () => {
  const want = readRepo('action/selftest/collections/selftest/health.req.yaml').replace(/\s+/g, '');
  for (const p of PAGES) {
    assert.ok(byTag(page(p).main, 'pre').some((pre) => text(pre).replace(/\s+/g, '') === want), `${p}: <pre> = health.req.yaml`);
  }
});

test('ac07_d_duplicate_suffix_and_read_only', () => {
  const en = page('/docs/collection-format/').mainText;
  assert.ok(en.includes('-2') && en.includes('read-only'), 'en main has "-2" and "read-only"');
  const vi = page('/vi/docs/collection-format/').mainText;
  assert.ok(vi.includes('-2') && vi.includes('chỉ đọc'.normalize('NFC')), 'vi main has "-2" and "chỉ đọc"');
});
