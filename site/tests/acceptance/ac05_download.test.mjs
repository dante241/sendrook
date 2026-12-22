import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byTag, findAll, page, text } from './lib.mjs';

const PAGES = ['/download/', '/vi/download/'];
const LATEST = 'https://github.com/dante241/sendrook/releases/latest';
const BREW = 'brew install dante241/tap/sendrook';
const CARGO = 'cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked';
const has = (p, words) => {
  for (const w of words) assert.ok(page(p).mainText.includes(w), `${p}: main has "${w}"`);
};

test('ac05_a_links_latest_release', () => {
  for (const p of PAGES) assert.ok(byTag(page(p).main, 'a').some((a) => a.attrs.href === LATEST), `${p}: <a href="${LATEST}">`);
});

test('ac05_b_names_app_installers', () => {
  for (const p of PAGES) has(p, ['.dmg', 'Apple silicon', 'Intel', '.msi', '.AppImage', '.deb']);
});

test('ac05_c_install_commands_verbatim', () => {
  for (const p of PAGES) {
    const codes = findAll(page(p).main, (e) => e.tag === 'code').map((c) => text(c).trim());
    assert.ok(codes.includes(BREW), `${p}: <code>${BREW}</code>`);
    assert.ok(codes.includes(CARGO), `${p}: <code>${CARGO}</code>`);
  }
});

test('ac05_d_cli_archive_pattern', () => {
  for (const p of PAGES) has(p, ['sendrook-<version>-<target>.tar.gz', '.zip', '.sha256']);
});

test('ac05_e_system_requirements', () => {
  for (const p of PAGES) has(p, ['macOS 11', 'Windows 10', 'webkit2gtk-4.1', 'Rust 1.98']);
});

test('ac05_f_unsigned_app_notes', () => {
  for (const p of PAGES) has(p, ['Gatekeeper', 'SmartScreen']);
  has('/download/', ['Privacy & Security']);
});

test('ac05_g_no_hard_coded_version', () => {
  for (const p of PAGES) {
    assert.doesNotMatch(page(p).mainText, /\b\d+\.\d+\.\d+\b/, `${p}: main text has a X.Y.Z version`);
    for (const el of findAll(page(p).doc, (e) => e.attrs.href !== undefined)) {
      const href = el.attrs.href;
      assert.ok(!href.includes('/releases/tag/') && !href.includes('/releases/download/v'), `${p}: href ${href} pins a release`);
    }
  }
});
