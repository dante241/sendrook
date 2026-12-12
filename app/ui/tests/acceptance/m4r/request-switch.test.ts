// Switching requests and editing the method: the window never scrolls as a whole (D71), a switch replaces
// the pane in one go with no empty editor in between (D72), the tree indents a child one level and sizes
// its method column to the longest label (D73), and the method is the draft's, in its colour, on the
// sidebar row, the tab, the selected row and the method picker (D74).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { one, openRequest, row } from '../harness';
import { parseCss, type Rule } from '../design-css';
import { lockDocumentScroll } from '../../../src/lib/scroll-lock';
import { ID, Tokens, bootShop, calledTimes, choose, comboOptions, componentsSheet, find, mustRead, settle, shopRequests } from './helpers';

type Json = any;

const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];
const METHOD_CLASS: Record<string, string> = { GET: 'get', POST: 'post', PUT: 'put', PATCH: 'patch', DELETE: 'del', HEAD: 'head', OPTIONS: 'options' };

/** The declarations of `prop` in the rules of `sheet` whose selector list holds `selector` exactly. */
function decl(sheet: Rule[], selector: string, prop: string): string[] {
  return sheet
    .filter((r) => r.at.length === 0 && r.selector.split(',').map((s) => s.trim()).includes(selector))
    .flatMap((r) => r.decls.filter((d) => d.prop === prop).map((d) => d.value.trim()));
}

/** The `<style>` block of a Svelte component, parsed. */
const componentSheet = (path: string): Rule[] => parseCss(/<style>([\s\S]*)<\/style>/.exec(mustRead(path))?.[1] ?? '');

const primaryPane = () => document.querySelector<HTMLElement>('[data-testid="request-pane"][data-pane="primary"]');

describe('the window never scrolls as a whole', () => {
  it('holds the document to the viewport and clips the window frame and the panes around the scrollers', () => {
    const base = parseCss(mustRead('app/ui/src/lib/styles/base.css'));
    for (const el of ['html', 'body']) {
      expect(decl(base, el, 'overflow'), el).toContain('hidden');
      expect(decl(base, el, 'overscroll-behavior'), el).toContain('none');
      expect(decl(base, el, 'block-size'), el).toContain('100%');
    }
    const app = componentSheet('app/ui/src/App.svelte');
    expect(decl(app, '.win', 'position')).toEqual(['fixed']);
    expect(decl(app, '.win', 'inset')).toEqual(['0']);
    // `hidden` is still a scroll container that focus and scrollIntoView move; `clip` is not.
    expect(decl(app, '.win', 'overflow')).toEqual(['clip']);
    expect(decl(app, '.request-pane', 'overflow')).toEqual(['clip']);
    expect(decl(componentSheet('app/ui/src/lib/components/layout/SplitPane.svelte'), '.pane', 'overflow')).toEqual(['clip']);
    expect(decl(componentSheet('app/ui/src/lib/components/body/BodyEditor.svelte'), '.code', 'overflow')).toEqual(['clip']);
    const side = decl(componentsSheet(), '.side', 'overflow');
    expect(side.length).toBeGreaterThan(0);
    expect(side).not.toContain('hidden');
    expect(side.at(-1)).toBe('clip');
  });

  it('takes back a scroll of the document made from script (a focus reaching past the panes)', () => {
    const win = Object.assign(new EventTarget(), { scrollX: 0, scrollY: 0 }) as unknown as Window;
    const scrollTo = vi.fn((x: number, y: number) => Object.assign(win, { scrollX: x, scrollY: y }));
    Object.assign(win, { scrollTo });
    const undo = lockDocumentScroll(win);
    Object.assign(win, { scrollY: 21 });
    win.dispatchEvent(new Event('scroll'));
    expect([win.scrollX, win.scrollY]).toEqual([0, 0]);
    // A scroll event at the origin (the reset's own) does not scroll again.
    win.dispatchEvent(new Event('scroll'));
    expect(scrollTo).toHaveBeenCalledTimes(1);
    undo();
    Object.assign(win, { scrollY: 21 });
    win.dispatchEvent(new Event('scroll'));
    expect(win.scrollY).toBe(21);
  });
});

describe('switching requests', () => {
  it('replaces the pane in one go: the URL bar and section tabs are filled in every state in between, never empty', async () => {
    const requests = shopRequests();
    await bootShop();
    await openRequest(ID.list, true);
    await waitFor(() => expect((one('url-input', primaryPane()!) as HTMLInputElement | null)?.value).toContain('/users'));
    // The engine answers after a few milliseconds, as over Tauri IPC.
    const internals = (window as Json).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    internals.invoke = async (cmd: string, ...rest: unknown[]) => {
      if (cmd === 'request_get') await new Promise((r) => setTimeout(r, 25));
      return invoke(cmd, ...rest);
    };
    const states: string[] = [];
    const record = () => {
      const pane = primaryPane();
      const url = (one('url-input', pane ?? document) as HTMLInputElement | null)?.value ?? '';
      const tabs = pane?.querySelectorAll('[data-testid="request-tabs"] [role="tab"]').length ?? 0;
      const method = one('method-select', pane ?? document)?.dataset.value ?? '';
      states.push(`${method} ${url} ${tabs}`);
    };
    const observer = new MutationObserver(record);
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
    try {
      await fireEvent.click(await row(ID.login));
      await waitFor(() => expect((one('url-input', primaryPane()!) as HTMLInputElement | null)?.value).toBe(requests[ID.login].url));
      await settle(60);
    } finally {
      observer.disconnect();
      internals.invoke = invoke;
    }
    expect(states.length).toBeGreaterThan(0);
    // Each state shows one whole request: the list (before) or the login (after), never a blank editor.
    for (const s of states) expect(s, states.join('\n')).toMatch(/^(GET \S*\/users\S* [1-9]\d*|POST \S*\/login [1-9]\d*)$/);
    expect(states.at(-1)).toMatch(/^POST /);
  });
});

