// State and chrome polish after the first real-window review: a short sidebar
// filter placeholder, the selected tree row following the active request tab,
// tab menu items disabled when there is nothing to close, the wrap item as a
// native checkbox, text selection tinted by the system accent, dialogs that
// fit the viewport and open with focus on their content instead of the close x,
// and the request and response panes built from the shared primitives (AC-31).

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { baseRules, parseColor, parseCss, selectors, source, type Rule } from './design-css';
import {
  ID,
  appInfo,
  boot,
  bootWorkspace,
  byTestId,
  emitEvent,
  has,
  menuItem,
  one,
  openMenu,
  openRequest,
  press,
  reveal,
  row,
  showResponse,
  responseView,
  tabIds,
  tabs,
  tr,
  tabRequestId,
  typeInto,
  type Json,
} from './harness';

// D45: tabs are located by `data-request-id`; `data-id` is the UI-generated tab id (D8).
function tab(id: string): HTMLElement {
  const t = tabs().find((el) => tabRequestId(el) === id);
  if (!t) throw new Error(`tab ${id} missing`);
  return t;
}

function activeTab(): string | undefined {
  const t = tabs().find((t) => has(t, 'data-active'));
  return t && tabRequestId(t); // D45: request shown by the active tab
}

function selectedRows(): string[] {
  return byTestId('tree-row')
    .filter((r) => r.hasAttribute('data-selected'))
    .map((r) => r.dataset.id ?? '');
}

const closeActive = () => press('w', { mod: true, code: 'KeyW' }, document.body);

// ---------------------------------------------------------------- sidebar filter

describe('sidebar filter placeholder', () => {
  it.each([
    ['en', 'Filter'],
    ['vi', 'Lọc'],
  ])('%s placeholder is the short word %s', (lang, word) => {
    const text = tr(lang, 'sidebar-filter-placeholder');
    expect(text).toBe(word);
    expect(text.length).toBeLessThanOrEqual(12);
  });

  it('the filter field shows the short placeholder and keeps its descriptive label', async () => {
    await bootWorkspace();
    const field = (await screen.findByTestId('sidebar-filter')) as HTMLInputElement;
    expect(field.placeholder).toBe(tr('en', 'sidebar-filter-placeholder'));
    expect(field.getAttribute('aria-label')).toBe(tr('en', 'sidebar-filter-label'));
  });
});

// ---------------------------------------------------------------- selection follows the active tab

describe('sidebar selection follows the active tab', () => {
  it('clicking a tab moves the selected row to that request', async () => {
    await bootWorkspace();
    await openRequest(ID.login, true);
    await openRequest(ID.list, true);
    await waitFor(() => expect(selectedRows()).toEqual([ID.list]));

    await fireEvent.click(tab(ID.login));
    await waitFor(() => expect(activeTab()).toBe(ID.login));
    await waitFor(() => expect(selectedRows()).toEqual([ID.login]));
  });

  it('closing the active tab moves the selection to the newly active tab, and no tab leaves no selection', async () => {
    await bootWorkspace();
    await openRequest(ID.login, true);
    await openRequest(ID.list, true);
    await fireEvent.click(tab(ID.login));
    await waitFor(() => expect(selectedRows()).toEqual([ID.login]));

    closeActive();
    await waitFor(() => expect(tabIds()).toEqual([ID.list]));
    await waitFor(() => expect(activeTab()).toBe(ID.list));
    await waitFor(() => expect(selectedRows()).toEqual([ID.list]));

    closeActive();
    await waitFor(() => expect(tabIds()).toEqual([]));
    await waitFor(() => expect(selectedRows()).toEqual([]));
    await row(ID.list);
  });
});

// ---------------------------------------------------------------- tab menu enabled states

describe('tab menu enables close actions only when something would close', () => {
  async function menuOn(id: string) {
    return (await openMenu(tab(id))).menu;
  }

  it('with one tab, close others and close to the right are disabled', async () => {
    await bootWorkspace();
    await openRequest(ID.login, true);
    const menu = await menuOn(ID.login);
    expect(menuItem(menu, 'tab-close-others').enabled).toBe(false);
    expect(menuItem(menu, 'tab-close-right').enabled).toBe(false);
  });

  it('on the last of three tabs only close to the right is disabled', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
    const menu = await menuOn(ID.stats);
    expect(menuItem(menu, 'tab-close-right').enabled).toBe(false);
    expect(menuItem(menu, 'tab-close-others').enabled).toBe(true);
  });

  it('on a middle tab both close actions are enabled', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list, ID.stats]) await openRequest(id, true);
    const menu = await menuOn(ID.list);
    expect(menuItem(menu, 'tab-close-others').enabled).toBe(true);
    expect(menuItem(menu, 'tab-close-right').enabled).toBe(true);
  });

  it('pinned tabs do not count as something to close', async () => {
    await bootWorkspace();
    for (const id of [ID.login, ID.list]) await openRequest(id, true);
    await menuItem(await menuOn(ID.login), 'tab-pin').action();
    await waitFor(() => expect(has(tab(ID.login), 'data-pinned')).toBe(true));
    expect(tabIds()).toEqual([ID.login, ID.list]);

    const onUnpinned = await menuOn(ID.list);
    expect(menuItem(onUnpinned, 'tab-close-others').enabled).toBe(false);
    expect(menuItem(onUnpinned, 'tab-close-right').enabled).toBe(false);

    const onPinned = await menuOn(ID.login);
    expect(menuItem(onPinned, 'tab-close-others').enabled).not.toBe(false);
    expect(menuItem(onPinned, 'tab-close-right').enabled).not.toBe(false);
  });
});

