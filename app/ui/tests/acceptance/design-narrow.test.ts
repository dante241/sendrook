// Narrow window: the request sub-tab strip keeps every label whole and moves the tabs it has no room for
// into a More menu, the
// method control sizes to its content, long key-value text ends in an ellipsis with the full text as a
// tooltip, one shared count badge shows bare numbers in the request and the response, and the
// workspace "Start from" options form a one-column list. jsdom has no layout, so these read the DOM
// and the component style rules that apply to each element.

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { workspace } from '../../src/lib/stores/workspace';
import { parseCss, sourcesMatching, splitTop, source, type Decl, type Rule } from './design-css';
import {
  ID,
  boot,
  bootWorkspace,
  defaultRequests,
  installBrowserStubs,
  kv,
  one,
  openRequest,
  request,
  responseView,
  showAutoHeaders,
  showResponse,
  tr,
  userSettings,
  type Json,
} from './harness';

const REQ_TABS = ['params', 'auth', 'headers', 'body', 'settings'];
const TAB_LABELS: Record<string, string> = {
  params: 'editor-tab-params',
  auth: 'editor-tab-auth',
  headers: 'editor-tab-headers',
  body: 'editor-tab-body',
  settings: 'editor-tab-settings',
};

// ---------------------------------------------------------------- style rules applying to an element

/** Every rule the app ships: global stylesheets first, then each kit and screen component's `<style>` block. */
function styleRules(): Rule[] {
  const css = sourcesMatching(/^lib\/styles\/(tokens|base|components)\.css$/).flatMap(([, text]) => parseCss(text));
  const components = sourcesMatching(/^lib\/(ui|components)\/.+\.svelte$/).flatMap(([, text]) =>
    [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].flatMap((m) => parseCss(m[1])),
  );
  return [...css, ...components];
}

function matches(el: Element, selector: string): boolean {
  // Scoped component selectors are written without their hash; `:global(x)` applies as `x`.
  const plain = selector.replace(/:global\(([^)]*)\)/g, '$1').trim();
  try {
    return el.matches(plain);
  } catch {
    return false;
  }
}

/** Declarations of `rules` (outside at-rules) whose selector matches `el`, in source order. */
function declsFor(el: Element, rules: Rule[]): Decl[] {
  return rules.filter((r) => r.at.length === 0 && r.selector.split(',').some((s) => matches(el, s))).flatMap((r) => r.decls);
}

function last(decls: Decl[], prop: string): string | undefined {
  return decls.filter((d) => d.prop === prop).at(-1)?.value.trim();
}

/** A length or calc() width; `auto`, intrinsic keywords and percentages are not fixed. */
function fixedSize(value: string | undefined): boolean {
  if (value === undefined) return false;
  return !/^(auto|min-content|max-content|fit-content|[\d.]+%)$/.test(value);
}

function flexShrink(decls: Decl[]): string | undefined {
  const shrink = last(decls, 'flex-shrink');
  if (shrink !== undefined) return shrink;
  const flex = last(decls, 'flex');
  if (flex === 'none') return '0';
  const parts = flex?.split(/\s+/) ?? [];
  return parts.length >= 2 && /^\d/.test(parts[1]) ? parts[1] : undefined;
}

// ---------------------------------------------------------------- app helpers

function editor(): HTMLElement {
  const el = one('request-editor');
  if (!el) throw new Error('request-editor not rendered');
  return el;
}

function tablist(): HTMLElement {
  const el = editor().querySelector<HTMLElement>('[role="tablist"]');
  if (!el) throw new Error('request sub-tab strip not rendered');
  return el;
}

function withList(patch: Json): Record<string, Json> {
  return { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/users', patch) };
}

async function openList(patch: Json = {}, language = 'en') {
  await bootWorkspace({ requests: withList(patch), settings: userSettings({ language }) });
  await openRequest(ID.list, true);
  await waitFor(() => tablist(), { timeout: 3000 });
}

// ---------------------------------------------------------------- strip

/** Gives the request tab bar `bar` px and every tab and the More button `tab` px (jsdom has no layout). */
function narrow(bar: number, tab: number) {
  return vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    const width =
      el.dataset.testid === 'request-tabs' ? bar : el.getAttribute('role') === 'tab' || el.classList.contains('more') ? tab : 0;
    return new DOMRect(0, 0, width, 24);
  });
}

