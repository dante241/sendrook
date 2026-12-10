// Headers as one table with a From column (AC-19.a), header name suggestions as a `Menu` listbox
// (AC-19.b) and the leak quick fix as a warning card whose scope is picked from a `Menu` (AC-19.h).
//
// | Clause  | Tests |
// | AC-19.a | one table, From per row kind, inherited actions, auto switch, user source name kept in vi |
// | AC-19.b | suggestions listbox under the key cell, ArrowDown + Enter picks |
// | AC-19.h | warning card, Move to Secret Variable, scope picked through the Menu |

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type {
  AutoHeader_Serialize,
  InheritedHeader_Serialize,
  KeyValue_Serialize,
  RequestEdit_Deserialize,
  Request_Serialize,
  TemplateIssue,
} from '../../bindings';
import { setLang, t } from '../../i18n';
import { env } from '../../stores/env';
import RequestEditor from '../editor/RequestEditor.svelte';
import LeakFix from '../template/LeakFix.svelte';

vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const SHOP = '01HXHDRFROM0000000000000C1';
const ENV_DEV = '01HXHDRFROM00000000000ENV1';

let serial = 0;
function newId(): string {
  serial += 1;
  return `01HXHDRFROM00000000000${String(serial).padStart(4, '0')}`;
}

function request(id: string, headers: KeyValue_Serialize[]): Request_Serialize {
  return { id, name: 'List', method: 'GET', url: 'https://api.x/users', params: [], path_params: [], headers, body: { type: 'none' } };
}

const INHERITED: InheritedHeader_Serialize[] = [
  { name: 'X-Tenant', value: 'acme', origin: { kind: 'collection', id: SHOP, name: 'Shop' }, state: 'active' },
];
const AUTO: AutoHeader_Serialize[] = [{ name: 'User-Agent', value: 'sendrook/0.1.0', disabled: false, overridden: false }];

/** Engine double for one request: its draft, inherited and automatic headers, edits applied. */
function engine(r: Request_Serialize) {
  let current = structuredClone(r);
  const draft = () => ({ request: structuredClone(current), dirty: true, conflict: null });
  mockCommands({
    request_get: () => draft(),
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if ('Headers' in edit && edit.Headers) current = { ...current, headers: edit.Headers as KeyValue_Serialize[] };
      if ('DisabledAutoHeaders' in edit && edit.DisabledAutoHeaders) current = { ...current, disabled_auto_headers: edit.DisabledAutoHeaders };
      return draft();
    },
    request_inherited_headers: () => INHERITED,
    request_auto_headers: () => AUTO,
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    vars_context: () => ({ request_id: r.id, revision: 1, variables: [], requests: [], issues: [] }),
  } as never);
}

function byTestId(id: string, root: ParentNode = document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
}

const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

/** Opens the Headers section of a request holding `headers`, every inherited and automatic row shown. */
async function headersPanel(headers: KeyValue_Serialize[], language = 'en'): Promise<HTMLElement> {
  setLang(language);
  const id = newId();
  engine(request(id, headers));
  render(RequestEditor, { id });
  const tab = await waitFor(() => {
    const el = document.querySelector<HTMLElement>('[role="tab"][data-testid="req-tab-headers"]');
    if (!el) throw new Error('no headers tab');
    return el;
  });
  await fireEvent.click(tab);
  const panel = await waitFor(() => {
    const p = document.querySelector<HTMLElement>('[data-testid="req-panel"][data-tab="headers"]');
    if (!p) throw new Error('no headers panel');
    return p;
  });
  await waitFor(() => expect(byTestId('inherited-header-row', panel)).toHaveLength(INHERITED.length));
  const toggle = byTestId('auto-headers-toggle', panel)[0];
  if (toggle && toggle.getAttribute('aria-expanded') !== 'true') await fireEvent.click(toggle);
  await waitFor(() => expect(byTestId('auto-header-row', panel)).toHaveLength(AUTO.length));
  return panel;
}

