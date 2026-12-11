// `VirtualList` with a fixed row height and with a per-item height (group headers shorter than
// rows): slot positions are prefix sums, the track spans every item, the rendered window keeps
// its overscan, and `scrollToIndex` brings the asked item into the viewport.

import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import VirtualList from './VirtualList.svelte';

type Any = any;

const OVERSCAN = 8;
/** The viewport height the list assumes when the DOM has no layout (jsdom). */
const VIEW = 800;
const ROW = 44;
const HEADER = 26;

interface Item {
  header: boolean;
  label: string;
}

const row = createRawSnippet<[Item, number]>((item, index) => ({
  render: () => `<span data-index="${index()}">${item().label}</span>`,
}));

/** Every 5th item is a group header. */
const ITEMS: Item[] = Array.from({ length: 500 }, (_, i) => ({ header: i % 5 === 0, label: `item ${i}` }));
const heightOf = (item: Item) => (item.header ? HEADER : ROW);
const tops = ITEMS.reduce<number[]>((acc, item, i) => [...acc, i === 0 ? 0 : acc[i - 1] + heightOf(ITEMS[i - 1])], []);
const TOTAL = tops[ITEMS.length - 1] + heightOf(ITEMS[ITEMS.length - 1]);

let mounted: Record<string, Any> | null = null;
let target: HTMLElement;

function setup(props: Record<string, unknown>) {
  target = document.createElement('div');
  document.body.appendChild(target);
  mounted = mount(VirtualList as Any, { target, props: { row, ...props } });
  flushSync();
  return mounted;
}

afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target?.remove();
});

const viewport = () => target.querySelector<HTMLElement>('.viewport')!;
const track = () => target.querySelector<HTMLElement>('.track')!;
const slots = () => Array.from(target.querySelectorAll<HTMLElement>('.slot'));
const indexOf = (slot: HTMLElement) => Number(slot.querySelector<HTMLElement>('[data-index]')!.dataset.index);
const slotFor = (index: number) => slots().find((s) => indexOf(s) === index);
const rendered = () => slots().map(indexOf).sort((a, b) => a - b);

/** The indices a window at `scrollTop` must render: rows meeting the viewport, ± overscan. */
function expectedWindow(scrollTop: number) {
  const bottoms = tops.map((top, i) => top + heightOf(ITEMS[i]));
  const start = Math.max(0, bottoms.filter((b) => b <= scrollTop).length - OVERSCAN);
  const end = Math.min(ITEMS.length, tops.filter((t) => t < scrollTop + VIEW).length + OVERSCAN);
  return Array.from({ length: end - start }, (_, i) => start + i);
}

describe('VirtualList with a fixed row height', () => {
  it('places row i at i × height and sizes the track to every row', () => {
    const items = ITEMS.slice(0, 100);
    setup({ items, rowHeight: ROW });
    expect(track().style.blockSize).toBe(`${items.length * ROW}px`);
    for (const slot of slots()) {
      const i = indexOf(slot);
      expect(slot.style.insetBlockStart).toBe(`${i * ROW}px`);
      expect(slot.style.blockSize).toBe(`${ROW}px`);
    }
    expect(rendered()).toEqual(Array.from({ length: Math.ceil(VIEW / ROW) + OVERSCAN }, (_, i) => i));
  });

  it('scrollToIndex scrolls down just enough to show the row, and back up to its top', () => {
    const list = setup({ items: ITEMS, rowHeight: ROW });
    list.scrollToIndex(60);
    flushSync();
    expect(viewport().scrollTop).toBe(61 * ROW - VIEW);
    expect(slotFor(60)).toBeDefined();
    list.scrollToIndex(3);
    flushSync();
    expect(viewport().scrollTop).toBe(3 * ROW);
  });
});

describe('VirtualList with a per-item row height', () => {
  it('ac15_l: slot i starts at the sum of the heights before it and has its own height', () => {
    setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    expect(slots().length).toBeGreaterThan(0);
    for (const slot of slots()) {
      const i = indexOf(slot);
      expect(slot.style.insetBlockStart).toBe(`${tops[i]}px`);
      expect(slot.style.blockSize).toBe(`${heightOf(ITEMS[i])}px`);
    }
  });

  it('ac15_l: the track spans the total of every item height', () => {
    setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    expect(track().style.blockSize).toBe(`${TOTAL}px`);
  });

  it('ac15_l: the height function receives the item and its index', () => {
    const seen = new Map<number, Item>();
    setup({
      items: ITEMS,
      rowHeight: (item: Item, index: number) => {
        seen.set(index, item);
        return heightOf(item);
      },
    });
    expect(seen.get(0)).toBe(ITEMS[0]);
    expect(seen.get(7)).toBe(ITEMS[7]);
  });

  it('ac15_l: the rendered window covers the viewport plus the same overscan', () => {
    setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    expect(rendered()).toEqual(expectedWindow(0));
  });

  it('ac15_l: scrollToIndex brings a far item fully into view by its real offset', () => {
    const list = setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    const far = 301; // a row (not a header) deep in the list
    list.scrollToIndex(far);
    flushSync();
    const top = viewport().scrollTop;
    expect(top).toBe(tops[far] + heightOf(ITEMS[far]) - VIEW);
    expect(slotFor(far)?.style.insetBlockStart).toBe(`${tops[far]}px`);
    expect(rendered()).toEqual(expectedWindow(top));
  });

  it('ac15_l: scrollToIndex upward aligns the item to the top of the viewport', () => {
    const list = setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    list.scrollToIndex(400);
    flushSync();
    list.scrollToIndex(250); // a group header
    flushSync();
    expect(viewport().scrollTop).toBe(tops[250]);
    expect(slotFor(250)).toBeDefined();
    expect(rendered()).toEqual(expectedWindow(tops[250]));
  });

  it('ac15_l: scrollToIndex on an already visible item does not scroll', () => {
    const list = setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item) });
    list.scrollToIndex(4);
    flushSync();
    expect(viewport().scrollTop).toBe(0);
  });

  it('keeps the focused item in the DOM when it lies outside the window', () => {
    setup({ items: ITEMS, rowHeight: (item: Item) => heightOf(item), keep: 450 });
    expect(slotFor(450)?.style.insetBlockStart).toBe(`${tops[450]}px`);
  });
});