describe.each(['en', 'vi'])('request sub-tab strip (%s)', (language) => {
  it('is one row holding every section tab at its full label, none shrinking, wrapping or scrolling', async () => {
    await openList({}, language);
    const rules = styleRules();
    const strip = declsFor(tablist(), rules);
    expect(last(strip, 'overflow-x') ?? last(strip, 'overflow'), 'tablist overflow').toBe('hidden');
    expect(last(strip, 'flex-wrap') ?? 'nowrap', 'tablist flex-wrap').toBe('nowrap');

    for (const key of REQ_TABS) {
      const tab = one(`req-tab-${key}`);
      expect(tab && tablist().contains(tab), `req-tab-${key} in the strip`).toBe(true);
      expect(tab!.getAttribute('role')).toBe('tab');
      expect(tab!.textContent?.trim().startsWith(tr(language, TAB_LABELS[key])), `${key} label`).toBe(true);
      const own = declsFor(tab!, rules);
      expect(flexShrink(own), `req-tab-${key} flex-shrink`).toBe('0');
      expect(last(own, 'white-space'), `req-tab-${key} white-space`).toBe('nowrap');
    }
  });

  it('moves the tabs a narrow pane has no room for into More, where picking one opens its panel', async () => {
    const spy = narrow(340, 60);
    try {
      await openList({}, language);
      // 340px less the 60px More button leaves room for four 60px tabs.
      const out = () => [...tablist().querySelectorAll<HTMLElement>('[role="tab"].out')].map((el) => el.dataset.testid);
      await waitFor(() =>
        expect(out()).toEqual(['req-tab-scripts', 'req-tab-settings', 'req-tab-docs', 'req-tab-examples']),
      );
      const more = one('request-tabs-more')!;
      expect(more.textContent?.trim()).toBe(tr(language, 'ui-tabs-more'));
      await fireEvent.click(more);
      const items = [...document.querySelectorAll<HTMLElement>('[data-testid="request-tabs-more-menu"] [role="option"]')];
      expect(items.map((el) => el.textContent?.trim())).toEqual(
        ['scripts', 'settings', 'docs', 'examples'].map((k) => tr(language, `editor-tab-${k}`)),
      );
      await fireEvent.click(items[3]);
      await waitFor(() => expect(document.activeElement).toBe(one('req-tab-examples')));
      expect(one('req-tab-examples')!.classList.contains('out')).toBe(false);
      expect(one('req-tab-examples')!.getAttribute('aria-selected')).toBe('true');
    } finally {
      spy.mockRestore();
    }
  });
});

// ---------------------------------------------------------------- URL row

describe('URL row', () => {
  it('the URL field grows to take the rest of the row and its input fills it', async () => {
    await openList();
    const rules = styleRules();
    const field = declsFor(one('url-input')!.closest('.fld')!, rules);
    expect(last(field, 'flex')?.split(/\s+/)[0], 'url field flex-grow').toBe('1');
    expect(last(field, 'min-inline-size')).toBe('0');

    const url = declsFor(one('url-input')!, rules);
    expect(['1', '1 1 0', '1 1 0%']).toContain(last(url, 'flex'));
    expect(last(url, 'min-inline-size')).toBe('0');
  });
});

// ---------------------------------------------------------------- long key-value text

