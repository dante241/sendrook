// Export from the sidebar, the export-done message and the export strings, through the whole app.
// Clauses: AC-16.a (`ctx-export` submenu "Export as" with exactly `ctx-export-postman`,
// `ctx-export-openapi3`, `ctx-export-har` on collection/folder rows; no top-level `ctx-export-postman`;
// none on request rows), AC-16.b (HAR from `Users`), AC-16.e (with warnings the message stays and its
// button opens the warning list), AC-17.c (new `export.ftl`/`sidebar.ftl` keys in en + vi without `—`;
// `export-postman-done`, `sidebar-export-postman` gone; `sidebar-export` labels the submenu).
import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  menuIds,
  one,
  openMenu,
  row,
  type Json,
  type RecordedMenu,
} from '../../../../tests/acceptance/harness';
import { executeCommand } from '../../commands';
import { setLang, t } from '../../i18n';
import { STATUS_MS, notify } from '../../stores/notify';

const picker = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: picker.open,
  save: picker.save,
}));

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const WARNING = {
  code: 'export.field_dropped',
  args: { location: 'Users / Login', format: 'har' },
  message: 'dropped',
};
const CHILDREN = ['ctx-export-postman', 'ctx-export-openapi3', 'ctx-export-har'];

type Entry = {
  id: string;
  label: string;
  items?: Entry[];
  action?: () => unknown;
};

async function boot(warnings: unknown[] = []) {
  await bootWorkspace({
    handlers: {
      collection_export: (a: Json) => ({ path: a.path, bytes: 64, warnings }),
    },
  });
  await executeCommand('expand-all');
}

async function menuOf(rowId: string): Promise<RecordedMenu> {
  return (await openMenu(await row(rowId))).menu;
}

function exportSubmenu(menu: RecordedMenu): Entry {
  const sub = (menu.items as unknown as Entry[]).find((i) => i.id === 'ctx-export');
  if (!sub) throw new Error(`no ctx-export in ${menuIds(menu).join(', ')}`);
  return sub;
}

async function exportAs(rowId: string, id: string) {
  const child = exportSubmenu(await menuOf(rowId)).items?.find((i) => i.id === id);
  if (!child?.action) throw new Error(`no ${id} under ctx-export`);
  await child.action();
}

beforeEach(() => {
  setLang('en');
  picker.save.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
  notify.clear();
});

describe('AC-16.a Export as submenu', () => {
  for (const [kind, id] of [
    ['collection', ID.users],
    ['folder', ID.auth],
  ] as const) {
    it(`a ${kind} row has ctx-export with the three formats and no top-level ctx-export-postman`, async () => {
      await boot();
      const menu = await menuOf(id);
      expect(menuIds(menu)).toContain('ctx-export');
      expect(menuIds(menu)).not.toContain('ctx-export-postman');
      const sub = exportSubmenu(menu);
      expect(sub.label).toBe('Export as');
      expect(sub.items?.map((i) => i.id)).toEqual(CHILDREN);
    });
  }

  it('a request row has no ctx-export', async () => {
    await boot();
    expect(menuIds(await menuOf(ID.list))).not.toContain('ctx-export');
  });
});

describe('AC-16.b HAR from the sidebar', () => {
  it('ctx-export-har on Users saves users.har with the HAR filter, then exports once', async () => {
    picker.save.mockResolvedValue('/tmp/out/users.har');
    await boot();
    await exportAs(ID.users, 'ctx-export-har');
    await waitFor(() => expect(calls('collection_export')).toHaveLength(1));
    expect(picker.save).toHaveBeenCalledWith({
      defaultPath: 'users.har',
      filters: [{ name: 'HAR', extensions: ['har'] }],
    });
    expect(calls('collection_export')).toEqual([{ id: ID.users, format: 'har', path: '/tmp/out/users.har' }]);
  });
});

describe('AC-16.e export-done with warnings', () => {
  it('the message stays on screen and its warnings button opens the list', async () => {
    picker.save.mockResolvedValue('/tmp/out/users.har');
    await boot([WARNING, WARNING]);
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout'],
      shouldAdvanceTime: true,
    });
    await exportAs(ID.users, 'ctx-export-har');
    await waitFor(() => expect(get(notify.current)?.key).toBe('export-done'));
    vi.advanceTimersByTime(STATUS_MS * 2);
    vi.useRealTimers();
    const message = await waitFor(() => {
      const el = one('status-message');
      if (!el) throw new Error('status-message is gone');
      return el;
    });
    expect(message.textContent).toContain(t('export-format-har'));
    const button = one('status-message-warnings', message);
    expect(button).not.toBeNull();
    await fireEvent.click(button!);
    await waitFor(() => expect(one('warnings-sheet')).not.toBeNull());
  });
});

describe('AC-17.c export and sidebar strings', () => {
  /** `id = value` messages of `file` in `language` (first line of the value). */
  function messages(language: string, file: string): Map<string, string> {
    const text = Object.entries(sources).find(([p]) => p.endsWith(`/${language}/${file}`))?.[1] ?? '';
    const out = new Map<string, string>();
    const lines = text.split('\n');
    lines.forEach((line, i) => {
      const m = /^([a-z][\w-]*)\s*=\s*(.*)$/.exec(line);
      if (!m) return;
      const body = [m[2]];
      for (let j = i + 1; j < lines.length && /^\s/.test(lines[j]); j++) body.push(lines[j]);
      out.set(m[1], body.join('\n'));
    });
    return out;
  }

  const NEW: Array<[string, string]> = [
    ['export.ftl', 'export-done'],
    ['export.ftl', 'export-format-postman'],
    ['export.ftl', 'export-format-openapi3'],
    ['export.ftl', 'export-format-har'],
    ['sidebar.ftl', 'sidebar-export'],
  ];

  for (const language of ['en', 'vi']) {
    it(`${language}: the new keys exist without an em dash`, () => {
      for (const [file, key] of NEW) {
        const value = messages(language, file).get(key);
        expect(value, `${language}/${file} ${key}`).toBeTruthy();
        expect(value, `${language}/${file} ${key}`).not.toContain('—');
      }
    });

    it(`${language}: export-postman-done and sidebar-export-postman are gone`, () => {
      expect(messages(language, 'export.ftl').has('export-postman-done')).toBe(false);
      expect(messages(language, 'sidebar.ftl').has('sidebar-export-postman')).toBe(false);
    });
  }

  it('export-done names the format and the warning count', () => {
    const text = t('export-done', { format: 'OpenAPI 3', warnings: 2 });
    expect(text).toContain('OpenAPI 3');
    expect(text).toContain('2');
  });
});
