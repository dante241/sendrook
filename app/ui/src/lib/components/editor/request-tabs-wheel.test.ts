import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { Request_Serialize } from '../../bindings';
import { formatViolation, parseCss, source, sourcesMatching, violations, type Decl, type Rule } from '../../../../tests/acceptance/design-css';
import RequestEditor from './RequestEditor.svelte';

// Body and settings panels are covered elsewhere; the strip is what is tested here.
vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const REQ = '01HXREQTABSWHEEL0000000R1';

const request: Request_Serialize = {
  id: REQ,
  name: 'Request',
  method: 'GET',
  url: 'https://api.x/users',
  params: [],
  path_params: [],
  headers: [],
  body: { type: 'none' },
};

// ---------------------------------------------------------------- style rules applying to an element

/**
 * Every rule the app ships: global stylesheets first, then each kit and screen component's `<style>` block.
 * `kit: false` keeps the screens' own rules only.
 */
function styleRules({ kit = true } = {}): Rule[] {
  const css = kit ? sourcesMatching(/^lib\/styles\/(tokens|base|components)\.css$/).flatMap(([, text]) => parseCss(text)) : [];
  const components = sourcesMatching(kit ? /^lib\/(ui|components)\/.+\.svelte$/ : /^lib\/components\/.+\.svelte$/).flatMap(([, text]) =>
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

function declsFor(el: Element, rules: Rule[]): Decl[] {
  return rules.filter((r) => r.at.length === 0 && r.selector.split(',').some((s) => matches(el, s))).flatMap((r) => r.decls);
}

function last(decls: Decl[], prop: string): string | undefined {
  return decls.filter((d) => d.prop === prop).at(-1)?.value.trim();
}

// ---------------------------------------------------------------- strip

function tablist(): HTMLElement {
  const el = document.querySelector<HTMLElement>('[data-testid="request-editor"] [role="tablist"]');
  if (!el) throw new Error('request sub-tab strip not rendered');
  return el;
}

async function mount() {
  mockCommands({ request_get: () => ({ request, dirty: false, conflict: null }), request_auto_headers: () => [] } as never);
  render(RequestEditor, { id: REQ });
  await waitFor(() => tablist());
}

/**
 * Gives the strip a layout jsdom lacks: `scrollWidth` x `clientWidth`, and a `scrollLeft` that
 * `scrollLeft =`, `scrollBy` and `scrollTo` all move (clamped like a browser does).
 */
function layout(el: HTMLElement, scrollWidth: number, clientWidth: number, start = 0) {
  let left = start;
  const set = (v: number) => {
    left = Math.max(0, Math.min(scrollWidth - clientWidth, v));
  };
  const leftOf = (a: unknown, b?: unknown) =>
    typeof a === 'object' && a !== null ? (a as { left?: number }).left : typeof a === 'number' ? a : b === undefined ? undefined : Number(a);
  Object.defineProperty(el, 'scrollWidth', { configurable: true, get: () => scrollWidth });
  Object.defineProperty(el, 'clientWidth', { configurable: true, get: () => clientWidth });
  Object.defineProperty(el, 'scrollLeft', { configurable: true, get: () => left, set });
  Object.defineProperty(el, 'scrollBy', {
    configurable: true,
    value: (a?: unknown, b?: unknown) => {
      const dx = leftOf(a, b);
      if (dx !== undefined) set(left + dx);
    },
  });
  Object.defineProperty(el, 'scrollTo', {
    configurable: true,
    value: (a?: unknown, b?: unknown) => {
      const x = leftOf(a, b);
      if (x !== undefined) set(x);
    },
  });
}

/** Dispatches a wheel event over a tab of the strip; returns whether it was default-prevented. */
function wheel(deltaY: number, deltaX = 0): boolean {
  const over = tablist().querySelector<HTMLElement>('[role="tab"]') ?? tablist();
  const event = new WheelEvent('wheel', { deltaX, deltaY, deltaMode: 0, bubbles: true, cancelable: true });
  over.dispatchEvent(event);
  return event.defaultPrevented;
}

beforeEach(() => cleanup());
afterEach(() => cleanup());

describe('request sub-tab strip scrollbar', () => {
  it('hides its scrollbar while still scrolling sideways', async () => {
    await mount();
    const rules = styleRules();
    const own = declsFor(tablist(), rules);
    expect(last(own, 'overflow-x') ?? last(own, 'overflow')?.split(/\s+/)[0], 'overflow-x').toBe('auto');
    expect(last(own, 'scrollbar-width'), 'scrollbar-width').toBe('none');

    const webkitHidden = rules.some(
      (r) =>
        r.at.length === 0 &&
        r.selector.split(',').some((s) => {
          if (!/::-webkit-scrollbar(?![-\w])/.test(s)) return false;
          const base = s.replace(/::-webkit-scrollbar(:[\w-]+)*/g, '').trim();
          return base !== '' && matches(tablist(), base);
        }) &&
        r.decls.some((d) => d.prop === 'display' && d.value.trim() === 'none'),
    );
    expect(webkitHidden, '::-webkit-scrollbar { display: none } for the strip').toBe(true);
  });
});

describe('request sub-tab strip block size', () => {
  it('reserves or subtracts no scrollbar space, and the strip never takes the tabs\' vertical padding away', async () => {
    await mount();
    const rules = styleRules();
    const tabs = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(tabs).toHaveLength(7);
    for (const el of [tablist(), ...tabs]) {
      const own = declsFor(el, rules);
      const name = el.dataset.testid ?? 'tablist';
      for (const prop of ['block-size', 'height', 'max-block-size', 'max-height', 'min-block-size', 'min-height']) {
        const v = last(own, prop);
        if (v !== undefined) expect(v, `${name} ${prop}`).not.toMatch(/scrollbar|gutter/i);
      }
      expect(last(own, 'scrollbar-gutter') ?? 'auto', `${name} scrollbar-gutter`).toBe('auto');
    }
    // The kit's tab capsule has a fixed height with inline padding only; the strip adds no zero padding of its own.
    const screen = styleRules({ kit: false });
    for (const tab of tabs) {
      const own = declsFor(tab, screen);
      const shorthand = last(own, 'padding')?.split(/\s+/);
      const block = [
        shorthand?.[0],
        shorthand ? (shorthand[2] ?? shorthand[0]) : undefined,
        last(own, 'padding-block')?.split(/\s+/)[0],
        last(own, 'padding-block')?.split(/\s+/).at(-1),
        last(own, 'padding-block-start'),
        last(own, 'padding-block-end'),
        last(own, 'padding-top'),
        last(own, 'padding-bottom'),
      ].filter((v): v is string => v !== undefined);
      expect(block.filter((v) => /^0(px|rem|em)?$/.test(v)), `${tab.dataset.testid} vertical padding`).toEqual([]);
    }
  });
});

describe('request sub-tab focus', () => {
  it('scrolls a tab into view when it gets focus by click or ArrowRight', async () => {
    await mount();
    const spy = vi.spyOn(Element.prototype, 'scrollIntoView');
    const scrolled = (el: Element) =>
      spy.mock.contexts.some((ctx, i) => {
        const arg = spy.mock.calls[i][0] as { block?: string; inline?: string } | undefined;
        return ctx === el && arg?.block === 'nearest' && arg?.inline === 'nearest';
      });
    try {
      const tabs = [...tablist().querySelectorAll<HTMLElement>('[role="tab"]')];
      for (const tab of tabs) {
        spy.mockClear();
        tab.focus();
        await fireEvent.click(tab);
        await waitFor(() => expect(scrolled(tab), `click ${tab.dataset.testid}`).toBe(true));
      }
      tabs[0].focus();
      await fireEvent.click(tabs[0]);
      for (const tab of tabs.slice(1)) {
        spy.mockClear();
        await fireEvent.keyDown(document.activeElement as HTMLElement, { key: 'ArrowRight' });
        await waitFor(() => expect(document.activeElement).toBe(tab));
        await waitFor(() => expect(scrolled(tab), `ArrowRight to ${tab.dataset.testid}`).toBe(true));
      }
    } finally {
      spy.mockRestore();
    }
  });
});

describe('request sub-tab strip wheel', () => {
  it('turns a vertical wheel into sideways scrolling and consumes it', async () => {
    await mount();
    layout(tablist(), 1000, 300);
    expect(wheel(120)).toBe(true);
    await waitFor(() => expect(tablist().scrollLeft).toBe(120));
    expect(wheel(-50)).toBe(true);
    await waitFor(() => expect(tablist().scrollLeft).toBe(70));
  });

  it('leaves the wheel to the page when the strip cannot scroll that way', async () => {
    await mount();
    layout(tablist(), 1000, 300, 0);
    expect(wheel(-40), 'already at the start').toBe(false);
    expect(tablist().scrollLeft).toBe(0);

    layout(tablist(), 1000, 300, 700);
    expect(wheel(40), 'already at the end').toBe(false);
    expect(tablist().scrollLeft).toBe(700);

    layout(tablist(), 300, 300, 0);
    expect(wheel(40), 'nothing to scroll').toBe(false);
    expect(wheel(-40), 'nothing to scroll').toBe(false);
    expect(tablist().scrollLeft).toBe(0);
  });

  it('leaves a horizontal wheel to the browser', async () => {
    await mount();
    layout(tablist(), 1000, 300, 100);
    expect(wheel(0, 30)).toBe(false);
    expect(wheel(40, 10)).toBe(false);
    expect(tablist().scrollLeft).toBe(100);
  });
});

describe('request sub-tab strip styles', () => {
  it('use tokens only, with no hard-coded style', () => {
    const file = 'lib/components/editor/RequestTabs.svelte';
    expect(violations(file, source(file)).map(formatViolation)).toEqual([]);
  });
});
