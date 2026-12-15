// Installing from the Extensions window. "Install from File…" opens a native menu with Files… (an open
// dialog for `.wasm` and `.sendrook-theme.json`) and Folder… (a folder dialog). A `.wasm` or a folder is
// previewed, then installed and selected; one that replaces an installed plugin asks first, saying when
// the new version asks for more permissions. A theme file takes the M11A theme preview. A cancelled dialog
// calls nothing, and a preview error shows its translated code and installs nothing.
//
// | Clause  | Tests |
// | AC-33.a | ac33_a_* |
// | AC-33.b | ac33_b_* |
// | AC-33.c | ac33_c_* |
// | AC-33.d | ac33_d_* |
// | AC-33.e | ac33_e_* (also the M11A Install from File path through the native menu, AC-31.h) |
// | AC-33.f | ac33_f_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  CONST_MANIFEST,
  alertOf,
  callsOf,
  cancelAlert,
  closeWindow,
  codeText,
  cognito,
  confirmAlert,
  dialogOptions,
  errorCard,
  errorInfo,
  faker,
  find,
  install,
  installMenu,
  menuItems,
  one,
  openPlugins,
  pluginCatalog,
  pluginInfo,
  pluginPreview,
  pluginWrites,
  plugins,
  resetPlugins,
  selected,
  settle,
  text,
  thunder,
  tr,
  type Json,
} from './helpers';

beforeEach(() => resetPlugins());
afterEach(closeWindow);

const CONST_ITEM = 'plugin:auth-const';

/** The Const Auth 1.1.0 preview replacing the installed 1.0.0. */
function replacing(widens: boolean): void {
  resetPlugins({
    catalog: pluginCatalog([pluginInfo(CONST_MANIFEST, 'enabled'), cognito(), faker(), thunder()]),
    preview: pluginPreview({ ...CONST_MANIFEST, version: '1.1.0' }, { replaces: { id: 'auth-const', version: '1.0.0', widens } }),
  });
}

describe('AC-33.a Install menu', () => {
  it('ac33_a_install_shows_files_and_folder', async () => {
    await openPlugins();
    const menu = await installMenu();
    const items = menuItems(menu);
    expect(items.map((i) => i.id)).toEqual(['ext-install-files', 'ext-install-folder']);
    expect(items.map((i) => (i as Json).label)).toEqual([tr('en', 'extensions-install-files'), tr('en', 'extensions-install-folder')]);
    expect(tr('en', 'extensions-install-files')).toBe('Files…');
    expect(tr('en', 'extensions-install-folder')).toBe('Folder…');
  });
});

describe('AC-33.b Files…', () => {
  it('ac33_b_files_dialog_filters_wasm_and_theme_files', async () => {
    await openPlugins();
    await install('ext-install-files', null);
    await waitFor(() => expect(callsOf('plugin:dialog|open').length).toBeGreaterThan(0));
    const opts = dialogOptions('open') ?? {};
    expect(opts.directory ?? false).toBe(false);
    const exts = ((opts.filters ?? []) as Json[]).flatMap((f) => f.extensions ?? []);
    expect(exts).toEqual(expect.arrayContaining(['wasm', 'sendrook-theme.json']));
  });

  it('ac33_b_wasm_previews_installs_and_selects', async () => {
    await openPlugins();
    await install('ext-install-files', '/p/a.wasm');
    await waitFor(() => expect(callsOf('plugin_preview')).toEqual([{ path: '/p/a.wasm' }]));
    await waitFor(() => expect(callsOf('plugin_install')).toEqual([{ path: '/p/a.wasm', replace: false }]));
    await selected(CONST_ITEM);
    expect(one('ext-plugin-replace-alert')).toBeNull();
    expect(callsOf('theme_preview')).toEqual([]);
  });
});

describe('AC-33.c replacing', () => {
  it('ac33_c_replace_alert_names_both_versions_and_wider_permissions', async () => {
    replacing(true);
    await openPlugins();
    await install('ext-install-files', '/p/a.wasm');
    const alert = await alertOf('ext-plugin-replace-alert');
    expect(text(alert)).toContain(tr('en', 'extensions-plugin-replace-title', { name: 'Const Auth', old: '1.0.0', new: '1.1.0' }));
    expect(text(alert)).toContain('asks for more permissions');
    expect(callsOf('plugin_install')).toEqual([]);
    await confirmAlert(alert);
    await waitFor(() => expect(callsOf('plugin_install')).toEqual([{ path: '/p/a.wasm', replace: true }]));
  });

  it('ac33_c_same_permissions_say_they_stay_approved', async () => {
    replacing(false);
    await openPlugins();
    await install('ext-install-files', '/p/a.wasm');
    const alert = await alertOf('ext-plugin-replace-alert');
    expect(text(alert)).not.toContain('asks for more permissions');
    expect(text(alert)).toContain('Its permissions stay approved.');
  });

  it('ac33_c_cancelled_replace_installs_nothing', async () => {
    replacing(true);
    await openPlugins();
    await install('ext-install-files', '/p/a.wasm');
    await cancelAlert(await alertOf('ext-plugin-replace-alert'));
    await settle(80);
    expect(callsOf('plugin_install')).toEqual([]);
  });
});

describe('AC-33.d Folder…', () => {
  it('ac33_d_folder_dialog_then_preview_of_the_folder', async () => {
    await openPlugins();
    await install('ext-install-folder', '/p/const-auth');
    await waitFor(() => expect(callsOf('plugin:dialog|open').length).toBeGreaterThan(0));
    expect(dialogOptions('open')?.directory).toBe(true);
    await waitFor(() => expect(callsOf('plugin_preview')).toEqual([{ path: '/p/const-auth' }]));
  });
});

describe('AC-33.e theme files', () => {
  it('ac33_e_theme_file_takes_the_theme_preview', async () => {
    await openPlugins();
    await install('ext-install-files', '/p/x.sendrook-theme.json');
    await waitFor(() => expect(callsOf('theme_preview')).toEqual([{ path: '/p/x.sendrook-theme.json' }]));
    await find('ext-preview-sheet');
    expect(callsOf('plugin_preview')).toEqual([]);
  });
});

describe('AC-33.f errors', () => {
  it('ac33_f_cancelled_dialog_calls_nothing', async () => {
    await openPlugins();
    await install('ext-install-files', null);
    await waitFor(() => expect(callsOf('plugin:dialog|open').length).toBeGreaterThan(0));
    await settle(80);
    expect(callsOf('plugin_preview')).toEqual([]);
    expect(callsOf('theme_preview')).toEqual([]);
    expect(pluginWrites()).toEqual({});
  });

  it('ac33_f_preview_error_shows_its_translated_code_and_installs_nothing', async () => {
    resetPlugins();
    plugins.preview = () => {
      throw errorInfo('plugin.import_unknown', { import: 'wasi_snapshot_preview1.fd_write' });
    };
    await openPlugins();
    await install('ext-install-files', '/p/wasi.wasm');
    const card = await errorCard('plugin.import_unknown');
    expect(text(card)).toContain(codeText('en', 'plugin.import_unknown', { import: 'wasi_snapshot_preview1.fd_write' }));
    await settle(50);
    expect(callsOf('plugin_install')).toEqual([]);
  });
});
