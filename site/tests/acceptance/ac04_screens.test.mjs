import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { REPO, SITE, byTag, internalPath, page, resolveFile, srcsetUrls, walk } from './lib.mjs';

const SCREENS = join(SITE, 'src/assets/screens');
const sha = (f) => createHash('sha256').update(readFileSync(f)).digest('hex');
const pngs = () => readdirSync(SCREENS).filter((f) => f.endsWith('.png'));
const PHASES = join(REPO, 'agents/planning/sendrook/phases');
const realShots = () =>
  new Set(
    walk(PHASES)
      .filter((f) => /^[^/]+\/evidence\/fidelity\/app\/[^/]+\.png$/.test(f))
      .map((f) => sha(join(PHASES, f))),
  );
const mockups = () => {
  const dir = join(REPO, 'docs/design/sendrook-ui/screens');
  return new Set(readdirSync(dir).filter((f) => f.endsWith('.png')).map((f) => sha(join(dir, f))));
};

test('ac04_a_screens_are_real_app_captures', () => {
  const files = pngs();
  assert.ok(files.length >= 4, `>= 4 png in site/src/assets/screens (got ${files.length})`);
  const real = realShots();
  for (const f of files) assert.ok(real.has(sha(join(SCREENS, f))), `${f} matches a phases/*/evidence/fidelity/app/*.png`);
});

test('ac04_b_no_mockup_in_screens', () => {
  const mock = mockups();
  for (const f of pngs()) assert.ok(!mock.has(sha(join(SCREENS, f))), `${f} is a mockup from docs/design/sendrook-ui/screens`);
});

test('ac04_c_main_light_and_dark_kept_by_name', () => {
  const files = pngs();
  assert.ok(files.includes('main-light.png'), 'main-light.png');
  assert.ok(files.includes('main-dark-dark.png'), 'main-dark-dark.png');
});

test('ac04_d_home_pictures_with_dark_source', () => {
  for (const p of ['/', '/vi/']) {
    const pictures = byTag(page(p).main, 'picture');
    assert.ok(pictures.length >= 4, `${p}: >= 4 <picture> in main (got ${pictures.length})`);
    for (const pic of pictures) {
      const dark = byTag(pic, 'source').find((s) => (s.attrs.media ?? '').replace(/\s+/g, '') === '(prefers-color-scheme:dark)');
      assert.ok(dark?.attrs.srcset, `${p}: <picture> has <source media="(prefers-color-scheme: dark)" srcset>`);
      const img = byTag(pic, 'img')[0];
      assert.ok(img?.attrs.src, `${p}: <picture> has <img src>`);
      const urls = [...srcsetUrls(dark.attrs.srcset), img.attrs.src, ...srcsetUrls(img.attrs.srcset ?? '')];
      for (const u of urls) {
        const t = internalPath(u, p);
        assert.ok(t && resolveFile(t.pathname), `${p}: image ${u} is a file in dist`);
      }
    }
  }
});

test('ac04_e_home_images_have_alt_width_height', () => {
  for (const p of ['/', '/vi/']) {
    for (const img of byTag(page(p).main, 'img')) {
      assert.ok(img.attrs.alt?.trim(), `${p}: <img src="${img.attrs.src}"> has non-empty alt`);
      assert.ok(img.attrs.width, `${p}: <img src="${img.attrs.src}"> has width`);
      assert.ok(img.attrs.height, `${p}: <img src="${img.attrs.src}"> has height`);
    }
  }
});
