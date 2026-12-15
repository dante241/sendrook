// A row of section tabs that has no room for all of them: the tabs that do not fit move into a More
// menu after the row (picked by mouse or keyboard), the active tab always stays in the row, and a row
// with room shows every tab and no More button. jsdom has no layout, so element widths are given.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import SectionTabs from './SectionTabs.svelte';
import { fitTabs } from './section-tabs';
import { t } from '../i18n';

const KEYS = ['params', 'auth', 'headers', 'body', 'settings', 'docs', 'examples'] as const;
type Key = (typeof KEYS)[number];
const TABS = KEYS.map((key) => ({ key, labelKey: `editor-tab-${key}`, testid: `t-${key}` }));

const TAB = 60;
const MORE = 50;
let barWidth = 300;

beforeEach(() => {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    const width = el.dataset.testid === 'row' ? barWidth : el.getAttribute('role') === 'tab' ? TAB : el.classList.contains('more') ? MORE : 0;
    return new DOMRect(0, 0, width, 24);
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const tab = (key: Key) => document.querySelector<HTMLElement>(`[data-testid="t-${key}"]`)!;
const inRow = () => KEYS.filter((key) => !tab(key).classList.contains('out'));
const more = () => document.querySelector<HTMLButtonElement>('[data-testid="row-more"]')!;
const options = () => [...document.querySelectorAll<HTMLElement>('[data-testid="row-more-menu"] [role="option"]')];

function mountRow(active: Key = 'params', width = 300) {
  barWidth = width;
  const onchange = vi.fn();
  render(SectionTabs, { tabs: TABS, active, testid: 'row', label: 'Parts', overflow: true, onchange });
  return onchange;
}

describe('fitTabs', () => {
  const widths = [60, 60, 60, 60, 60];

  it('shows every tab when they fit, even with no room left for More', () => {
    expect(fitTabs(widths, 2, 308, 50, 0)).toEqual([0, 1, 2, 3, 4]);
  });

  it('one pixel short: keeps the leading tabs that fit beside More', () => {
    expect(fitTabs(widths, 2, 307, 50, 0)).toEqual([0, 1, 2, 3]);
  });

  it('keeps a trailing active tab in the row, giving up a leading one for it', () => {
    expect(fitTabs(widths, 0, 230, 50, 4)).toEqual([0, 1, 4]);
  });

  it('shows the active tab alone when nothing else fits', () => {
    expect(fitTabs(widths, 0, 40, 50, 2)).toEqual([2]);
  });
});

describe('SectionTabs overflow', () => {
  it('moves the tabs that do not fit into a More menu and keeps the rest in the row', async () => {
    mountRow();
    // 300px: More takes 50, four 60px tabs fit in the remaining 250.
    await waitFor(() => expect(inRow()).toEqual(['params', 'auth', 'headers', 'body']));
    expect(more().closest('.more')!.classList.contains('out')).toBe(false);
    expect(more().tabIndex).toBe(0);
    expect(more().getAttribute('aria-haspopup')).toBe('listbox');
    expect(more().getAttribute('aria-expanded')).toBe('false');
  });

  it('with room for every tab draws no More button and hides none', async () => {
    mountRow('params', 1000);
    await waitFor(() => expect(inRow()).toEqual([...KEYS]));
    expect(more().closest('.more')!.classList.contains('out')).toBe(true);
    expect(more().tabIndex).toBe(-1);
  });

  it('a click on More lists the hidden tabs; picking one selects it, brings it into the row and focuses it', async () => {
    const onchange = mountRow();
    await waitFor(() => expect(inRow()).toHaveLength(4));
    await fireEvent.click(more());
    expect(more().getAttribute('aria-expanded')).toBe('true');
    expect(options().map((o) => o.textContent?.trim())).toEqual(['settings', 'docs', 'examples'].map((k) => tab(k as Key).textContent?.trim()));

    await fireEvent.click(options()[1]);
    expect(onchange).toHaveBeenCalledWith('docs');
    await waitFor(() => expect(document.activeElement).toBe(tab('docs')));
    expect(tab('docs').classList.contains('out')).toBe(false);
    expect(tab('docs').getAttribute('aria-selected')).toBe('true');
    expect(inRow()).toEqual(['params', 'auth', 'headers', 'docs']);
    expect(options()).toEqual([]);
  });

  it('opens with ArrowDown, moves with the arrows, picks with Enter and closes with Escape', async () => {
    const onchange = mountRow();
    await waitFor(() => expect(inRow()).toHaveLength(4));
    more().focus();
    await fireEvent.keyDown(more(), { key: 'ArrowDown' });
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(more().getAttribute('aria-activedescendant')).toBe(options()[0].id);
    await fireEvent.keyDown(more(), { key: 'Escape' });
    await waitFor(() => expect(options()).toEqual([]));
    expect(document.activeElement).toBe(more());

    await fireEvent.keyDown(more(), { key: 'ArrowDown' });
    await fireEvent.keyDown(more(), { key: 'ArrowDown' });
    await fireEvent.keyDown(more(), { key: 'ArrowDown' });
    await fireEvent.keyDown(more(), { key: 'ArrowUp' });
    expect(more().getAttribute('aria-activedescendant')).toBe(options()[1].id);
    await fireEvent.keyDown(more(), { key: 'Enter' });
    expect(onchange).toHaveBeenCalledWith('docs');
    await waitFor(() => expect(document.activeElement).toBe(tab('docs')));
  });

  it('ArrowRight from the last tab in the row reaches a hidden tab, which comes into the row with focus', async () => {
    mountRow('body');
    await waitFor(() => expect(inRow()).toEqual(['params', 'auth', 'headers', 'body']));
    tab('body').focus();
    await fireEvent.keyDown(tab('body'), { key: 'ArrowRight' });
    await waitFor(() => expect(document.activeElement).toBe(tab('settings')));
    expect(inRow()).toEqual(['params', 'auth', 'headers', 'settings']);
    await fireEvent.keyDown(tab('settings'), { key: 'End' });
    await waitFor(() => expect(document.activeElement).toBe(tab('examples')));
    expect(inRow()).toContain('examples');
  });
});

describe('SectionTabs content marker', () => {
  it('marks a tab holding content with the content ring (class has), not the unsaved dot class, and keeps the room of an empty one', () => {
    const tabs = [
      { key: 'params', labelKey: 'editor-tab-params', testid: 't-params' },
      { key: 'body', labelKey: 'editor-tab-body', testid: 't-body', dot: true, dotTestid: 'has-body' },
      { key: 'docs', labelKey: 'editor-tab-docs', testid: 't-docs', dot: false, dotTestid: 'has-docs' },
    ] as const;
    render(SectionTabs, { tabs, active: 'params', testid: 'row', label: 'Parts' });
    const ring = document.querySelector<HTMLElement>('[data-testid="has-body"]')!;
    expect(ring.classList.contains('has')).toBe(true);
    expect(ring.classList.contains('dot')).toBe(false);
    expect(ring.getAttribute('aria-hidden')).toBe('true');
    expect(tab('body').textContent).toContain(t('editor-tab-has-content'));
    // An empty tab keeps the ring's room (hidden) and says nothing.
    const room = tab('docs').querySelector<HTMLElement>('.has.off')!;
    expect(room).not.toBeNull();
    expect(tab('docs').textContent).not.toContain(t('editor-tab-has-content'));
    expect(tab('params').querySelector('.has')).toBeNull();
  });
});