/** Text of the cell of `row` in column `column`. */
function cellAt(row: HTMLElement, column: number): string {
  return text((row as HTMLTableRowElement).cells[column]);
}

function fromColumn(table: HTMLTableElement): number {
  const heads = [...table.querySelectorAll('thead th')];
  const at = heads.findIndex((th) => text(th) === 'From');
  expect(at, 'a thead column named From').toBeGreaterThanOrEqual(0);
  return at;
}

afterEach(() => {
  cleanup();
  setLang('en');
});

describe('AC-19.a headers are one table with a From column', () => {
  it('request, inherited and automatic rows sit in the single table.tbl of the Headers section', async () => {
    const panel = await headersPanel([{ key: 'Accept', value: '*/*', enabled: true }]);
    const tables = panel.querySelectorAll<HTMLTableElement>('table.tbl');
    expect(tables).toHaveLength(1);
    const table = tables[0];
    for (const id of ['kv-row', 'inherited-header-row', 'auto-header-row']) {
      const rows = byTestId(id, panel);
      expect(rows.length, id).toBeGreaterThan(0);
      for (const r of rows) expect(table.contains(r), `${id} inside the table`).toBe(true);
    }
  });

  it('From reads Request for the own row, the source name for the inherited row and Auto for the automatic row', async () => {
    const panel = await headersPanel([{ key: 'Accept', value: '*/*', enabled: true }]);
    const table = panel.querySelector<HTMLTableElement>('table.tbl')!;
    const from = fromColumn(table);
    const own = byTestId('kv-row', table).find((r) => r.dataset.key === 'Accept')!;
    expect(cellAt(own, from)).toBe(t('editor-from-request'));
    const inherited = byTestId('inherited-header-row', table)[0];
    expect(cellAt(inherited, from)).toBe('Shop');
    expect(inherited.hasAttribute('data-from')).toBe(true);
    const auto = byTestId('auto-header-row', table)[0];
    expect(cellAt(auto, from)).toBe(t('editor-from-auto'));
  });

  it.for(['en', 'vi'])('the source name is the user text, not translated (%s)', async (language) => {
    const panel = await headersPanel([{ key: 'Accept', value: '*/*', enabled: true }], language);
    const table = panel.querySelector<HTMLTableElement>('table.tbl')!;
    const own = byTestId('kv-row', table).find((r) => r.dataset.key === 'Accept') as HTMLTableRowElement;
    const from = [...own.cells].findIndex((c) => text(c) === t('editor-from-request'));
    expect(from, 'own row shows the translated Request source').toBeGreaterThanOrEqual(0);
    expect(cellAt(byTestId('inherited-header-row', table)[0], from)).toBe('Shop');
    expect(cellAt(byTestId('auto-header-row', table)[0], from)).toBe(t('editor-from-auto'));
  });

  it('the inherited row offers Override and Turn off', async () => {
    const panel = await headersPanel([{ key: 'Accept', value: '*/*', enabled: true }]);
    const inherited = byTestId('inherited-header-row', panel)[0];
    expect(byTestId('inherited-override', inherited)).toHaveLength(1);
    expect(byTestId('inherited-disable', inherited)).toHaveLength(1);
  });

  it('the automatic row keeps its on/off switch', async () => {
    const panel = await headersPanel([]);
    const auto = byTestId('auto-header-row', panel)[0];
    const box = auto.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(box).not.toBeNull();
    await fireEvent.click(box!);
    await waitFor(() => {
      const edits = calls('request_edit').map((a) => (a as { edit: RequestEdit_Deserialize }).edit);
      expect(edits.some((e) => 'DisabledAutoHeaders' in e && e.DisabledAutoHeaders?.includes('User-Agent'))).toBe(true);
    });
  });
});

