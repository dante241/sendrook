// Plugins in the Extensions window. The Plugins section sits above Themes with one row per plugin in
// catalog order and a badge for new and off plugins. A selected plugin shows its name and "Plugin · WASM ·
// version · file" in the toolbar, an enable Switch and Remove, its description as written, the Provides /
// Limits / Source card, and the theme gallery last. Remove asks first. `plugins://changed` updates the
// list and moves the selection off a plugin that is gone. With no plugins there is no Plugins section.
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_* |
// | AC-31.b | ac31_b_* |
// | AC-31.c | ac31_c_* |
// | AC-31.d | ac31_d_* |
// | AC-31.e | ac31_e_* |
// | AC-31.f | ac31_f_* |
// | AC-31.g | ac31_g_* |
// | AC-31.h | pin edit of `m11a/themes.test.ts` `ac24_f`/`ac24_g` (outside this folder, owned by the UI task); the Install menu path is covered here by ac33_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  COGNITO,
  COGNITO_DESCRIPTION,
  COGNITO_ITEM,
  EMPTY_CATALOG,
  FAKER_ITEM,
  FIRST_THEME_ITEM,
  THUNDER_ITEM,
  alertOf,
  before,
  callsOf,
  cancelAlert,
  choose,
  closeWindow,
  codeText,
  cognito,
  confirmAlert,
  diagnostic,
  extRow,
  faker,
  find,
  one,
  openPlugins,
  pluginCatalog,
  pluginRows,
  pluginsChanged,
  resetPlugins,
  selected,
  settle,
  switchOf,
  text,
  thunder,
  tr,
} from './helpers';

beforeEach(() => resetPlugins());
afterEach(closeWindow);

const badgeOf = (row: HTMLElement): HTMLElement | null => one('ext-badge', row);

describe('AC-31.a Plugins section', () => {
  it('ac31_a_plugins_section_is_above_themes', async () => {
    await openPlugins();
    const plugins = await find('ext-section-plugins');
    const themes = await find('ext-section-themes');
    expect(before(plugins, themes), 'ext-section-plugins comes before ext-section-themes').toBe(true);
    expect(text(plugins)).toContain(tr('en', 'extensions-section-plugins'));
  });

  it('ac31_a_three_plugin_rows_in_catalog_order', async () => {
    await openPlugins();
    await extRow(COGNITO_ITEM);
    expect(pluginRows().map((r) => r.dataset.item)).toEqual([COGNITO_ITEM, FAKER_ITEM, THUNDER_ITEM]);
    const section = (await find('ext-section-plugins')) as HTMLElement;
    for (const r of pluginRows()) expect(section.contains(r), `${r.dataset.item} inside ext-section-plugins`).toBe(true);
    expect(text(await extRow(COGNITO_ITEM))).toContain('Cognito Auth');
    expect(text(await extRow(FAKER_ITEM))).toContain('Faker Functions');
    expect(text(await extRow(THUNDER_ITEM))).toContain('Thunder Importer');
  });

  it('ac31_a_badges_new_none_off', async () => {
    await openPlugins();
    expect(text(badgeOf(await extRow(COGNITO_ITEM)))).toBe(tr('en', 'extensions-badge-new'));
    expect(tr('en', 'extensions-badge-new')).toBe('new');
    expect(badgeOf(await extRow(FAKER_ITEM))).toBeNull();
    expect(text(badgeOf(await extRow(THUNDER_ITEM)))).toBe('off');
  });
});

describe('AC-31.b toolbar', () => {
  it('ac31_b_cognito_title_subtitle_and_switch', async () => {
    await openPlugins();
    await choose(COGNITO_ITEM);
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Cognito Auth'));
    expect(text(one('ext-toolbar-subtitle'))).toBe('Plugin · WASM · 1.2.0 · cognito-auth.wasm');
    const sw = switchOf(await find('ext-plugin-switch'));
    expect(sw.getAttribute('aria-checked')).toBe('false');
    expect(sw.getAttribute('aria-label')).toBe('Cognito Auth');
    await find('ext-plugin-remove');
  });

  it('ac31_b_subtitle_in_vi_uses_the_translation', async () => {
    await openPlugins({ lang: 'vi', item: COGNITO_ITEM });
    await selected(COGNITO_ITEM);
    await waitFor(() => expect(text(one('ext-toolbar-subtitle'))).toBe(tr('vi', 'extensions-plugin-subtitle', { version: '1.2.0', file: 'cognito-auth.wasm' })));
  });
});

