// Scripts of a collection or folder in `ItemConfigDialog`.
//
// | Clause  | Tests |
// | AC-20.a | `item-config-section-scripts` (label config-scripts) follows Variables, Headers and Auth |
// | AC-20.b | the section shows the item's scripts in the ScriptsPanel and switches Pre/Post |
// | AC-20.c | Save sends item_scripts_set {id, scripts, expectedRevision}; Cancel writes nothing |
// | AC-20.d | a stale revision reports vars.stale_revision and keeps the dialog open |

import { EditorView } from '@codemirror/view';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { ItemConfig_Serialize, Scripts_Serialize } from '../../bindings';
import { t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { notify } from '../../stores/notify';
import ItemConfigDialog from './ItemConfigDialog.svelte';

const ID = '01HXCONFS00000000000000C1';
const PRE = 'pm.collectionVariables.set("calls", "1");';
const POST = 'pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function config(scripts: Scripts_Serialize, revision = 4): ItemConfig_Serialize {
  return { id: ID, variables: [], headers: [], auth: { type: 'inherit' }, scripts, revision };
}

function engine(over: Handlers = {}): Handlers {
  return {
    item_config_get: () => config({ pre_request: PRE, post_response: POST }),
    item_scripts_set: (a: { scripts: Scripts_Serialize }) => config(a.scripts, 5),
    item_config_set: () => config({ pre_request: PRE, post_response: POST }, 5),
    ...over,
  };
}

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => one(id, root) ?? Promise.reject(new Error(`${id} not rendered`)));
}

/** Argument `snake` of a logged call, whichever case the IPC layer used. */
function arg(call: unknown, snake: string): unknown {
  const a = call as Record<string, unknown>;
  return a[snake] ?? a[snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase())];
}

async function mount(handlers: Handlers) {
  cleanup();
  notify.clear();
  mockCommands(handlers);
  let closed = 0;
  render(ItemConfigDialog, { id: ID, onclose: () => void (closed += 1) });
  const dlg = await find('item-config-dialog');
  await waitFor(() => expect(calls('item_config_get').length).toBeGreaterThan(0));
  return { dlg, closed: () => closed };
}

async function openScripts(dlg: HTMLElement): Promise<HTMLElement> {
  await fireEvent.click(await find('item-config-section-scripts', dlg));
  return find('scripts-panel', dlg);
}

async function viewIn(root: HTMLElement): Promise<EditorView> {
  const dom = await waitFor(
    () => root.querySelector<HTMLElement>('.cm-editor') ?? Promise.reject(new Error('no editor')),
  );
  return EditorView.findFromDOM(dom)!;
}

function typeAtEnd(view: EditorView, text: string) {
  const end = view.state.doc.length;
  view.dispatch({
    changes: { from: end, insert: text },
    selection: { anchor: end + text.length },
    userEvent: 'input.type',
  });
}

/** Picks the kind whose visible label matches: a native option, or a clicked menu item / option / button. */
async function pickKind(panel: HTMLElement, label: RegExp) {
  const el = await find('scripts-kind', panel);
  const s = el instanceof HTMLSelectElement ? el : el.querySelector('select');
  if (s) {
    s.value = [...s.options].find((o) => label.test(o.textContent ?? ''))!.value;
    await fireEvent.change(s);
    return;
  }
  await fireEvent.click(el);
  const items = '[role="option"], [role="menuitem"], [role="menuitemradio"], [role="radio"], button';
  const item = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLElement>(items)].find((e) => e !== el && label.test(e.textContent ?? '')) ??
      Promise.reject(new Error(`kind ${label} not offered`)),
  );
  await fireEvent.click(item);
}

/** The section control labelled `key`, outside the section content. */
function sectionByLabel(dlg: HTMLElement, key: string): HTMLElement {
  const found = [...dlg.querySelectorAll<HTMLElement>('button, [role="tab"], [role="radio"]')].find(
    (b) => b.textContent?.trim() === t(key) && !b.closest('[data-testid="kv-table"], [data-testid="scripts-panel"]'),
  );
  expect(found, key).toBeDefined();
  return found!;
}

function precedes(a: Element, b: Element): boolean {
  return Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
}

afterEach(() => {
  cleanup();
  notify.clear();
});

describe('item config Scripts section', () => {
  it('is the fourth section after Variables, Headers and Auth', async () => {
    const { dlg } = await mount(engine());
    const section = await find('item-config-section-scripts', dlg);
    expect(section.textContent?.trim()).toBe(t('config-scripts'));
    const order = ['config-variables', 'config-headers', 'config-auth'].map((k) => sectionByLabel(dlg, k));
    order.push(section);
    for (let i = 1; i < order.length; i++)
      expect(precedes(order[i - 1], order[i]), `section ${i + 1} in order`).toBe(true);
  });

  it('shows the item scripts and switches between Pre-request and Post-response', async () => {
    const { dlg } = await mount(engine());
    const panel = await openScripts(dlg);
    const view = await viewIn(await find('scripts-editor', panel));
    await waitFor(() => expect(view.state.doc.toString()).toBe(PRE));
    await pickKind(panel, /post-response/i);
    await waitFor(() => expect(view.state.doc.toString()).toBe(POST));
  });

  it('Save sends one item_scripts_set with the edited scripts and the read revision', async () => {
    const { dlg, closed } = await mount(engine());
    const panel = await openScripts(dlg);
    typeAtEnd(await viewIn(await find('scripts-editor', panel)), '\npm.variables.set("x", "1");');
    await fireEvent.click(await find('item-config-save', dlg));
    await waitFor(() => expect(calls('item_scripts_set')).toHaveLength(1));
    const call = calls('item_scripts_set')[0];
    expect(arg(call, 'id')).toBe(ID);
    expect(arg(call, 'expected_revision')).toBe(4);
    expect(arg(call, 'scripts')).toMatchObject({
      pre_request: `${PRE}\npm.variables.set("x", "1");`,
      post_response: POST,
    });
    await waitFor(() => expect(closed()).toBe(1));
  });

  it('Cancel drops the edit without any write', async () => {
    const { dlg, closed } = await mount(engine());
    const panel = await openScripts(dlg);
    typeAtEnd(await viewIn(await find('scripts-editor', panel)), '\n// dropped');
    await fireEvent.click(await find('item-config-cancel', dlg));
    expect(closed()).toBe(1);
    await new Promise((r) => setTimeout(r, 20));
    expect(calls('item_scripts_set')).toHaveLength(0);
    expect(calls('item_config_set')).toHaveLength(0);
  });

  it('a stale revision reports vars.stale_revision and keeps the dialog open', async () => {
    const { dlg, closed } = await mount(
      engine({
        item_scripts_set: () => {
          throw { code: 'vars.stale_revision', message: 'stale', detail: {} };
        },
      }),
    );
    const panel = await openScripts(dlg);
    typeAtEnd(await viewIn(await find('scripts-editor', panel)), '\n// late');
    await fireEvent.click(await find('item-config-save', dlg));
    await waitFor(() => expect(get(notify.errors).some((e) => e.error.code === 'vars.stale_revision')).toBe(true));
    expect(closed()).toBe(0);
    expect(one('item-config-dialog')).not.toBeNull();
  });
});
