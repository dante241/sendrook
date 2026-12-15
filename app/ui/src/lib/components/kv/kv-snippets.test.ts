// The header snippet entries of a key-value table: only a table given `oninsertsnippet` has them, Save
// sends the rows that are on, Insert lists the snippets that have headers, and right-clicking a text
// field keeps the webview's own menu.
import { cleanup, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { KeyValue_Serialize, TemplateInfo_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { askTemplateName, loadTemplates, resetTemplates, templateAsk } from '../../stores/templates';
import KvTable from './KvTable.svelte';

const ROWS: KeyValue_Serialize[] = [
  { key: 'Accept', value: 'application/json', enabled: true },
  { key: 'X-Off', value: '1', enabled: false },
  { key: 'X-Trace', value: '{{trace}}' },
];

function snippet(name: string, headers: number, has_body = false): TemplateInfo_Serialize {
  return { path: `templates/${name}.snippet.yaml`, name, kind: 'snippet', method: null, url: null, request_kind: null, headers, has_body, description: null };
}

let menus: MenuEntry[][];

async function withSnippets(...items: TemplateInfo_Serialize[]) {
  mockCommands({ template_list: () => ({ workspace: 'Shop', items, warnings: [] }) });
  await loadTemplates();
}

function mount(oninsertsnippet?: (path: string) => void) {
  return render(KvTable, { props: { rows: ROWS, label: 'Headers', onchange: () => {}, oninsertsnippet } });
}

async function rightClick(el: Element): Promise<MenuEntry[] | null> {
  const before = menus.length;
  el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
  await new Promise((r) => setTimeout(r, 0));
  return menus.length > before ? menus[menus.length - 1] : null;
}

const ids = (items: MenuEntry[]) => items.flatMap((e) => ('id' in e ? [e.id] : []));
const entry = (items: MenuEntry[], id: string) => items.find((e) => 'id' in e && e.id === id) as Extract<MenuEntry, { id: string }>;
const row = (key: string) => document.querySelector(`[data-testid="kv-row"][data-key="${key}"]`)!;

beforeEach(() => {
  setLang('en');
  menus = [];
  setMenuBackend(async (items) => void menus.push(items));
  resetTemplates();
  askTemplateName(null);
});
afterEach(() => {
  cleanup();
  setMenuBackend(null);
  resetTemplates();
  askTemplateName(null);
});

describe('header snippet entries', () => {
  it('a table without oninsertsnippet has none, and its empty area opens nothing', async () => {
    await withSnippets(snippet('Tenant headers', 2));
    const { container } = mount();
    expect(ids((await rightClick(row('Accept')))!)).not.toContain('kv-insert-snippet');
    expect(await rightClick(container.querySelector('[data-testid="kv-table"]')!)).toBeNull();
  });

  it('Save asks for a name with the rows that are on, their descriptions kept', async () => {
    await withSnippets();
    render(KvTable, {
      props: {
        rows: [{ key: 'A', value: '1', description: 'why' }, ...ROWS],
        label: 'Headers',
        onchange: () => {},
        oninsertsnippet: () => {},
      },
    });
    const items = (await rightClick(row('A')))!;
    const save = entry(items, 'kv-save-snippet') as Extract<MenuEntry, { action: unknown }>;
    await save.action();
    expect(get(templateAsk)).toEqual({
      kind: 'snippet',
      body: null,
      headers: [
        { key: 'A', value: '1', enabled: true, description: 'why' },
        { key: 'Accept', value: 'application/json', enabled: true },
        { key: 'X-Trace', value: '{{trace}}', enabled: true },
      ],
    });
  });

  it('Save is off when every row is off', async () => {
    await withSnippets();
    render(KvTable, { props: { rows: [{ key: 'X', value: '1', enabled: false }], label: 'Headers', onchange: () => {}, oninsertsnippet: () => {} } });
    expect(entry((await rightClick(row('X')))!, 'kv-save-snippet').enabled).toBe(false);
  });

  it('Insert lists only snippets with headers and hands the chosen path over', async () => {
    await withSnippets(snippet('JSON body', 0, true), snippet('Tenant headers', 2), snippet('Auth headers', 1));
    const insert = vi.fn();
    mount(insert);
    const sub = entry((await rightClick(row('X-Trace')))!, 'kv-insert-snippet') as Extract<MenuEntry, { items: MenuEntry[] }>;
    expect(sub.items.map((e) => ('label' in e ? e.label : ''))).toEqual(['Tenant headers', 'Auth headers']);
    await (sub.items[1] as Extract<MenuEntry, { action: unknown }>).action();
    expect(insert).toHaveBeenCalledWith('templates/Auth headers.snippet.yaml');
  });

  it('right-clicking a text field keeps the webview menu', async () => {
    await withSnippets(snippet('Tenant headers', 2));
    const { container } = mount(() => {});
    const input = container.querySelector('input.cell')!;
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    input.dispatchEvent(event);
    await waitFor(() => expect(event.defaultPrevented).toBe(false));
    expect(menus).toHaveLength(0);
  });
});
