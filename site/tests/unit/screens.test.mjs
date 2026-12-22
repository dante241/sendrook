// The website shows real app captures only: every PNG in the screens folder
// must be a byte-for-byte copy of a fidelity capture of the running app, and
// none may be a design mockup.
// Covers AC-04.a, AC-04.b and AC-04.c; the picture/img markup checks on the home page live with the home page tests.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../..');
const screensDir = join(repo, 'site/src/assets/screens');
const phasesDir = join(repo, 'agents/planning/sendrook/phases');
const mockupDir = join(repo, 'docs/design/sendrook-ui/screens');

const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');

const pngsIn = (dir) =>
  existsSync(dir)
    ? readdirSync(dir)
        .filter((name) => name.toLowerCase().endsWith('.png'))
        .map((name) => join(dir, name))
    : [];

// sha256 -> list of capture paths
function hashIndex(paths) {
  const index = new Map();
  for (const path of paths) {
    const hash = sha256(path);
    index.set(hash, [...(index.get(hash) ?? []), path]);
  }
  return index;
}

function appCaptures() {
  return readdirSync(phasesDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap((entry) => pngsIn(join(phasesDir, entry.name, 'evidence/fidelity/app')));
}

const appIndex = hashIndex(appCaptures());
const mockupIndex = hashIndex(pngsIn(mockupDir));
const screens = pngsIn(screensDir);

test('ac04_a_screens_are_real_app_captures', () => {
  assert.ok(appIndex.size > 0, 'no app fidelity captures found to compare against');
  assert.ok(screens.length >= 4, `expected >= 4 PNG in ${screensDir}, found ${screens.length}`);
  for (const path of screens) {
    assert.ok(
      appIndex.has(sha256(path)),
      `${basename(path)} does not match any agents/planning/sendrook/phases/*/evidence/fidelity/app/*.png`,
    );
  }
});

test('ac04_b_no_screen_is_a_mockup', () => {
  assert.ok(mockupIndex.size > 0, 'no mockups found to compare against');
  assert.ok(screens.length > 0, `no PNG in ${screensDir} to check`);
  for (const path of screens) {
    const hit = mockupIndex.get(sha256(path));
    assert.equal(hit, undefined, `${basename(path)} is a copy of mockup ${hit?.map((p) => basename(p)).join(', ')}`);
  }
});

test('ac04_c_main_light_and_dark_kept_by_name', () => {
  for (const name of ['main-light.png', 'main-dark-dark.png']) {
    const path = join(screensDir, name);
    assert.ok(existsSync(path), `missing ${name} in ${screensDir}`);
    const sources = appIndex.get(sha256(path)) ?? [];
    assert.ok(
      sources.some((source) => basename(source) === name),
      `${name} is not a byte copy of a fidelity app capture named ${name}`,
    );
  }
});
