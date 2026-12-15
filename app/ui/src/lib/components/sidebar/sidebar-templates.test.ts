// Templates from the sidebar menus, through the whole app: which rows offer them, a failed build, and
// the collection a request is built into opening to show it.
import { waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  byTestId,
  callCount,
  defaultRequests,
  errorInfo,
  menuIds,
  openMenu,
  row,
  tabs,
  treeOf,
  type Json,
} from '../../../../tests/acceptance/harness';
import { executeCommand } from '../../commands';
import { setLang } from '../../i18n';
import type { MenuEntry } from '../../native-menu';

const PAGINATED = {
  path: 'templates/paginated-get.req.yaml',
  name: 'Paginated GET',
  kind: 'request',
  method: 'GET',
  url: '{{baseUrl}}/items',
  request_kind: 'http',
  headers: 0,
  has_body: false,
  description: null,
};

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  await bootWorkspace({
    handlers: { template_list: () => ({ workspace: 'Shop', items: [PAGINATED], warnings: [] }), ...handlers },
  });
  await waitFor(() => expect(callCount('template_list')).toBeGreaterThan(0));
}

function submenu(items: MenuEntry[], id: string): MenuEntry[] {
  const e = items.find((i) => 'id' in i && i.id === id);
  if (!e || !('items' in e)) throw new Error(`no submenu ${id}`);
  return e.items;
}

async function runTemplate(rowId: string) {
  const { menu } = await openMenu(await row(rowId));
  const item = submenu(menu.items, 'ctx-new-template').find((e) => 'label' in e && e.label === 'Paginated GET');
  if (!item || !('action' in item)) throw new Error('no template entry');
  await item.action();
}

beforeEach(() => setLang('en'));
afterEach(() => setLang('en'));

describe('templates in the sidebar menus', () => {
  it('request rows save as a template but build none; folders and collections the other way round', async () => {
    await boot();
    const request = menuIds((await openMenu(await row(ID.list))).menu);
    expect(request).toContain('ctx-save-template');
    expect(request).not.toContain('ctx-new-template');
    for (const id of [ID.auth, ID.users]) {
      const container = menuIds((await openMenu(await row(id))).menu);
      expect(container, id).toContain('ctx-new-template');
      expect(container, id).not.toContain('ctx-save-template');
    }
  });

  it('a build the engine refuses opens no tab and shows the error', async () => {
    await boot({
      template_instantiate: () => {
        throw errorInfo('request_template.not_request', { path: PAGINATED.path });
      },
    });
    const before = tabs().length;
    await runTemplate(ID.auth);
    await waitFor(() => expect(byTestId('error-card').some((c) => c.dataset.code === 'request_template.not_request')).toBe(true));
    expect(tabs()).toHaveLength(before);
  });

  it('a collapsed collection opens to show the request built into it', async () => {
    await boot({ template_instantiate: () => [ID.login, treeOf(defaultRequests())] });
    await executeCommand('collapse-all');
    await runTemplate(ID.users);
    await waitFor(() => expect((document.querySelector(`[data-testid="tree-row"][data-id="${ID.users}"]`) as HTMLElement)?.getAttribute('aria-expanded')).toBe('true'));
  });
});
