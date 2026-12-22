// The download page in English and Vietnamese: where to get the app and the CLI,
// what each platform needs, and what to expect from an unsigned build, without
// ever naming a fixed version.
// The footer and header links of /download/ and /vi/download/ are checked here too.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { byTag, first, GITHUB, page, readRepo, text } from '../acceptance/lib.mjs';

const PAGES = ['/download/', '/vi/download/'];
const LATEST = `${GITHUB}/releases/latest`;
const BREW = 'brew install dante241/tap/sendrook';
const CARGO = 'cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked';

const local = (p, path) => (p.startsWith('/vi/') ? `/vi${path}` : path);
const hrefs = (node) => byTag(node, 'a').map((a) => a.attrs.href ?? '');
const codes = (node) => byTag(node, 'code').map((c) => text(c).trim());

test('ac05_a_main_links_to_latest_release', () => {
  for (const p of PAGES) {
    assert.ok(hrefs(page(p).main).includes(LATEST), `${p}: main has <a href="${LATEST}">`);
  }
});

test('ac05_h_main_links_each_installer_directly', () => {
  // Stable asset names from releaseAssetNamePattern in release.yml; releases/latest/download/ always serves the newest.
  const files = ['Sendrook_aarch64.dmg', 'Sendrook_x64.dmg', 'Sendrook_x64.msi', 'Sendrook_amd64.AppImage', 'Sendrook_amd64.deb'];
  for (const p of PAGES) {
    const links = hrefs(page(p).main);
    for (const f of files) {
      assert.ok(links.includes(`${LATEST}/download/${f}`), `${p}: main links ${LATEST}/download/${f}, got ${JSON.stringify(links)}`);
    }
  }
});

test('ac05_b_main_names_every_desktop_package', () => {
  for (const p of PAGES) {
    const { mainText } = page(p);
    for (const word of ['.dmg', 'Apple silicon', 'Intel', '.msi', '.AppImage', '.deb']) {
      assert.ok(mainText.includes(word), `${p}: main text has "${word}"`);
    }
  }
});

test('ac05_c_install_commands_are_verbatim_code', () => {
  for (const p of PAGES) {
    const list = codes(page(p).main);
    assert.ok(list.includes(BREW), `${p}: a <code> is exactly "${BREW}", got ${JSON.stringify(list)}`);
    assert.ok(list.includes(CARGO), `${p}: a <code> is exactly "${CARGO}", got ${JSON.stringify(list)}`);
  }
});

test('ac05_d_main_names_cli_archive_pattern', () => {
  for (const p of PAGES) {
    const { mainText } = page(p);
    for (const word of ['sendrook-<version>-<target>.tar.gz', '.zip', '.sha256']) {
      assert.ok(mainText.includes(word), `${p}: main text has "${word}"`);
    }
  }
});

test('ac05_e_main_states_system_requirements', () => {
  // The page states what the build actually requires.
  const tauri = JSON.parse(readRepo('app/src-tauri/tauri.conf.json'));
  const macos = /^(\d+)/.exec(tauri.bundle?.macOS?.minimumSystemVersion ?? '')?.[1];
  const webkit = (tauri.bundle?.linux?.deb?.depends ?? []).some((d) => d.includes('webkit2gtk-4.1'));
  const rust = /rust-version\s*=\s*"([^"]+)"/.exec(readRepo('Cargo.toml'))?.[1];
  assert.equal(macos, '11', 'tauri.conf.json macOS minimum is 11');
  assert.ok(webkit, 'tauri.conf.json deb depends on webkit2gtk-4.1');
  assert.equal(rust, '1.98', 'Cargo.toml rust-version is 1.98');
  for (const p of PAGES) {
    const { mainText } = page(p);
    for (const word of [`macOS ${macos}`, 'Windows 10', 'webkit2gtk-4.1', `Rust ${rust}`]) {
      assert.ok(mainText.includes(word), `${p}: main text has "${word}"`);
    }
  }
});

test('ac05_f_main_explains_unsigned_builds', () => {
  for (const p of PAGES) {
    const { mainText } = page(p);
    assert.ok(mainText.includes('Gatekeeper'), `${p}: main text has "Gatekeeper"`);
    assert.ok(mainText.includes('SmartScreen'), `${p}: main text has "SmartScreen"`);
  }
  assert.ok(page('/download/').mainText.includes('Privacy & Security'), '/download/: main text has "Privacy & Security"');
});

test('ac05_g_no_hard_coded_version', () => {
  for (const p of PAGES) {
    const { mainText } = page(p);
    const versions = mainText.match(/\b\d+\.\d+\.\d+\b/g);
    assert.equal(versions, null, `${p}: main text names no X.Y.Z version, found ${JSON.stringify(versions)}`);
    for (const href of hrefs(page(p).doc)) {
      assert.ok(!href.includes('/releases/tag/'), `${p}: no link to a release tag: ${href}`);
      assert.ok(!href.includes('/releases/download/v'), `${p}: no link to a versioned asset: ${href}`);
    }
  }
});

test('ac03_e_footer_has_license_and_github', () => {
  for (const p of PAGES) {
    const footer = first(page(p).doc, 'footer');
    assert.ok(footer, `${p}: has <footer>`);
    assert.ok(text(footer).includes('MIT OR Apache-2.0'), `${p}: footer has "MIT OR Apache-2.0"`);
    assert.ok(hrefs(footer).includes(GITHUB), `${p}: footer links to ${GITHUB}`);
  }
});

test('ac03_f_header_links_stay_in_language', () => {
  for (const p of PAGES) {
    const header = first(page(p).doc, 'header');
    assert.ok(header, `${p}: has <header>`);
    const links = hrefs(header);
    for (const path of ['/', '/download/', '/docs/quick-start/']) {
      assert.ok(links.includes(local(p, path)), `${p}: header links to ${local(p, path)}, got ${JSON.stringify(links)}`);
    }
  }
});