describe('long key-value text', () => {
  const PARAM = 'a_very_long_query_parameter_name_that_does_not_fit';
  const PARAM_VALUE = 'a-very-long-query-parameter-value-that-does-not-fit-in-a-narrow-pane';
  const HEADER = 'X-Very-Long-Header-Name-That-Does-Not-Fit';
  const HEADER_VALUE = 'a-very-long-header-value-that-does-not-fit-in-a-narrow-pane';

  it.each([
    ['params', PARAM, PARAM_VALUE],
    ['headers', HEADER, HEADER_VALUE],
  ])('%s key and value inputs end in an ellipsis and carry their full value as title', async (table, key, value) => {
    await openList({ params: [kv(PARAM, PARAM_VALUE)], headers: [kv(HEADER, HEADER_VALUE)] });
    await fireEvent.click(one(`req-tab-${table}`)!);
    const row = await waitFor(() => {
      const r = editor().querySelector<HTMLElement>(`[data-testid="kv-row"][data-key="${key}"]`);
      if (!r) throw new Error(`${table} row not rendered`);
      return r;
    });
    const rules = styleRules();
    for (const text of [key, value]) {
      const input = [...row.querySelectorAll<HTMLInputElement>('input')].find((i) => i.value === text);
      expect(input, text).toBeDefined();
      expect(input!.getAttribute('title'), `${text} title`).toBe(text);
      expect(last(declsFor(input!, rules), 'text-overflow'), `${text} text-overflow`).toBe('ellipsis');
    }
  });

  it('automatic header name and value cells truncate with an ellipsis and carry the full text as title', async () => {
    const name = 'X-Automatic-Header-With-A-Long-Name';
    const value = 'an-automatic-header-value-that-does-not-fit-in-a-narrow-pane';
    await bootWorkspace({ autoHeaders: [{ name, value, disabled: false, overridden: false }] });
    await openRequest(ID.list, true);
    await showAutoHeaders();
    const row = await waitFor(() => {
      const r = editor().querySelector<HTMLElement>(`[data-testid="auto-header-row"][data-name="${name}"]`);
      if (!r) throw new Error('automatic header row not rendered');
      return r;
    });
    const rules = styleRules();
    for (const text of [name, value]) {
      const cell = [...row.querySelectorAll<HTMLElement>('*')].find((el) => el.children.length === 0 && el.textContent?.trim() === text);
      expect(cell, text).toBeDefined();
      expect(cell!.getAttribute('title'), `${text} title`).toBe(text);
      const own = declsFor(cell!, rules);
      expect(last(own, 'overflow'), `${text} overflow`).toBe('hidden');
      expect(last(own, 'text-overflow'), `${text} text-overflow`).toBe('ellipsis');
      expect(last(own, 'white-space'), `${text} white-space`).toBe('nowrap');
    }
  });
});

// ---------------------------------------------------------------- count badge

describe('count badge', () => {
  const cookie = { name: 'sid', value: '1', domain: null, path: null, expires: null, max_age: null, secure: false, http_only: false, same_site: null };

  function responseTab(label: string): HTMLElement {
    const tab = [...one('response-viewer')!.querySelectorAll<HTMLElement>('[role="tab"]')].find((t) =>
      t.textContent?.trim().startsWith(tr('en', label)),
    );
    if (!tab) throw new Error(`response tab ${label} missing`);
    return tab;
  }

  it('is one shared component rendering a span.n with the bare number', () => {
    const src = source('lib/ui/CountBadge.svelte');
    expect(src).toMatch(/<span[^>]*class="n"/);
  });

  it('request sub-tabs and response Headers/Cookies tabs show the same badge with bare numbers', async () => {
    await bootWorkspace({ requests: withList({ headers: [kv('A', '1'), kv('B', '2')] }) });
    await showResponse(ID.list, responseView({ headers: [['A', '1'], ['B', '2'], ['C', '3']], cookies: [cookie] }));

    const requestBadge = await waitFor(() => {
      const el = one('req-tab-headers')?.querySelector<HTMLElement>('.n');
      if (!el) throw new Error('request headers badge missing');
      return el;
    });
    const headersBadge = responseTab('viewer-section-headers').querySelector<HTMLElement>('.n');
    const cookiesBadge = responseTab('viewer-section-cookies').querySelector<HTMLElement>('.n');
    expect(requestBadge.tagName).toBe('SPAN');
    expect(requestBadge.textContent?.trim()).toBe('2');
    expect(headersBadge?.textContent?.trim()).toBe('3');
    expect(cookiesBadge?.textContent?.trim()).toBe('1');
    const tabs = [one('req-tab-headers')!, responseTab('viewer-section-headers'), responseTab('viewer-section-cookies')];
    for (const tab of tabs) expect((tab.textContent ?? '').replace(/\s+/g, ' ').trim(), 'count without parentheses').not.toMatch(/[()]/);
    for (const badge of [requestBadge, headersBadge!, cookiesBadge!]) expect(badge.textContent?.trim()).toMatch(/^\d+$/);
    const classes = (el: Element) => [...el.classList].sort().join(' ');
    expect(classes(headersBadge!), 'response headers badge is the shared component').toBe(classes(requestBadge));
    expect(classes(cookiesBadge!), 'response cookies badge is the shared component').toBe(classes(requestBadge));
  });

  it('renders nothing for zero', async () => {
    await bootWorkspace({ requests: withList({ params: [] }) });
    await showResponse(ID.list, responseView({ cookies: [] }));
    await waitFor(() => tablist());
    expect(one('req-tab-params')!.querySelector('.n')).toBeNull();
    expect(responseTab('viewer-section-cookies').querySelector('.n')).toBeNull();
  });
});

