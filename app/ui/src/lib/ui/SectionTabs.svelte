<script lang="ts" generics="K extends string">
  // One level of section tabs (Params, Headers, Body…) in a bar, with an optional trailing area at the
  // end of the bar. One Tab stop (the active tab); arrows pick the previous / next tab with wrap,
  // Home / End the first / last, and focus follows. With `overflow`, the tabs the bar has no room for
  // move into a More menu after the row (the active tab always stays in the row), so no label is cut.
  // Labels never carry a row count, so switching requests never moves them; a tab that can hold content
  // keeps the room of its content ring whether or not the ring shows.
  import { tick, untrack, type Snippet } from 'svelte';
  import { t } from '../i18n';
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import type { MenuItem } from './menu';
  import { fitTabs } from './section-tabs';

  interface Tab {
    key: K;
    labelKey: string;
    /** A result tally such as `2/3` (hidden when empty); only for a tab at the end of the row. */
    count?: string;
    /** The tally reads as a failure (error colour). */
    countTone?: 'err';
    testid: string;
    /** DOM id of the tab and id of the panel it controls, for a panel labelled by its tab. */
    id?: string;
    controls?: string;
    /** Test id of the count after the label. */
    countTestid?: string;
    /** The tab holds content: a small ring after the label, named for screen readers. A tab that can hold
     *  content passes `false` when it holds none: the ring's room stays, empty. */
    dot?: boolean;
    /** Test id of the content ring. */
    dotTestid?: string;
  }

  interface Props {
    tabs: readonly Tab[];
    active: K;
    testid: string;
    /** Accessible name of the tab list, already translated. */
    label?: string;
    trailing?: Snippet;
    /** Tabs that do not fit move into a More menu instead of being cut. */
    overflow?: boolean;
    onchange?: (key: K) => void;
  }

  let { tabs, active = $bindable(), testid, label, trailing, overflow = false, onchange }: Props = $props();

  let bar: HTMLDivElement;
  let list: HTMLDivElement;
  let moreEl = $state<HTMLElement>();

  const STEP: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

  function pick(key: K) {
    if (key === active) return;
    active = key;
    onchange?.(key);
  }

  async function focusTab(at: number) {
    await tick();
    list.querySelectorAll<HTMLElement>('[role="tab"]')[at]?.focus();
  }

  async function onkeydown(e: KeyboardEvent, at: number) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const n = tabs.length;
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : e.key in STEP ? (at + STEP[e.key] + n) % n : null;
    if (to === null) return;
    e.preventDefault();
    pick(tabs[to].key);
    await focusTab(to);
  }

  const stop = $derived(Math.max(0, tabs.findIndex((tab) => tab.key === active)));

  // --- fitting: full widths of the tabs and the room the bar leaves them, measured on every resize ---

  let widths = $state<number[]>([]);
  let gap = $state(0);
  let room = $state(Infinity);
  let more = $state(0);

  const px = (value: string) => parseFloat(value) || 0;
  const width = (el: Element) => el.getBoundingClientRect().width;

  function measure() {
    const bs = getComputedStyle(bar);
    const barGap = px(bs.columnGap);
    // Everything else in the bar keeps its width; the spacer takes what is left, so only its gap counts.
    const others = [...bar.children].filter((el) => el !== list && el !== moreEl);
    const used = others.reduce((sum, el) => sum + barGap + (el.classList.contains('sp') ? 0 : width(el)), 0);
    const next = [...list.querySelectorAll('[role="tab"]')].map(width);
    room = width(bar) - px(bs.paddingLeft) - px(bs.paddingRight) - used;
    more = moreEl ? width(moreEl) + barGap : 0;
    gap = px(getComputedStyle(list).columnGap);
    const last = untrack(() => widths);
    if (next.length !== last.length || next.some((w, i) => w !== last[i])) widths = next;
  }

  $effect(() => {
    if (!overflow) return;
    // Tabs come and go (response sections) and change width with their label and count.
    void tabs.map((tab) => tab.key).join();
    const observer = new ResizeObserver(() => measure());
    for (const el of [bar, ...bar.children, ...list.children]) if (!el.classList.contains('sp')) observer.observe(el);
    measure();
    return () => observer.disconnect();
  });

  const shown = $derived(
    overflow && widths.length === tabs.length ? new Set(fitTabs(widths, gap, room, more, stop)) : null,
  );
  const hidden = $derived(shown ? tabs.filter((_, i) => !shown.has(i)) : []);

  // --- the More menu: the hidden tabs, picked by click or by arrows and Enter on its button ---

  type MoreItem = MenuItem & { key: K };
  let open = $state(false);
  let highlight = $state(-1);
  const menuId = $derived(`${testid}-more-menu`);
  const items = $derived<MoreItem[]>(
    hidden.map((tab) => ({ id: `${testid}-more-${tab.key}`, key: tab.key, label: t(tab.labelKey), testid: `${tab.testid}-more` })),
  );

  $effect(() => {
    if (items.length === 0) open = false;
  });

  function toggle() {
    open = !open;
    highlight = -1;
  }

  function choose(item: MoreItem) {
    open = false;
    const at = tabs.findIndex((tab) => tab.key === item.key);
    pick(item.key);
    void focusTab(at);
  }

  function onMoreKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.preventDefault();
      open = false;
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) {
        open = true;
        highlight = e.key === 'ArrowDown' ? 0 : items.length - 1;
        return;
      }
      const next = e.key === 'ArrowDown' ? highlight + 1 : (highlight < 0 ? items.length : highlight) - 1;
      highlight = (next + items.length) % items.length;
    } else if ((e.key === 'Enter' || e.key === ' ') && open && highlight >= 0) {
      e.preventDefault();
      choose(items[highlight]);
    }
  }

  function onWindowPointer(e: PointerEvent) {
    if (open && !moreEl?.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={onWindowPointer} />

<div class="bar tabsbar" data-testid={testid} bind:this={bar}>
  <div class={['utabs', overflow && 'fit']} role="tablist" aria-label={label} bind:this={list}>
    {#each tabs as tab, i (tab.key)}
      <button
        type="button"
        role="tab"
        id={tab.id}
        aria-controls={tab.controls}
        class:on={tab.key === active}
        class:out={shown !== null && !shown.has(i)}
        aria-selected={tab.key === active}
        tabindex={i === stop ? 0 : -1}
        data-testid={tab.testid}
        onclick={() => pick(tab.key)}
        onkeydown={(e) => onkeydown(e, i)}
      >
        {t(tab.labelKey)}{#if tab.count}<span class={['n', tab.countTone]} data-testid={tab.countTestid}>{tab.count}</span
          >{/if}{#if tab.dot}<span class="has" data-testid={tab.dotTestid} aria-hidden="true"></span><span class="visually-hidden"
            >{' '}{t('editor-tab-has-content')}</span
          >{:else if tab.dot === false}<span class="has off" aria-hidden="true"></span>{/if}
      </button>
    {/each}
  </div>
  {#if overflow}
    <!-- Laid out even with nothing to hold (hidden then), so the room it needs is known. -->
    <span class={['more', items.length === 0 && 'out']} bind:this={moreEl}>
      <button
        type="button"
        class="more-btn"
        data-testid="{testid}-more"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-activedescendant={open && highlight >= 0 ? items[highlight]?.id : undefined}
        tabindex={items.length === 0 ? -1 : 0}
        onclick={toggle}
        onkeydown={onMoreKey}
      >
        {t('ui-tabs-more')}<Icon name="chevron-down" size={10} />
      </button>
      {#if open}
        <div class="more-menu" id={menuId}>
          <Menu inline {items} active={highlight} label={t('ui-tabs-more-label')} testid="{testid}-more-menu" onpick={choose} />
        </div>
      {/if}
    </span>
  {/if}
  {#if trailing}<span class="sp"></span>{@render trailing()}{/if}
</div>

<style>
  /* A failing count keeps the error colour on the selected tab too (which otherwise inherits its colour). */
  button .n.err {
    color: var(--err);
  }
  /* Has content: a small hollow ring in a muted colour, a different shape from the unsaved dot of a request tab. */
  .has {
    flex: none;
    box-sizing: border-box;
    inline-size: var(--s15);
    block-size: var(--s15);
    border: calc(var(--s05) * 0.75) solid var(--fg-3);
    border-radius: var(--r-pill);
  }
  .has.off {
    visibility: hidden;
  }
  /* The More button reads as one more tab; its menu drops below it, aligned to its start. */
  .more {
    position: relative;
    display: flex;
    flex: none;
  }
  .more.out {
    position: absolute;
    visibility: hidden;
  }
  .more-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--s1);
    block-size: var(--h-md);
    padding: 0 calc(var(--s1) * 2.5);
    border-radius: var(--r-pill);
    font-size: var(--fs-tab);
    color: var(--fg-2);
    white-space: nowrap;
  }
  .more-btn:hover,
  .more-btn[aria-expanded='true'] {
    color: var(--fg);
    background: var(--fill-1);
  }
  .more-menu {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-start: 0;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
</style>