describe('AC-19.b header name suggestions', () => {
  it('typing in a key cell opens a listbox Menu; ArrowDown and Enter pick one of its items', async () => {
    const panel = await headersPanel([{ key: 'X-A', value: '1', enabled: true }]);
    const row = byTestId('kv-row', panel).find((r) => r.dataset.key === 'X-A')!;
    const key = row.querySelector<HTMLInputElement>('input:not([type="checkbox"])')!;
    key.value = 'Con';
    await fireEvent.input(key);
    const menu = await waitFor(() => {
      const m = document.querySelector<HTMLElement>('.menu[role="listbox"]');
      if (!m) throw new Error('no suggestion menu');
      return m;
    });
    const options = [...menu.querySelectorAll<HTMLElement>('[role="option"]')];
    // Each option is the header name, its usual value (if any) beside it as a hint.
    const label = (o: HTMLElement) => text(o).replace(o.querySelector('.kbd')?.textContent ?? '', '').trim();
    const items = options.map(label);
    expect(items).toContain('Content-Type');
    const contentType = options.find((o) => label(o) === 'Content-Type')!;
    expect(contentType.querySelector('.kbd')?.textContent).toBe('application/json');
    await fireEvent.keyDown(key, { key: 'ArrowDown' });
    await fireEvent.keyDown(key, { key: 'Enter' });
    await waitFor(() => expect(key.value).not.toBe('Con'));
    expect(items).toContain(key.value);
  });
});

describe('AC-19.h leak quick fix card', () => {
  const REQ = '01HXHDRFROM000000000000R99';
  const TOKEN = 'abcdefgh12345678';
  const issue: TemplateIssue = {
    field: { type: 'header', index: 0, part: 'value' },
    start: 7,
    end: 7 + TOKEN.length,
    diagnostic: { code: 'secret.plaintext', args: { kind: 'bearer', field: 'header' }, message: 'secret.plaintext' },
  };

  async function open() {
    const r = { ...request(REQ, [{ key: 'Authorization', value: `Bearer ${TOKEN}`, enabled: true }]), disabled_auto_headers: [], auth: { type: 'inherit' }, settings: {} };
    mockCommands({
      request_get: () => ({ request: r, dirty: false, conflict: null }),
      env_list: () => ({ environments: [{ id: ENV_DEV, name: 'dev', variables: [] }], globals: [], active: ENV_DEV, revision: 3 }),
      vars_context: () => ({ request_id: REQ, revision: 3, variables: [], requests: [], issues: [issue] }),
      secret_extract: () => ({ request: r, dirty: true, conflict: null }),
    } as never);
    await env.load();
    render(LeakFix, { props: { requestId: REQ, issue, onapplied: () => {} } });
    return waitFor(() => {
      const card = byTestId('leak-fix')[0];
      if (!card) throw new Error('no leak-fix');
      return card;
    });
  }

  it('is a warning card with a Move to Secret Variable button', async () => {
    const card = await open();
    expect(card.classList.contains('box')).toBe(true);
    expect(card.className).toMatch(/warn/);
    expect([...card.querySelectorAll('button')].map((b) => text(b))).toContain('Move to Secret Variable');
  });

  it('the scope is chosen from a listbox Menu, and the choice is the scope the secret goes to', async () => {
    const card = await open();
    const scope = byTestId('leak-fix-scope', card)[0];
    expect(scope).toBeDefined();
    await fireEvent.click(scope);
    const options = await waitFor(() => {
      const found = [...document.querySelectorAll<HTMLElement>('.menu[role="listbox"] [role="option"]')];
      if (found.length === 0) throw new Error('no scope menu');
      return found;
    });
    expect(options.map((o) => text(o))).toEqual(['dev', t('env-globals')]);
    await fireEvent.click(options[1]);
    await waitFor(() => expect(text(scope)).toContain(t('env-globals')));
    const apply = [...card.querySelectorAll<HTMLButtonElement>('button')].find((b) => text(b) === 'Move to Secret Variable')!;
    await waitFor(() => expect(apply.disabled).toBe(false));
    await fireEvent.click(apply);
    await waitFor(() => expect(calls('secret_extract')).toHaveLength(1));
    expect((calls('secret_extract')[0] as { scope: unknown }).scope).toEqual({ type: 'globals' });
  });
});