describe('AC-31.c detail', () => {
  it('ac31_c_description_is_the_manifest_text', async () => {
    await openPlugins({ lang: 'vi', item: COGNITO_ITEM });
    expect(text(await find('ext-plugin-description'))).toBe(COGNITO_DESCRIPTION);
  });

  it('ac31_c_info_card_provides_limits_source', async () => {
    await openPlugins({ item: COGNITO_ITEM });
    const info = await find('ext-plugin-info');
    const provides = await find('ext-plugin-provides', info);
    expect(text(provides)).toContain('Auth type “Amazon Cognito”');
    expect(text(await find('ext-plugin-limits', info))).toContain('5 s per call · 64 MB memory');
    expect(text(await find('ext-plugin-source', info))).toContain('~/Downloads/cognito-auth.wasm');
  });

  it('ac31_c_gallery_is_last_after_the_info_card', async () => {
    await openPlugins({ item: COGNITO_ITEM });
    const info = await find('ext-plugin-info');
    const gallery = await find('ext-gallery');
    expect(before(info, gallery), 'ext-gallery after ext-plugin-info').toBe(true);
    expect(before(await find('ext-plugin-description'), info)).toBe(true);
  });
});

describe('AC-31.d enabled plugin', () => {
  it('ac31_d_faker_switch_on_and_two_functions_sorted', async () => {
    await openPlugins();
    await choose(FAKER_ITEM);
    await waitFor(() => expect(switchOf(one('ext-plugin-switch')!).getAttribute('aria-checked')).toBe('true'));
    const provides = text(await find('ext-plugin-provides'));
    const email = provides.indexOf('Template function faker.email');
    const name = provides.indexOf('Template function faker.name');
    expect(email, 'faker.email listed').toBeGreaterThanOrEqual(0);
    expect(name, 'faker.name listed after faker.email').toBeGreaterThan(email);
  });

  it('ac31_d_switch_off_calls_plugin_set_enabled', async () => {
    await openPlugins({ item: FAKER_ITEM });
    await selected(FAKER_ITEM);
    await fireEvent.click(switchOf(await find('ext-plugin-switch')));
    await waitFor(() => expect(callsOf('plugin_set_enabled')).toEqual([{ id: 'faker', enabled: false }]));
  });
});

describe('AC-31.e Remove', () => {
  it('ac31_e_remove_asks_then_calls_plugin_remove', async () => {
    await openPlugins({ item: COGNITO_ITEM });
    await fireEvent.click(await find('ext-plugin-remove'));
    const alert = await alertOf('ext-plugin-remove-alert');
    expect(text(alert)).toContain(tr('en', 'extensions-plugin-remove-title', { name: 'Cognito Auth' }));
    await confirmAlert(alert);
    await waitFor(() => expect(callsOf('plugin_remove')).toEqual([{ id: COGNITO }]));
  });

  it('ac31_e_cancelled_remove_calls_nothing', async () => {
    await openPlugins({ item: COGNITO_ITEM });
    await fireEvent.click(await find('ext-plugin-remove'));
    await cancelAlert(await alertOf('ext-plugin-remove-alert'));
    await settle(80);
    expect(callsOf('plugin_remove')).toEqual([]);
    expect(one('ext-plugin-remove-alert')).toBeNull();
  });
});

describe('AC-31.f catalog changes', () => {
  it('ac31_f_plugins_changed_drops_a_row', async () => {
    await openPlugins();
    await extRow(THUNDER_ITEM);
    await pluginsChanged(pluginCatalog([cognito(), faker()]));
    await waitFor(() => expect(pluginRows().map((r) => r.dataset.item)).toEqual([COGNITO_ITEM, FAKER_ITEM]));
  });

  it('ac31_f_removed_selection_moves_to_the_first_plugin_left', async () => {
    await openPlugins({ item: FAKER_ITEM });
    await selected(FAKER_ITEM);
    await pluginsChanged(pluginCatalog([cognito(), thunder()]));
    await selected(COGNITO_ITEM);
  });

  it('ac31_f_no_plugin_left_selects_the_first_theme', async () => {
    await openPlugins({ item: COGNITO_ITEM });
    await selected(COGNITO_ITEM);
    await pluginsChanged(EMPTY_CATALOG);
    await selected(FIRST_THEME_ITEM);
    await waitFor(() => expect(one('ext-section-plugins')).toBeNull());
  });

  it('ac31_f_item_query_selects_faker', async () => {
    await openPlugins({ item: FAKER_ITEM });
    await selected(FAKER_ITEM);
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Faker Functions'));
  });

  it('ac31_f_catalog_warning_shows_translated', async () => {
    resetPlugins({ catalog: pluginCatalog([cognito(), faker(), thunder()], [diagnostic('plugin.changed', { plugin: COGNITO })]) });
    await openPlugins({ item: COGNITO_ITEM });
    const warnings = await find('ext-plugin-warnings');
    expect(text(warnings)).toContain(codeText('en', 'plugin.changed', { plugin: COGNITO }));
  });
});

describe('AC-31.g no plugins', () => {
  it('ac31_g_empty_catalog_has_no_plugins_section_and_selects_the_first_theme', async () => {
    resetPlugins({ catalog: EMPTY_CATALOG });
    await openPlugins();
    await find('ext-section-themes');
    await settle(50);
    expect(one('ext-section-plugins')).toBeNull();
    expect(pluginRows()).toEqual([]);
    await selected(FIRST_THEME_ITEM);
  });
});
