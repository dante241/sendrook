// The Import sheet showing a batch of many sources at its Review step, as the artboard draws it.
//
// | Clause  | Test |
// |---------|------|
// | AC-14.a | title counts the inputs of a path batch; a pasted batch keeps the plain title |
// | AC-14.b | caption of a sheet opened from a drop, by platform; other openings keep the hint |
// | AC-14.c | the steps show Review |
// | AC-14.d | one row per item: name and file, Bruno folder, indented environment and globals |
// | AC-14.e | in `import-formats.test.ts` (with the rename-less environment row of AC-14.d) |
// | AC-14.f | include checkboxes default to included_default, HAR row dimmed |
// | AC-14.g | commit button counts the selected requests; nothing selected disables it |
// | AC-14.h | a source error is one row with its translated code and no checkbox |
// | AC-14.i | secrets count and names, scripts and examples totals |
// | AC-14.j | warning locations prefixed with the source unless they start with its collection |
// | AC-17.c | the new import.ftl keys exist in en and vi without an em dash |
//
// Spec: steps use the existing Segmented (`aria-pressed` on the current step), the sheet is a Sheet (title via
// `aria-labelledby`), environment and globals rows carry class `indent`.
import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { localeSources } from '../../../../tests/acceptance/harness';
import { setLang, t, tCode } from '../../i18n';
import {
  batch,
  checkOf,
  commitButton,
  mount,
  mountReview,
  oneId,
  byId,
  rowByKey,
  rowKeys,
  rows,
  source,
  textOf,
  toggle,
} from './import-m4c-fixtures';

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(async () => null),
  save: vi.fn(async () => null),
}));

const PLATFORMS = ['platform-macos', 'platform-windows', 'platform-linux'];

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  document.documentElement.classList.remove(...PLATFORMS);
});

function title(): string {
  const dialog = oneId('import-dialog');
  const id = dialog?.getAttribute('aria-labelledby');
  return textOf(id ? document.getElementById(id) : null);
}

const cell = (key: string, id: string) => textOf(oneId(id, rowByKey(key)));

