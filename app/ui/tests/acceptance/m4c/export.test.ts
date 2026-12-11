// AC-16 (export as Postman / OpenAPI 3 / HAR from the sidebar submenu and the Docs Export
// menu: save dialog, `collection_export`, notice, cancel and error) and AC-17.c (export and
// sidebar strings). The native submenu drawn by the OS is checked by hand (AC-16.h).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  callCount,
  contextMenu,
  errorInfo,
  lastCall,
  localeSources,
  menus,
  openMenu,
  row,
  tr,
  type Json,
  type RecordedMenu,
} from '../harness';
import { hasKey } from '../m2/helpers';
import { errorCard, load, statusMessage } from '../m4r/helpers';
import { entry, find, runEntry, settle, text } from './helpers';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn(), ask: vi.fn(), message: vi.fn(), confirm: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const native = vi.hoisted(() => ({
  menuNew: vi.fn(),
  submenuNew: vi.fn(),
}));
vi.mock('@tauri-apps/api/menu', () => {
  const handle = () => ({ popup: vi.fn(async () => {}), close: vi.fn(async () => {}) });
  return {
    Menu: { new: native.menuNew.mockImplementation(async () => handle()) },
    Submenu: { new: native.submenuNew.mockImplementation(async () => handle()) },
    CheckMenuItem: { new: vi.fn(async () => handle()) },
    MenuItem: { new: vi.fn(async () => handle()) },
    PredefinedMenuItem: { new: vi.fn(async () => handle()) },
  };
});

const MASKED = { code: 'export.credential_masked', message: 'm', args: { location: 'Users / List users' } };
const FORMATS = ['postman', 'openapi3', 'har'];

beforeEach(() => {
  for (const f of Object.values(dialog)) f.mockReset();
});

async function bootExport(warnings: Json[] = []) {
  return bootWorkspace({
    handlers: {
      collection_export: (a: Json) => ({ path: arg(a, 'path'), bytes: 42, warnings }),
    },
  });
}

async function rowMenu(id: string): Promise<RecordedMenu> {
  return (await openMenu(await row(id))).menu;
}

function topIds(menu: RecordedMenu): string[] {
  return (menu.items as Json[]).filter((e) => 'id' in e).map((e) => e.id);
}

async function exportFromSidebar(id: string, format: string): Promise<void> {
  await runEntry(await rowMenu(id), `ctx-export-${format}`);
}

