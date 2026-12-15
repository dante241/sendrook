// A theme selected in the Extensions window. The toolbar shows its name and kind, and Use Theme writes
// `color_theme` (then reads In Use). Export… saves the file. Remove asks first and is offered only for
// theme files. The gallery is a radio group of swatches with Import Theme… last. Import / Install from
// File… opens a `.sendrook-theme.json`, previews it with its translated warnings, then installs or
// replaces it. A cancelled dialog does nothing, a preview error shows a coded card, and catalog warnings
// show above the gallery.
//
// | Clause  | Tests |
// | AC-24.a | ac24_a_* |
// | AC-24.b | ac24_b_* |
// | AC-24.c | ac24_c_* |
// | AC-24.d | ac24_d_* |
// | AC-24.e | ac24_e_* (swatch size: fidelity AC-29) |
// | AC-24.f | ac24_f_* |
// | AC-24.g | ac24_g_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { lastCall, menuItem, menus } from '../harness';
import {
  DEFAULT_ID,
  FROST_ACTIVE,
  FROST_FILE,
  FROST_ID,
  NORD_ID,
  alertOf,
  backend,
  callsOf,
  cancelAlert,
  catalog,
  closeWindow,
  codeText,
  confirmAlert,
  diagnostic,
  dialogOptions,
  errorInfo,
  extRow,
  find,
  isDisabled,
  one,
  all,
  openExtensions,
  preview,
  resetBackend,
  selected,
  settle,
  shows,
  swatch,
  text,
  withFrost,
  type Json,
} from './helpers';

beforeEach(() => resetBackend({ catalog: withFrost() }));
afterEach(closeWindow);

const FROST_ITEM = `theme:${FROST_ID}`;
const NORD_ITEM = `theme:${NORD_ID}`;

/** The `color_theme` of the last `settings_set`. */
const writtenTheme = (): Json => lastCall('settings_set')?.settings?.color_theme ?? null;

/** Waits until the dialog `kind` was shown once more than `before`. */
async function dialogShown(kind: 'open' | 'save', before = 0): Promise<void> {
  await waitFor(() => expect(callsOf(`plugin:dialog|${kind}`).length).toBeGreaterThan(before));
}

describe('AC-24 toolbar', () => {
  it('ac24_a_frost_title_and_subtitle', async () => {
    await openExtensions({ item: FROST_ITEM });
    await selected(FROST_ITEM);
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Frost'));
    expect(text(one('ext-toolbar-subtitle'))).toBe(`Theme · Light and Dark · ${FROST_FILE}`);
  });

  it('ac24_a_nord_subtitle_says_dark_only_built_in', async () => {
    await openExtensions({ item: NORD_ITEM });
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Nord'));
    expect(text(one('ext-toolbar-subtitle'))).toBe('Theme · Dark only · Built-in');
  });

  it('ac24_b_use_theme_writes_color_theme_then_reads_in_use_disabled', async () => {
    await openExtensions({ item: FROST_ITEM });
    const use = await find('ext-use-theme');
    expect(text(use)).toBe('Use Theme');
    expect(isDisabled(use)).toBe(false);
    await fireEvent.click(use);
    await waitFor(() => expect(callsOf('settings_set')).toHaveLength(1));
    expect(writtenTheme()).toBe(FROST_ID);
    await waitFor(() => expect(text(one('ext-use-theme'))).toBe('In Use'));
    expect(isDisabled(one('ext-use-theme'))).toBe(true);
  });

  it('ac24_b_the_theme_in_use_reads_in_use_disabled', async () => {
    await openExtensions();
    await selected(`theme:${DEFAULT_ID}`);
    const use = await find('ext-use-theme');
    await waitFor(() => expect(text(use)).toBe('In Use'));
    expect(isDisabled(use)).toBe(true);
  });

  it('ac24_c_export_saves_with_the_suggested_file_name', async () => {
    await openExtensions({ item: FROST_ITEM });
    await fireEvent.click(await find('ext-export'));
    await dialogShown('save');
    expect(String(dialogOptions('save')?.defaultPath ?? '')).toMatch(/(^|\/)frost\.sendrook-theme\.json$/);
    await waitFor(() => expect(callsOf('theme_export')).toEqual([{ id: FROST_ID, path: `/out/${FROST_FILE}` }]));
  });

  it('ac24_c_cancelled_save_dialog_exports_nothing', async () => {
    backend.savePath = null;
    await openExtensions({ item: FROST_ITEM });
    await fireEvent.click(await find('ext-export'));
    await dialogShown('save');
    await settle(80);
    expect(callsOf('theme_export')).toEqual([]);
  });

  it('ac24_d_remove_only_for_theme_files', async () => {
    await openExtensions({ item: NORD_ITEM });
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Nord'));
    expect(one('ext-remove')).toBeNull();
    await fireEvent.click(await extRow(`theme:${DEFAULT_ID}`));
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Sendrook Default'));
    expect(one('ext-remove')).toBeNull();
    await fireEvent.click(await extRow(FROST_ITEM));
    await find('ext-remove');
  });

  it('ac24_d_remove_asks_then_calls_theme_remove', async () => {
    await openExtensions({ item: FROST_ITEM });
    await fireEvent.click(await find('ext-remove'));
    await confirmAlert(await alertOf('ext-remove-alert'));
    await waitFor(() => expect(callsOf('theme_remove')).toEqual([{ id: FROST_ID }]));
  });

  it('ac24_d_cancelled_remove_calls_nothing', async () => {
    await openExtensions({ item: FROST_ITEM });
    await fireEvent.click(await find('ext-remove'));
    await cancelAlert(await alertOf('ext-remove-alert'));
    await waitFor(() => expect(one('ext-remove-alert')).toBeNull());
    await settle(50);
    expect(callsOf('theme_remove')).toEqual([]);
  });
});