describe('AC-14 review of a batch', () => {
  it('ac14_a title counts the inputs of a path batch; a pasted batch keeps the plain title', async () => {
    await mountReview();
    expect(title()).toBe(t('import-title-files', { count: 4 }));
    cleanup();
    mount();
    await fireEvent.input(oneId('import-text')!, {
      target: { value: 'curl https://x.test' },
    });
    await fireEvent.click(oneId('import-preview-text')!);
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(title()).toBe('Import');
  });

  it('ac14_b a dropped batch names Finder on macOS only; other openings keep the hint', async () => {
    document.documentElement.classList.add('platform-macos');
    await mountReview();
    expect(textOf(oneId('import-caption'))).toBe('Dropped from Finder · nothing is written until you click Import');
    for (const p of ['platform-windows', 'platform-linux']) {
      cleanup();
      document.documentElement.classList.remove(...PLATFORMS);
      document.documentElement.classList.add(p);
      await mountReview();
      const caption = textOf(oneId('import-caption'));
      expect(caption).not.toContain('Finder');
    }
    cleanup();
    mount();
    expect(textOf(oneId('import-caption'))).toBe(t('import-hint'));
  });

  it('ac14_c the steps show Review', async () => {
    await mountReview();
    expect(oneId('import-step-review')?.getAttribute('aria-pressed')).toBe('true');
  });

  it('ac14_d one row per item with name and file, Bruno folder, indented environment and globals', async () => {
    await mountReview();
    expect(rowKeys()).toEqual(['k-team', 'k-dev', 'k-globals', 'k-auth', 'k-pet', 'k-har']);
    expect(cell('k-team', 'import-row-name')).toBe('Team API');
    expect(cell('k-team', 'import-row-file')).toBe('team.postman_collection.json');
    expect(cell('k-auth', 'import-row-file')).toBe(t('import-row-folder', { name: 'auth', count: 12 }));
    expect(rowByKey('k-dev').classList.contains('indent')).toBe(true);
    expect(textOf(rowByKey('k-dev'))).toMatch(/Environment\s*["“]dev["”]\s*→\s*Development \(2\)/);
    expect(rowByKey('k-globals').classList.contains('indent')).toBe(true);
    expect(rowByKey('k-team').classList.contains('indent')).toBe(false);
    expect(textOf(rowByKey('k-globals'))).toContain('Globals · 5 variables');
  });

  it('ac14_f checkboxes default to included_default and the HAR row is dimmed', async () => {
    await mountReview();
    expect(rowKeys().map((k) => checkOf(k).checked)).toEqual([true, true, true, true, true, false]);
    expect(checkOf('k-team').getAttribute('aria-label')).toBe('Include Team API');
    expect(rowByKey('k-har').dataset.dim).toBe('true');
    expect(rowByKey('k-team').dataset.dim).not.toBe('true');
  });

  it('ac14_g commit button counts the selected requests; nothing selected disables it', async () => {
    await mountReview();
    expect(textOf(commitButton())).toBe('Import 67 Requests');
    await toggle('k-har');
    expect(textOf(commitButton())).toBe('Import 210 Requests');
    for (const k of rowKeys()) if (checkOf(k).checked) await toggle(k);
    expect(commitButton().disabled).toBe(true);
  });

  it('ac14_h a source error is one row with its translated code and no checkbox', async () => {
    const error = {
      code: 'import.bru_syntax',
      message: 'bad',
      detail: { file: 'broken.bru', line: '3' },
    };
    await mountReview({
      import_preview_paths: () =>
        batch([source('/x/broken.bru', 'broken.bru', null, [], { error })], {
          inputs: 1,
        }),
    });
    await waitFor(() => expect(byId('import-row-error')).toHaveLength(1));
    const row = byId('import-row-error')[0];
    expect(row.dataset.code).toBe('import.bru_syntax');
    expect(textOf(row)).toContain(tCode('import.bru_syntax', error.detail));
    expect(oneId('import-row-check', row)).toBeNull();
  });

  // Spec (T10 contract): the secrets count keeps the M4 key import-secrets-to {count, platform}.
  it('ac14_i secrets count and names, scripts and examples totals', async () => {
    await mountReview();
    const secrets = textOf(oneId('import-secrets'));
    const counted = ['mac', 'other'].map((platform) => t('import-secrets-to', { count: 4, platform }));
    expect(
      counted.some((c) => secrets.includes(c)),
      `${secrets} vs ${counted.join(' | ')}`,
    ).toBe(true);
    expect(textOf(oneId('import-secret-names'))).toBe('accessToken, clientSecret, apiKey, dbPassword');
    const totals = textOf(oneId('import-scripts-examples'));
    expect(totals).toMatch(/\b14\b/);
    expect(totals).toMatch(/\b6\b/);
  });

  it('ac14_j warning locations are prefixed with the source unless they start with its collection', async () => {
    await mountReview();
    const locations = byId('import-warning').map((w) => textOf(oneId('import-warning-location', w)));
    expect(locations).toEqual(
      expect.arrayContaining([
        'Team API / Auth / Refresh token',
        'dev.postman_environment.json',
        'swagger.json › paths./pet/{petId}/uploadImage',
        'notes.txt',
      ]),
    );
  });
});

describe('AC-17.c import strings', () => {
  const KEYS = [
    'import-format-bruno',
    'import-format-har',
    'import-format-swagger2',
    'import-title-files',
    'import-caption-dropped',
    'import-pick-folder',
    'import-add-files',
    'import-add-files-files',
    'import-add-files-folder',
    'import-pick',
    'import-drop-title',
    'import-drop-caption',
    'import-row-include',
    'import-row-folder',
    'import-row-environment',
    'import-row-globals',
    'import-scripts-examples-hint',
    'import-warning-location',
  ];

  it('ac17_c new import.ftl keys exist in en and vi without an em dash', () => {
    const files = Object.entries(localeSources()).filter(([p]) => /\/locales\/(en|vi)\/import\.ftl$/.test(p));
    expect(files).toHaveLength(2);
    for (const [path, text] of files) {
      const ids = new Set(text.split('\n').map((l) => l.split('=')[0].trim()));
      for (const key of KEYS) expect(ids.has(key), `${path} lacks ${key}`).toBe(true);
      expect(text.includes('—'), `${path} has an em dash`).toBe(false);
    }
  });
});