// ---------------------------------------------------------------- wrap as a checkbox item

describe('response body menu wrap item', () => {
  it('carries the current wrap state as a checkmark and flips it after running', async () => {
    await bootWorkspace({ responseBody: '{"id": 1}' });
    await showResponse(ID.list, responseView());
    const body = await reveal('response-body');
    const pressed = () => one('resp-wrap')?.getAttribute('aria-pressed') === 'true';
    await screen.findByTestId('resp-wrap');

    const before = pressed();
    const first = menuItem((await openMenu(body)).menu, 'viewer-wrap') as Json;
    expect(first.checked).toBe(before);

    await first.action();
    await waitFor(() => expect(pressed()).toBe(!before));
    const second = menuItem((await openMenu(await reveal('response-body'))).menu, 'viewer-wrap') as Json;
    expect(second.checked).toBe(!before);
  });
});

// ---------------------------------------------------------------- selection tint from the accent

describe('text selection follows the system accent', () => {
  const inline = (name: string) => document.documentElement.style.getPropertyValue(name).trim();
  const macInfo = (r: number, g: number, b: number) =>
    appInfo({ platform: 'macos', appearance: { accent: { r, g, b, a: 1 }, focus_ring: { r: 10, g: 132, b: 255, a: 1 } } });

  it('base styles paint ::selection with the selection token', () => {
    const rules = baseRules().filter((r) => r.at.length === 0 && selectors(r).some((s) => /(^|[\s,])::selection$/.test(s)));
    expect(rules.length).toBeGreaterThan(0);
    const values = rules.flatMap((r) => r.decls.filter((d) => d.prop === 'background-color').map((d) => d.value.trim()));
    expect(values).toContain('var(--accent-tint)');
  });

  it('the system accent sets an inline translucent selection colour and follows accent changes', async () => {
    /** Expects the inline tint to be the accent `r g b`, translucent. */
    const tintOf = (r: number, g: number, b: number) => {
      const tint = parseColor(inline('--accent-tint'));
      expect([tint.r, tint.g, tint.b].map((c) => Math.round(c * 255))).toEqual([r, g, b]);
      expect(tint.a).toBeGreaterThan(0);
      expect(tint.a).toBeLessThan(1);
    };
    await boot({ info: macInfo(255, 45, 85) });
    await waitFor(() => tintOf(255, 45, 85));

    await emitEvent('appearance://changed', { accent: { r: 52, g: 199, b: 89, a: 1 }, focus_ring: { r: 0, g: 122, b: 255, a: 1 } });
    await waitFor(() => tintOf(52, 199, 89));
  });

  it('no system appearance leaves the selection token default', async () => {
    await boot({ info: appInfo({ platform: 'windows', appearance: null }) });
    await waitFor(() => expect(document.documentElement.classList.contains('platform-windows')).toBe(true));
    expect(inline('--accent-tint')).toBe('');
  });
});

// ---------------------------------------------------------------- dialog size