describe('AC-16 export menus', () => {
  it('ac16_a collection and folder rows have an Export as submenu with three formats; requests none', async () => {
    for (const id of [ID.users, ID.auth]) {
      await bootExport();
      const menu = await rowMenu(id);
      expect(topIds(menu)).toContain('ctx-export');
      expect(topIds(menu)).not.toContain('ctx-export-postman');
      const sub = entry(menu, 'ctx-export');
      expect(sub.items.map((e: Json) => e.id)).toEqual(['ctx-export-postman', 'ctx-export-openapi3', 'ctx-export-har']);
      expect(sub.label).toBe(tr('en', 'sidebar-export'));
    }
    await bootExport();
    const req = await rowMenu(ID.list);
    expect(topIds(req)).not.toContain('ctx-export');
  });

  it('ac16_b HAR on Users: save users.har with the HAR filter, then one collection_export', async () => {
    await bootExport();
    dialog.save.mockResolvedValue('/out/users.har');
    await exportFromSidebar(ID.users, 'har');
    await waitFor(() => expect(callCount('collection_export')).toBe(1));
    expect(dialog.save.mock.calls[0][0]).toEqual({ defaultPath: 'users.har', filters: [{ name: 'HAR', extensions: ['har'] }] });
    const call = lastCall('collection_export');
    expect(arg(call, 'id')).toBe(ID.users);
    expect(arg(call, 'format')).toBe('har');
    expect(arg(call, 'path')).toBe('/out/users.har');
    await settle(50);
    expect(callCount('collection_export')).toBe(1);
  });

  it('ac16_c OpenAPI 3 and Postman use their suffix, filter and format', async () => {
    const cases: [string, string, string][] = [
      ['openapi3', 'users.openapi.yaml', 'yaml'],
      ['postman', 'users.postman_collection.json', 'json'],
    ];
    for (const [format, defaultPath, ext] of cases) {
      await bootExport();
      dialog.save.mockReset();
      dialog.save.mockResolvedValue(`/out/${defaultPath}`);
      await exportFromSidebar(ID.users, format);
      await waitFor(() => expect(callCount('collection_export')).toBe(1));
      const options = dialog.save.mock.calls[0][0] as Json;
      expect(options.defaultPath).toBe(defaultPath);
      expect(options.filters).toEqual([{ name: tr('en', `export-format-${format}`), extensions: [ext] }]);
      expect(arg(lastCall('collection_export'), 'format')).toBe(format);
    }
  });

  it('ac16_d Docs Export opens the same three formats for the collection on display', async () => {
    await bootExport();
    await contextMenu(await row(ID.users), 'ctx-collection-docs');
    await find('docs-view');
    const before = menus.length;
    await fireEvent.click(await find('docs-export'));
    const menu = await waitFor(() => {
      if (menus.length === before) throw new Error('docs-export opened no menu');
      return menus[menus.length - 1];
    });
    expect(topIds(menu)).toEqual(['docs-export-postman', 'docs-export-openapi3', 'docs-export-har']);
    dialog.save.mockResolvedValue('/out/users.openapi.yaml');
    await runEntry(menu, 'docs-export-openapi3');
    await waitFor(() => expect(callCount('collection_export')).toBe(1));
    expect((dialog.save.mock.calls[0][0] as Json).defaultPath).toBe('users.openapi.yaml');
    expect(arg(lastCall('collection_export'), 'id')).toBe(ID.users);
    expect(arg(lastCall('collection_export'), 'format')).toBe('openapi3');
  });

  it('ac16_e notice names the format; warnings open the list', async () => {
    await bootExport();
    dialog.save.mockResolvedValue('/out/users.har');
    await exportFromSidebar(ID.users, 'har');
    const done = tr('en', 'export-done', { format: tr('en', 'export-format-har'), warnings: 0 });
    await waitFor(async () => expect(text(await statusMessage())).toContain(done));

    await bootExport([MASKED]);
    dialog.save.mockResolvedValue('/out/users.openapi.yaml');
    await exportFromSidebar(ID.users, 'openapi3');
    const msg = await statusMessage();
    await waitFor(() => expect(text(msg)).toContain(tr('en', 'export-done', { format: tr('en', 'export-format-openapi3'), warnings: 1 })));
    const button = Array.from(msg.querySelectorAll<HTMLElement>('button')).find((b) => /warning/i.test(text(b)));
    expect(button, 'a warnings button').toBeTruthy();
    await fireEvent.click(button!);
    await settle();
    expect(text(document.body)).toContain('Users / List users');
  });

  it('ac16_f cancelled save exports nothing and says nothing; export.write shows an error card', async () => {
    await bootExport();
    dialog.save.mockResolvedValue(null);
    await exportFromSidebar(ID.users, 'har');
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await settle(80);
    expect(callCount('collection_export')).toBe(0);
    expect(document.querySelector('[data-testid="status-message"]')).toBeNull();

    await bootWorkspace({
      handlers: {
        collection_export: () => {
          throw errorInfo('export.write', { path: '/out/users.har' });
        },
      },
    });
    dialog.save.mockResolvedValue('/out/users.har');
    await exportFromSidebar(ID.users, 'har');
    await errorCard('export.write');
  });

  it('ac16_g the menu backend receives the submenu tree; the Tauri backend builds a Submenu', async () => {
    await bootExport();
    const sub = entry(await rowMenu(ID.users), 'ctx-export');
    expect(typeof sub.label).toBe('string');
    expect(Array.isArray(sub.items)).toBe(true);
    expect('action' in sub).toBe(false);

    const mod = await load<{ setMenuBackend: (b: null) => void; showContextMenu: (items: Json[], at: { x: number; y: number }) => Promise<void> }>(
      'lib/native-menu.ts',
    );
    mod.setMenuBackend(null);
    native.submenuNew.mockClear();
    await mod.showContextMenu([{ id: 'ctx-export', label: 'Export as', items: FORMATS.map((f) => ({ id: `ctx-export-${f}`, label: f, action: () => {} })) }], {
      x: 1,
      y: 2,
    });
    expect(native.submenuNew).toHaveBeenCalledTimes(1);
    const opts = native.submenuNew.mock.calls[0][0] as Json;
    expect(opts.text).toBe('Export as');
    expect(JSON.stringify(opts.items)).toContain('ctx-export-har');
    expect(native.menuNew).toHaveBeenCalled();
  });
});

describe('AC-17.c export and sidebar strings', () => {
  it('ac17_c new export and sidebar keys exist in en and vi; the old ones are gone', () => {
    const added = ['export-done', 'export-format-postman', 'export-format-openapi3', 'export-format-har', 'sidebar-export'];
    for (const key of added) {
      expect(hasKey('en', key), `en ${key}`).toBe(true);
      expect(hasKey('vi', key), `vi ${key}`).toBe(true);
    }
    for (const key of ['export-postman-done', 'sidebar-export-postman']) {
      expect(hasKey('en', key), `en ${key}`).toBe(false);
      expect(hasKey('vi', key), `vi ${key}`).toBe(false);
    }
    for (const [path, src] of Object.entries(localeSources())) {
      if (/\/(export|sidebar)\.ftl$/.test(path)) expect(src.includes('—'), path).toBe(false);
    }
    expect(tr('en', 'export-format-har')).toBe('HAR');
  });
});