describe('AC-24 gallery', () => {
  it('ac24_e_gallery_is_a_radiogroup_of_swatches_checked_by_the_theme_in_use', async () => {
    resetBackend({ catalog: withFrost(FROST_ACTIVE) });
    await openExtensions();
    const gallery = await find('ext-gallery');
    expect(gallery.getAttribute('role')).toBe('radiogroup');
    await waitFor(() => expect(all('ext-swatch', gallery).map((s) => s.dataset.id)).toEqual([DEFAULT_ID, NORD_ID, FROST_ID]));
    for (const s of all('ext-swatch', gallery)) {
      expect(s.getAttribute('role'), s.dataset.id).toBe('radio');
      expect(s.getAttribute('aria-checked'), s.dataset.id).toBe(s.dataset.id === FROST_ID ? 'true' : 'false');
    }
  });

  it('ac24_e_import_theme_is_the_last_tile', async () => {
    await openExtensions();
    const gallery = await find('ext-gallery');
    const imp = await find('ext-import-theme');
    expect(gallery.contains(imp)).toBe(true);
    const swatches = all('ext-swatch', gallery);
    expect(swatches.length).toBeGreaterThan(0);
    for (const s of swatches) expect(s.compareDocumentPosition(imp) & Node.DOCUMENT_POSITION_FOLLOWING, s.dataset.id).toBeTruthy();
    expect(text(imp)).toContain('Import Theme…');
  });

  it('ac24_e_clicking_a_swatch_uses_that_theme', async () => {
    await openExtensions();
    await find('ext-gallery');
    await fireEvent.click(swatch(NORD_ID));
    await waitFor(() => expect(callsOf('settings_set')).toHaveLength(1));
    expect(writtenTheme()).toBe(NORD_ID);
    await waitFor(() => expect(swatch(NORD_ID).getAttribute('aria-checked')).toBe('true'));
  });

  it('ac24_f_import_theme_previews_with_translated_warnings_then_installs', async () => {
    resetBackend();
    backend.preview = preview({ warnings: [diagnostic('color_theme.low_contrast', { variant: 'light', pair: 'fg/bg', ratio: '1.3' })] });
    await openExtensions();
    await fireEvent.click(await find('ext-import-theme'));
    await dialogShown('open');
    expect(JSON.stringify(dialogOptions('open')?.filters ?? [])).toContain('sendrook-theme.json');
    await waitFor(() => expect(callsOf('theme_preview')).toEqual([{ path: `/in/${FROST_FILE}` }]));
    const sheet = await find('ext-preview-sheet');
    const warning = await find('ext-preview-warning', sheet);
    expect(text(warning)).toContain(codeText('en', 'color_theme.low_contrast', { variant: 'light', pair: 'fg/bg', ratio: '1.3' }));
    expect(one('ext-preview-replace')).toBeNull();
    await fireEvent.click(await find('ext-preview-install'));
    await waitFor(() => expect(callsOf('theme_install')).toEqual([{ path: `/in/${FROST_FILE}`, replace: false }]));
    await selected(FROST_ITEM);
  });

  it('ac24_f_install_from_file_takes_the_same_path', async () => {
    resetBackend();
    await openExtensions();
    await fireEvent.click(await find('ext-install'));
    const menu = await waitFor(() => {
      const m = menus.at(-1);
      if (!m) throw new Error('ext-install showed no native menu');
      return m;
    });
    await menuItem(menu, 'ext-install-files').action();
    await dialogShown('open');
    await waitFor(() => expect(callsOf('theme_preview')).toHaveLength(1));
    await find('ext-preview-sheet');
    expect(all('ext-preview-warning')).toEqual([]);
    await fireEvent.click(await find('ext-preview-install'));
    await waitFor(() => expect(callsOf('theme_install')).toEqual([{ path: `/in/${FROST_FILE}`, replace: false }]));
    await selected(FROST_ITEM);
  });

  it('ac24_f_a_preview_that_replaces_offers_replace', async () => {
    backend.preview = preview({ replaces: FROST_ID });
    await openExtensions();
    await fireEvent.click(await find('ext-import-theme'));
    await find('ext-preview-sheet');
    await fireEvent.click(await find('ext-preview-replace'));
    await waitFor(() => expect(callsOf('theme_install')).toEqual([{ path: `/in/${FROST_FILE}`, replace: true }]));
  });

  it('ac24_f_cancel_in_the_preview_installs_nothing', async () => {
    await openExtensions();
    await fireEvent.click(await find('ext-import-theme'));
    await find('ext-preview-sheet');
    await fireEvent.click(await find('ext-preview-cancel'));
    await waitFor(() => expect(one('ext-preview-sheet')).toBeNull());
    expect(callsOf('theme_install')).toEqual([]);
  });

  it('ac24_g_cancelled_open_dialog_previews_nothing', async () => {
    backend.openPath = null;
    await openExtensions();
    await fireEvent.click(await find('ext-import-theme'));
    await dialogShown('open');
    await settle(80);
    expect(callsOf('theme_preview')).toEqual([]);
    expect(one('ext-preview-sheet')).toBeNull();
  });

  it('ac24_g_preview_error_shows_a_translated_error_card_and_installs_nothing', async () => {
    await openExtensions({
      handlers: {
        theme_preview: () => {
          throw errorInfo('color_theme.syntax', { line: '1', column: '10' });
        },
      },
    });
    await fireEvent.click(await find('ext-import-theme'));
    const card = await waitFor(() => {
      const c = all('error-card').find((x) => x.dataset.code === 'color_theme.syntax');
      if (!c) throw new Error('no error card color_theme.syntax');
      return c;
    });
    expect(text(card)).toContain(codeText('en', 'color_theme.syntax', { line: '1', column: '10' }));
    await settle(50);
    expect(callsOf('theme_install')).toEqual([]);
  });

  it('ac24_g_catalog_warnings_show_translated_in_the_themes_view', async () => {
    resetBackend({ catalog: catalog(undefined, undefined, [diagnostic('color_theme.missing', { id: FROST_ID })]) });
    await openExtensions();
    const warnings = await find('ext-theme-warnings');
    expect(text(warnings)).toContain(codeText('en', 'color_theme.missing', { id: FROST_ID }));
    await shows(codeText('en', 'color_theme.missing', { id: FROST_ID }));
  });
});