describe('dialogs fit the viewport and scroll inside', () => {
  const modal = source('lib/components/common/Modal.svelte');
  const style = modal.match(/<style[^>]*>([\s\S]*?)<\/style>/)?.[1] ?? '';
  const rules = parseCss(style);

  function classRules(cls: string): Rule[] {
    return rules.filter((r) => r.at.length === 0 && selectors(r).includes(`.${cls}`));
  }

  function decl(rs: Rule[], prop: string): string | undefined {
    let v: string | undefined;
    for (const r of rs) for (const d of r.decls) if (d.prop === prop) v = d.value.trim();
    return v;
  }

  it('the dialog box is capped by the viewport height minus a token margin', () => {
    const tag = modal.match(/<div\b([^>]*\brole="dialog"[^>]*)>/)?.[1] ?? '';
    const cls = tag.match(/\bclass="([\w-]+)/)?.[1];
    expect(cls, 'dialog element has a class').toBeTruthy();
    const max = decl(classRules(cls!), 'max-block-size') ?? '';
    expect(max).toMatch(/100d?vh\s*-[^;]*var\(--[\w-]+\)/);
  });

  it('the content area scrolls on its own and keeps bottom padding from a token', () => {
    const cls = modal.match(/class="([\w-]+)"[^>]*>\s*\{@render children\(\)\}/)?.[1];
    expect(cls, 'content wrapper around children has a class').toBeTruthy();
    const rs = classRules(cls!);
    expect(decl(rs, 'overflow-y')).toBe('auto');
    expect(decl(rs, 'padding-block-end') ?? '').toMatch(/^var\(--[\w-]+\)$/);
  });
});

// ---------------------------------------------------------------- dialog initial focus

describe('dialogs open with focus on their content', () => {
  const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])';
  const isClose = (el: Element | null) => el?.getAttribute('aria-label') === tr('en', 'app-dialog-close');

  it('the close-dirty-tab confirmation focuses Cancel', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    const url = await screen.findByTestId('url-input');
    await typeInto(url, 'https://api.x/changed');
    await fireEvent.keyDown(url, { key: 'Enter' });
    await fireEvent.blur(url);
    await waitFor(() => expect(has(tab(ID.list), 'data-dirty')).toBe(true));

    closeActive();
    await screen.findByTestId('confirm-dialog');
    await waitFor(() => expect(document.activeElement).toBe(one('confirm-cancel')));
    expect(isClose(document.activeElement)).toBe(false);
  });

  it('settings focus the first control of the content, not the close button, and keep Tab inside', async () => {
    await bootWorkspace();
    await fireEvent.click(screen.getByRole('button', { name: tr('en', 'status-settings') }));
    const dialog = await screen.findByTestId('settings-screen');
    const controls = () => Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => !isClose(el));
    await waitFor(() => expect(controls().length).toBeGreaterThan(0));

    await waitFor(() => expect(document.activeElement).toBe(controls()[0]));
    expect(isClose(document.activeElement)).toBe(false);

    const all = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
    expect(all.length).toBeGreaterThan(1);
    const first = all[0];
    const last = all[all.length - 1];
    last.focus();
    press('Tab');
    expect(document.activeElement).toBe(first);
    first.focus();
    press('Tab', { shift: true });
    expect(document.activeElement).toBe(last);
  });
});

// ---------------------------------------------------------------- shared primitives (AC-31)

describe('request and response panes share one header row and one set of primitives', () => {
  const HEIGHT = ['block-size', 'min-block-size', 'max-block-size', 'height', 'min-height', 'max-height', 'padding', 'padding-block'];
  const localRules = (file: string) =>
    [...source(file).matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].flatMap((m) => parseCss(m[1]));

  it('the pane header row is sized by the pane-header token in base.css', () => {
    const rules = baseRules().filter((r) => r.at.length === 0 && selectors(r).some((s) => s.includes('.pane-header')));
    const values = rules.flatMap((r) => r.decls.filter((d) => d.prop === 'min-block-size').map((d) => d.value.trim()));
    expect(values).toEqual(['var(--h-pane)']);
  });

  it.each(['lib/components/editor/RequestEditor.svelte', 'lib/components/viewer/ResponseViewer.svelte'])(
    '%s does not resize its pane header',
    (file) => {
      const own = localRules(file).filter((r: Rule) => /\.pane-header|url-bar/.test(r.selector));
      expect(own.flatMap((r) => r.decls.filter((d) => HEIGHT.includes(d.prop)).map((d) => `${r.selector} ${d.prop}`))).toEqual([]);
    },
  );

  it('the URL bar and the response status line are both pane headers; status, time and size are pills', async () => {
    await bootWorkspace({ responseBody: '{"id": 1}' });
    await showResponse(ID.list, responseView());
    expect(one('url-bar')!.classList.contains('pane-header')).toBe(true);
    expect(one('status-badge')!.parentElement!.classList.contains('pane-header')).toBe(true);
    for (const id of ['status-badge', 'resp-time', 'resp-size']) {
      expect(one(id)?.classList.contains('pill'), id).toBe(true);
    }
  });

  it('the body view mode switch is the shared Segmented group', async () => {
    await bootWorkspace({ responseBody: '{"id": 1}' });
    await showResponse(ID.list, responseView());
    await reveal('response-body');
    const pretty = await screen.findByTestId('view-pretty');
    const group = pretty.parentElement!;
    expect(group.classList.contains('segmented')).toBe(true);
    expect(group.getAttribute('role')).toBe('group');
    expect(group.getAttribute('aria-label')).toBeTruthy();
    const pressed = [...group.querySelectorAll('button')].map((b) => b.getAttribute('aria-pressed'));
    expect(pressed.filter((p) => p === 'true')).toHaveLength(1);
    expect(pressed.every((p) => p === 'true' || p === 'false')).toBe(true);
  });
});
