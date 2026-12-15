// The Mock servers list of the API Design sidebar over the fixture GUI: its label and heading, rows in
// `mock_server_list` order with dot, name and state, a click that opens the mock's spec, the context menu
// (Start / Stop / Delete) and one scroll area shared with the Specs list.
//
// | Clause  | Tests |
// | AC-27.a | ac27_a_* |
// | AC-27.b | ac27_b_* |
// | AC-27.c | ac27_c_* |
// | AC-27.d | ac27_d_* |
// | AC-27.e | ac27_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { setMenuBackend, type MenuEntry } from '../../../src/lib/native-menu';
import { SOURCES, declValue, parseCss, rulesFor } from '../design-css';
import { USERS, all, calls, closeApiDesign, find, one, openMockDesign, serverRow, text, tr } from './helpers';

afterEach(closeApiDesign);

let shown: MenuEntry[] = [];

/** Right-clicks `row` and runs the menu item labelled with the en text of `key`. */
async function pick(row: HTMLElement, key: string): Promise<void> {
  shown = [];
  await fireEvent.contextMenu(row);
  const label = tr('en', key);
  const item = await waitFor(() => {
    const i = shown.find((x) => 'label' in x && x.label === label);
    if (!i || !('action' in i)) throw new Error(`no menu item ${label} in ${JSON.stringify(shown.map((x) => ('label' in x ? x.label : '-')))}`);
    return i;
  });
  await item.action();
}

function labels(): string[] {
  return shown.filter((x): x is Extract<MenuEntry, { label: string }> => 'label' in x).map((x) => x.label);
}

/** Rules of the `<style>` of `file` (relative to `app/ui/src/`). */
function styleOf(file: string) {
  const src = SOURCES[file] ?? '';
  return parseCss([...src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n'));
}

describe('AC-27 Mock servers in the sidebar', () => {
  it('ac27_a_mock_servers_is_labelled_with_a_heading_and_no_add_button', async () => {
    await openMockDesign();
    const list = await find('mock-servers');
    expect(list.getAttribute('aria-label')).toBe(tr('en', 'apidesign-mock-servers'));
    expect(text(list)).toContain('Mock servers');
    const buttons = Array.from(list.querySelectorAll('button')).filter((b) => !b.closest('[data-testid="mock-server-row"]'));
    expect(buttons.map((b) => text(b) || b.getAttribute('aria-label')), 'no + button').toEqual([]);
  });

  it('ac27_b_rows_follow_mock_server_list_with_dot_name_and_state', async () => {
    await openMockDesign();
    await waitFor(() => expect(all('mock-server-row')).toHaveLength(2));
    expect(all('mock-server-row').map((r) => r.dataset.id)).toEqual(['m-users', 'm-pets']);

    const users = serverRow('m-users');
    expect(text(users)).toContain('Users mock');
    expect(users.dataset.running).toBe('true');
    expect(text(one('mock-server-state', users))).toBe(':4010');
    const usersDot = one('mock-server-dot', users)!;
    expect(usersDot.classList.contains('env-green')).toBe(true);
    expect(usersDot.getAttribute('aria-hidden')).toBe('true');

    const pets = serverRow('m-pets');
    expect(text(pets)).toContain('Petstore mock');
    expect(pets.dataset.running).toBe('false');
    expect(text(one('mock-server-state', pets))).toBe('stopped');
    const petsDot = one('mock-server-dot', pets)!;
    expect(petsDot.classList.contains('env-gray')).toBe(true);
    expect(petsDot.getAttribute('aria-hidden')).toBe('true');
  });

  it('ac27_c_clicking_users_mock_opens_its_spec', async () => {
    await openMockDesign();
    await waitFor(() => expect(all('mock-server-row')).toHaveLength(2));
    const before = calls('spec_read').length;
    await fireEvent.click(serverRow('m-users'));
    await waitFor(() => expect(calls('spec_read').slice(before)).toContainEqual({ path: USERS }));
  });

  it('ac27_d_context_menu_starts_stops_and_deletes_by_id', async () => {
    setMenuBackend(async (items) => {
      shown = items;
    });
    await openMockDesign();
    await waitFor(() => expect(all('mock-server-row')).toHaveLength(2));

    await pick(serverRow('m-pets'), 'apidesign-mock-start');
    expect(labels()).not.toContain(tr('en', 'apidesign-mock-stop'));
    await waitFor(() => expect(calls('mock_start')).toContainEqual({ id: 'm-pets' }));

    await pick(serverRow('m-users'), 'apidesign-mock-stop');
    expect(labels()).not.toContain(tr('en', 'apidesign-mock-start'));
    await waitFor(() => expect(calls('mock_stop')).toContainEqual({ id: 'm-users' }));

    await pick(serverRow('m-pets'), 'apidesign-mock-delete');
    await waitFor(() => expect(calls('mock_server_delete')).toContainEqual({ id: 'm-pets' }));
  });

  it('ac27_e_specs_and_mock_servers_share_the_scrolling_side_and_specs_no_longer_grow', async () => {
    await openMockDesign();
    const list = await find('mock-servers');
    await waitFor(() => expect(all('spec-row').length).toBeGreaterThan(0));
    const side = list.closest('.side');
    expect(side, 'mock-servers inside .side').not.toBeNull();
    expect(side!.contains(all('spec-row')[0])).toBe(true);

    const window = styleOf('ApiDesignWindow.svelte');
    const scroll = declValue(rulesFor(window, '.side'), 'overflow-y') ?? declValue(rulesFor(window, '.side'), 'overflow');
    expect(scroll, '.side overflow-y').toBe('auto');

    const specs = one('apidesign-sidebar')!;
    const sidebar = styleOf('lib/components/apidesign/SpecSidebar.svelte');
    for (const cls of Array.from(specs.classList).filter((c) => !c.startsWith('svelte-'))) {
      expect(declValue(rulesFor(sidebar, `.${cls}`), 'flex'), `.${cls} flex`).not.toBe('1');
    }
  });
});
