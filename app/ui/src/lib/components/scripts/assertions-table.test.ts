// "Assertions (no code)" table of a request's Scripts tab, driven through the whole app: every edit must
// reach the engine as `request_edit({ id, edit: { Assertions: <whole list> } })`.
//
// | Clause  | Tests |
// | AC-13.b | ac13_b_fixture_*: `scripts-tests` fixture renders the artboard's three rows |
// | AC-12.b | ac12_b_add_* / ac12_b_every_edit_* |
// | AC-12.c | ac12_c_target_* / ac12_c_choose_* |
// | AC-12.d | ac12_d_check_* / ac12_d_schema_* |
// | AC-12.e | ac12_e_toggle_* / ac12_e_delete_* / ac12_e_drag_* |
// | AC-28.b | ac28_b_editor_ftl_* |
// | AC-28.c | ac28_c_vi_* |

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  defaultRequests,
  openRequest,
  typeInto,
  type Json,
} from '../../../../tests/acceptance/harness';
import { setLang } from '../../i18n';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', async (original) => ({ ...(await original<object>()), open: dialog.open }));

const locales = import.meta.glob('../../../../../../locales/*/editor.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** `id → value` of the `assertions-*` messages of `language`'s editor.ftl. */
function assertionKeys(language: string): Map<string, string> {
  const text = Object.entries(locales).find(([p]) => p.split('/').at(-2) === language)?.[1] ?? '';
  return new Map(
    [...text.matchAll(/^(assertions-[\w-]*)\s*=[ \t]*(.*)$/gm)].map((m) => [m[1], m[2].trim()] as [string, string]),
  );
}

const FIXTURE = Object.values(
  import.meta.glob<{ installFixture(screen: string, theme: 'light' | 'dark'): Promise<void> }>(
    '../../../dev/fixture.ts',
    { eager: true },
  ),
)[0]!;

/** Clears what a fixture boot leaves on the page. */
function resetPage() {
  cleanup();
  const html = document.documentElement;
  for (const attr of [...html.getAttributeNames()])
    if (attr.startsWith('data-') || ['lang', 'class', 'style'].includes(attr)) html.removeAttribute(attr);
  document.body.innerHTML = '<div id="app"></div>';
}

const STATUS = { target: { kind: 'status' }, op: 'eq', expected: '200' };
const TIME = { target: { kind: 'response_time' }, op: 'lt', expected: '1000' };
const ROLES = { target: { kind: 'json_path', path: '$.json.roles' }, op: 'contains', expected: '"admin"' };
const THREE = [STATUS, TIME, ROLES];

const TARGETS = ['Status', 'Header', 'Response time', 'JSONPath', 'JSON Schema', 'OpenAPI'];
const OPS: Array<[string, string]> = [
  ['==', 'eq'],
  ['!=', 'ne'],
  ['>', 'gt'],
  ['<', 'lt'],
  ['contains', 'contains'],
  ['matches', 'matches'],
];

const one = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (id: string, root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
const find = (id: string, root: ParentNode = document) =>
  waitFor(() => one(id, root) ?? Promise.reject(new Error(`${id} not rendered`)));
const rows = () => all('assertion-row');
const field = (id: string, i: number) => one(id, rows()[i]) as HTMLElement;

const select = (el: HTMLElement) => (el instanceof HTMLSelectElement ? el : el.querySelector('select'));
/** Labels a pop-up offers (native options). */
const labels = (el: HTMLElement) => [...(select(el)?.options ?? [])].map((o) => o.textContent?.trim());
/** Visible label of a pop-up. */
const shownLabel = (el: HTMLElement) => {
  const s = select(el);
  return ((s ? s.options[s.selectedIndex]?.textContent : el.textContent) ?? '').trim();
};
const locked = (el: HTMLElement) =>
  !!(select(el)?.disabled || (el as HTMLInputElement).disabled || (el as HTMLInputElement).readOnly ||
    el.getAttribute('aria-disabled') === 'true');

async function pick(el: HTMLElement, label: string) {
  const s = select(el)!;
  s.value = [...s.options].find((o) => o.textContent?.trim() === label)!.value;
  await fireEvent.change(s);
}

/** Assertion list of the latest `request_edit` with an `Assertions` edit, `enabled` defaulted to true. */
function sent(): Json[] | undefined {
  const edits = (calls('request_edit' as never) as Json[]).map((a) => a.edit).filter((e) => e && 'Assertions' in e);
  return edits.at(-1)?.Assertions.map((r: Json) => ({ ...r, enabled: r.enabled ?? true }));
}
const on = (r: Json) => ({ ...r, enabled: true });

/** `List users` carries `assertions`; opens its Scripts tab and returns the table. */
async function boot(assertions: Json[]): Promise<HTMLElement> {
  const requests = defaultRequests();
  requests[ID.list] = { ...requests[ID.list], assertions };
  const current: Record<string, Json> = structuredClone(requests);
  const draft = (id: string, dirty: boolean) => ({ request: structuredClone(current[id]), dirty, conflict: null });
  await bootWorkspace({
    requests,
    handlers: {
      request_get: (a) => draft(a.id, false),
      request_edit: (a) => (
        'Assertions' in a.edit && (current[a.id] = { ...current[a.id], assertions: a.edit.Assertions }),
        draft(a.id, true)
      ),
      workspace_relative_path: (a) => String(a.path).replace(/^\/w\//, ''),
    },
  });
  await openRequest(ID.list, true);
  await fireEvent.click(await find('req-tab-scripts'));
  return find('assertions-table');
}

/** Drags row `from` onto the top edge of row `to` (HTML5 drag events on its draggable part). */
async function drag(from: number, to: number) {
  const H = 40;
  const list = rows();
  list.forEach((r, i) => {
    const rect = () => new DOMRect(0, i * H, 600, H);
    r.getBoundingClientRect = rect;
    r.querySelectorAll<HTMLElement>('*').forEach((c) => (c.getBoundingClientRect = rect));
  });
  const handle = list[from].querySelector<HTMLElement>('[draggable="true"]') ?? list[from];
  const target = list[to];
  const data: Record<string, string> = {};
  const dataTransfer = {
    effectAllowed: 'all',
    dropEffect: 'move',
    types: [] as string[],
    setData: (k: string, v: string) => void (data[k] = v),
    getData: (k: string) => data[k] ?? '',
    setDragImage() {},
  };
  const end = { clientX: 8, clientY: to * H + 4, dataTransfer };
  await fireEvent.dragStart(handle, { clientX: 8, clientY: from * H + H / 2, dataTransfer });
  await fireEvent.dragEnter(target, end);
  await fireEvent.dragOver(target, end);
  await fireEvent.drop(target, end);
  await fireEvent.dragEnd(handle, end);
}

afterEach(() => {
  cleanup();
  setLang('en');
  dialog.open.mockReset();
});

describe('scripts-tests fixture', () => {
  it('ac13_b_fixture_renders_the_artboard_three_rows', async () => {
    const before = window.location.href;
    try {
      resetPage();
      window.history.replaceState(null, '', '/?fixture=scripts-tests&theme=light&lang=en');
      void FIXTURE.installFixture('scripts-tests', 'light').catch(() => undefined);
      const html = document.documentElement;
      const settled = () => html.hasAttribute('data-fixture-ready') || html.hasAttribute('data-fixture-error');
      await waitFor(() => expect(settled()).toBe(true), { timeout: 8000 });
      expect(html.getAttribute('data-fixture-error')).toBeNull();
      await find('assertions-table');
      expect(rows()).toHaveLength(3);
      const expected = (i: number) => (field('assertion-expected', i) as HTMLInputElement).value;
      const param = (i: number) => (field('assertion-param', i) as HTMLInputElement | null)?.value;
      // Status == 200
      expect(shownLabel(field('assertion-target', 0))).toBe('Status');
      expect(shownLabel(field('assertion-op', 0))).toBe('==');
      expect(expected(0)).toBe('200');
      // Response time < 1000 ms (the model keeps the number; "ms" is the unit)
      expect(shownLabel(field('assertion-target', 1))).toBe('Response time');
      expect(shownLabel(field('assertion-op', 1))).toBe('<');
      expect(expected(1).replace(/\s*ms$/, '')).toBe('1000');
      // $.json.roles contains "admin"
      expect(shownLabel(field('assertion-target', 2))).toBe('JSONPath');
      expect(param(2)).toBe('$.json.roles');
      expect(shownLabel(field('assertion-op', 2))).toBe('contains');
      expect(expected(2)).toBe('"admin"');
    } finally {
      window.history.replaceState(null, '', before);
      resetPage();
    }
  }, 60_000);
});

describe('assertions table', () => {
  it('ac12_b_add_appends_status_eq_empty_enabled', async () => {
    await boot([]);
    await fireEvent.click(await find('assertion-add'));
    await waitFor(() => expect(sent()).toEqual([{ target: { kind: 'status' }, op: 'eq', expected: '', enabled: true }]));
    expect(rows()).toHaveLength(1);
  });

  it('ac12_b_every_edit_sends_the_whole_list', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    await typeInto(field('assertion-expected', 0), '201');
    await waitFor(() => expect(sent()).toEqual([on({ ...STATUS, expected: '201' }), on(TIME), on(ROLES)]));
  });

  it('ac12_c_target_offers_six_and_shows_a_param_for_header_jsonpath_schema_openapi', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(labels(field('assertion-target', 0))).toEqual(TARGETS);
    expect(field('assertion-param', 0)).toBeNull();
    expect(field('assertion-param', 1)).toBeNull();
    expect((field('assertion-param', 2) as HTMLInputElement).value).toBe('$.json.roles');

    await pick(field('assertion-target', 0), 'Header');
    await waitFor(() => expect(field('assertion-param', 0)).not.toBeNull());
    await typeInto(field('assertion-param', 0), 'X-Trace');
    await waitFor(() => expect(sent()?.[0].target).toEqual({ kind: 'header', name: 'X-Trace' }));

    for (const [label, kind] of [['JSON Schema', 'schema'], ['OpenAPI', 'openapi']]) {
      await pick(field('assertion-target', 1), label);
      await waitFor(() => expect(sent()?.[1].target.kind).toBe(kind));
      expect(field('assertion-param', 1)).not.toBeNull();
      expect(field('assertion-choose-file', 1)).not.toBeNull();
    }
    expect(field('assertion-choose-file', 2)).toBeNull();
  });

  it('ac12_c_choose_inside_the_root_stores_the_relative_path', async () => {
    await boot([{ target: { kind: 'schema', path: '' }, op: 'eq', expected: '' }]);
    dialog.open.mockResolvedValue('/w/schemas/json.json');
    await fireEvent.click(await find('assertion-choose-file'));
    await waitFor(() => expect(calls('workspace_relative_path' as never)).toContainEqual({ path: '/w/schemas/json.json' }));
    await waitFor(() => expect(sent()?.[0].target).toEqual({ kind: 'schema', path: 'schemas/json.json' }));
    await waitFor(() => expect((field('assertion-param', 0) as HTMLInputElement).value).toBe('schemas/json.json'));
  });

  it('ac12_d_check_offers_the_six_operators', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(labels(field('assertion-op', 0))).toEqual(OPS.map(([l]) => l));
    for (const [label, op] of OPS) {
      await pick(field('assertion-op', 0), label);
      await waitFor(() => expect(sent()?.[0].op).toBe(op));
    }
  });

  it('ac12_d_schema_and_openapi_lock_check_to_is_valid_and_expected_empty', async () => {
    await boot([STATUS]);
    for (const label of ['JSON Schema', 'OpenAPI']) {
      await pick(await find('assertion-target'), label);
      await waitFor(() => expect(shownLabel(field('assertion-op', 0))).toBe('is valid'));
      expect(locked(field('assertion-op', 0))).toBe(true);
      const expected = field('assertion-expected', 0) as HTMLInputElement;
      expect(locked(expected)).toBe(true);
      expect(expected.value).toBe('');
      await waitFor(() => expect(sent()?.[0].expected).toBe(''));
    }
  });

  it('ac12_e_toggle_sets_enabled_false', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    await fireEvent.click(field('assertion-toggle', 1));
    await waitFor(() => expect(sent()).toEqual([on(STATUS), { ...TIME, enabled: false }, on(ROLES)]));
  });

  it('ac12_e_delete_drops_the_row', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    await fireEvent.click(field('assertion-delete', 0));
    await waitFor(() => expect(sent()).toEqual([on(TIME), on(ROLES)]));
    expect(rows()).toHaveLength(2);
  });

  it('ac12_e_drag_row_three_to_the_top_sends_3_1_2', async () => {
    await boot(THREE);
    await waitFor(() => expect(rows()).toHaveLength(3));
    await drag(2, 0);
    await waitFor(() => expect(sent()).toEqual([on(ROLES), on(STATUS), on(TIME)]));
  });

  it('ac28_b_editor_ftl_assertions_keys_have_en_vi_parity_without_em_dash', () => {
    const en = assertionKeys('en');
    const vi = assertionKeys('vi');
    expect(en.size, 'en assertions-* keys').toBeGreaterThan(0);
    expect([...vi.keys()].sort()).toEqual([...en.keys()].sort());
    for (const [lang, map] of [['en', en], ['vi', vi]] as const)
      for (const [key, value] of map) {
        expect(value, `${lang} ${key}`).toBeTruthy();
        expect(value, `${lang} ${key} em dash`).not.toContain('\u2014');
      }
  });

  it('ac28_c_vi_shows_the_vietnamese_table_heading', async () => {
    const heading = [...assertionKeys('en')].find(([, v]) => v === 'Assertions (no code)');
    expect(heading, 'an assertions-* key reads "Assertions (no code)"').toBeDefined();
    const viText = assertionKeys('vi').get(heading![0])!;
    expect(viText).not.toBe('Assertions (no code)');
    await boot(THREE);
    const panel = await find('scripts-panel');
    expect(panel.textContent).toContain('Assertions (no code)');
    setLang('vi');
    await waitFor(() => expect(panel.textContent).toContain(viText));
    expect(panel.textContent).not.toContain('Assertions (no code)');
  });
});
