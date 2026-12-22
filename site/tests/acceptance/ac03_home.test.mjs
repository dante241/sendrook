import assert from 'node:assert/strict';
import { test } from 'node:test';
import { GITHUB, byTag, findAll, first, page, text } from './lib.mjs';

const HOMES = ['/', '/vi/'];
const SHELL_PAGES = ['/', '/vi/', '/download/', '/vi/download/'];
const hrefs = (node) => byTag(node, 'a').map((a) => a.attrs.href);

test('ac03_a_one_h1_and_intro', () => {
  for (const p of HOMES) assert.equal(byTag(page(p).doc, 'h1').length, 1, `${p}: exactly one <h1>`);
  assert.ok(page('/').mainText.includes('Local-first'), '/ main has "Local-first"');
  assert.ok(page('/').mainText.includes('API client'), '/ main has "API client"');
});

test('ac03_b_feature_list_names_the_protocols', () => {
  for (const p of HOMES) {
    const t = page(p).mainText.toLowerCase();
    for (const w of ['GraphQL', 'gRPC', 'WebSocket', 'YAML', 'git', 'CLI']) assert.ok(t.includes(w.toLowerCase()), `${p}: main has ${w}`);
    const features = findAll(page(p).main, (e) => e.attrs.id === 'features')[0];
    assert.ok(features, `${p}: element id="features" in main`);
    assert.ok(byTag(features, 'li').length >= 6, `${p}: #features has >= 6 <li>`);
  }
});

test('ac03_c_privacy_sentence', () => {
  const en = page('/').mainText.toLowerCase();
  assert.ok(en.includes('no account'), '/ main has "no account"');
  assert.ok(en.includes('telemetry'), '/ main has "telemetry"');
  const vi = page('/vi/').mainText.toLowerCase();
  assert.ok(vi.includes('tài khoản'.normalize('NFC')), '/vi/ main has "tài khoản"');
  assert.ok(vi.includes('telemetry'), '/vi/ main has "telemetry"');
});

test('ac03_d_calls_to_action_in_the_same_language', () => {
  assert.ok(hrefs(page('/').main).includes('/download/'), '/ main links /download/');
  assert.ok(hrefs(page('/').main).includes('/docs/quick-start/'), '/ main links /docs/quick-start/');
  assert.ok(hrefs(page('/vi/').main).includes('/vi/download/'), '/vi/ main links /vi/download/');
  assert.ok(hrefs(page('/vi/').main).includes('/vi/docs/quick-start/'), '/vi/ main links /vi/docs/quick-start/');
  assert.ok(!hrefs(page('/vi/').doc).includes('/download/'), '/vi/ has no href="/download/"');
});

test('ac03_e_footer_license_and_github', () => {
  for (const p of SHELL_PAGES) {
    const footer = first(page(p).doc, 'footer');
    assert.ok(footer, `${p}: <footer>`);
    assert.ok(text(footer).includes('MIT OR Apache-2.0'), `${p}: footer has "MIT OR Apache-2.0"`);
    assert.ok(hrefs(footer).includes(GITHUB), `${p}: footer links ${GITHUB}`);
  }
});

test('ac03_f_header_links_home_download_quick_start', () => {
  for (const p of SHELL_PAGES) {
    const header = first(page(p).doc, 'header');
    assert.ok(header, `${p}: <header>`);
    const pre = p.startsWith('/vi/') ? '/vi' : '';
    for (const target of [pre + '/', pre + '/download/', pre + '/docs/quick-start/']) {
      assert.ok(hrefs(header).includes(target), `${p}: header links ${target}`);
    }
  }
});

test('ac03_g_title_and_description', () => {
  for (const p of HOMES) {
    const title = text(first(page(p).doc, 'title') ?? { children: [] });
    assert.ok(title.includes('Sendrook'), `${p}: <title> has "Sendrook"`);
    const desc = byTag(page(p).doc, 'meta').find((m) => m.attrs.name === 'description');
    assert.ok(desc && desc.attrs.content?.trim(), `${p}: non-empty <meta name="description">`);
  }
});