describe('sidebar tree', () => {
  it('indents a child one level (16 px) from its folder and sizes the method column to the longest label', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const folder = await row(ID.auth);
    const child = await row(ID.login);
    const pad = (el: HTMLElement) => el.style.paddingInlineStart.replace(/\s+/g, ' ');
    const depth = (el: HTMLElement) => Number(el.getAttribute('aria-level')) - 1;
    expect(depth(child)).toBe(depth(folder) + 1);
    expect(pad(child)).toBe(`calc(var(--s1) * 2.5 + ${depth(child)} * var(--indent-tree))`);
    expect(pad(folder)).toBe(`calc(var(--s1) * 2.5 + ${depth(folder)} * var(--indent-tree))`);
    const tokens = new Tokens({ theme: 'light' });
    expect(tokens.value('--indent-tree')).toBe('1rem');
    // The column holds 5 monospace characters: every badge label fits it (DELETE and OPTIONS are shortened).
    expect(decl(componentsSheet(), '.side-tree .meth', 'width')).toEqual(['var(--w-meth-tree)']);
    expect(tokens.raw('--w-meth-tree')).toBe('calc(5ch + 5 * var(--ls-meth) + var(--s05))');
    const select = await find('method-select');
    for (const m of METHODS) {
      await choose(select, m);
      const badge = await waitFor(() => {
        const b = document.querySelector(`[data-testid="tree-row"][data-id="${ID.list}"] .meth`);
        expect(b?.classList.contains(`m-${METHOD_CLASS[m]}`), m).toBe(true);
        return b!;
      });
      expect(badge.textContent!.trim().length, m).toBeLessThanOrEqual(5);
    }
  });
});

describe('method colour', () => {
  it("shows the draft's method on its sidebar row and tab as soon as it changes, before any save", async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await choose(await find('method-select'), 'DELETE');
    await waitFor(() => {
      const badge = document.querySelector(`[data-testid="tree-row"][data-id="${ID.list}"] .meth`);
      expect(badge?.textContent?.trim()).toBe('DEL');
      expect(badge?.classList.contains('m-del')).toBe(true);
    });
    const tab = document.querySelector<HTMLElement>(`[data-testid="tab"][data-request-id="${ID.list}"]`)!;
    await waitFor(() => {
      const badge = one('tab-method', tab);
      expect(badge?.textContent?.trim()).toBe('DEL');
      expect(badge?.classList.contains('m-del')).toBe(true);
    });
    expect((await row(ID.list)).dataset.method).toBe('DELETE');
    await calledTimes('request_save', 0);
  });

  it('keeps the method colour on a selected row and the active tab, mixed toward black (white in dark) to 4.5:1', async () => {
    const sheet = componentsSheet();
    for (const m of Object.values(METHOD_CLASS)) {
      for (const sel of [`.row.on .m-${m}`, `.row.multi .m-${m}`, `.tab.on .m-${m}`]) {
        expect(decl(sheet, sel, 'color'), sel).toEqual([`color-mix(in srgb, var(--m-${m}) var(--sel-meth-mix), var(--sel-meth-toward))`]);
      }
    }
    // The rule that gives a selected row's text the selected colour leaves the method badge out.
    const inherit = sheet.filter((r) => r.decls.some((d) => d.prop === 'color' && d.value.startsWith('inherit')) && /\.row\.on\b/.test(r.selector));
    expect(inherit.length).toBeGreaterThan(0);
    for (const r of inherit) if (/\.row\.on\s+span/.test(r.selector)) expect(r.selector).toMatch(/\.row\.on\s+span:not\([^)]*\.meth/);
    expect(sheet.filter((r) => /\.(row|tab)\.on\s+\.meth\b/.test(r.selector) && r.decls.some((d) => d.prop === 'color'))).toEqual([]);
    // On the page: the current row's badge keeps its method class.
    await bootShop();
    await openRequest(ID.login, true);
    const current = await row(ID.login);
    await waitFor(() => expect(current.classList.contains('on')).toBe(true));
    expect(current.querySelector('.meth')?.classList.contains('m-post')).toBe(true);
  });

  it('draws each item of the method picker in its method colour, the current one checked', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const options = await comboOptions(await find('method-select'));
    for (const m of METHODS) {
      const option = options.find((o) => o.dataset.testid === `method-select-option-${m}`);
      expect(option?.classList.contains(`m-${METHOD_CLASS[m]}`), m).toBe(true);
      expect(option?.querySelector('.mck svg') !== null, m).toBe(m === 'GET');
    }
    // Each class paints its method token.
    const sheet = componentsSheet();
    for (const m of Object.values(METHOD_CLASS)) expect(decl(sheet, `.m-${m}`, 'color'), m).toEqual([`var(--m-${m})`]);
  });
});