// ---------------------------------------------------------------- workspace start

describe('workspace start options', () => {
  beforeEach(() => cleanup());

  it('"Start with" options wrap onto more rows when narrow and their labels are never shortened', async () => {
    // No workspace open and none to reopen: Welcome, whose New Workspace… opens the sheet with the templates.
    workspace.reset();
    await boot({ settings: userSettings({ recent_workspaces: [] }) });
    const create = await waitFor(() => {
      const b = one('welcome-new');
      if (!b) throw new Error('welcome-new not rendered');
      return b;
    });
    await fireEvent.click(create);
    await waitFor(() => expect(one('ws-template-demo')).not.toBeNull());

    const empty = one('ws-template-empty')!;
    const demo = one('ws-template-demo')!;
    expect(empty).not.toBeNull();
    expect(demo).not.toBeNull();
    let group: HTMLElement | null = empty.parentElement;
    while (group && !group.contains(demo)) group = group.parentElement;
    expect(group).not.toBeNull();

    // The template cards are kit classes (`.tpl-grid`, `.tpl`): their rules live in components.css.
    const rules = [...styleRules(), ...sourcesMatching(/^lib\/styles\/components\.css$/).flatMap(([, text]) => parseCss(text))];
    const own = declsFor(group!, rules);
    const display = last(own, 'display') ?? '';
    const columns = last(own, 'grid-template-columns') ?? '';
    const wrapsGrid = /grid/.test(display) && (/auto-(fit|fill)/.test(columns) || splitTop(columns, ' ').filter(Boolean).length <= 1);
    const column = /flex/.test(display) && (/^column/.test(last(own, 'flex-direction') ?? '') || last(own, 'flex-wrap') === 'wrap');
    expect(wrapsGrid || column, `options group display=${display} grid-template-columns=${columns} flex-direction=${last(own, 'flex-direction')}`).toBe(true);

    for (const option of [empty, demo]) {
      // The icon tile is a fixed-size picture, not a label.
      const labels = Array.from(option.querySelectorAll<HTMLElement>('*')).filter((el) => !el.closest('.tile'));
      for (const el of [option, ...labels]) {
        const decls = declsFor(el, rules);
        const label = `${option.dataset.testid} ${el === option ? '' : el.tagName.toLowerCase()}`;
        expect(last(decls, 'text-overflow'), `${label} text-overflow`).not.toBe('ellipsis');
        for (const prop of ['inline-size', 'width']) expect(fixedSize(last(decls, prop)), `${label} ${prop}: ${last(decls, prop)}`).toBe(false);
      }
    }
  });
});
