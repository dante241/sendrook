<script lang="ts" generics="K extends string">
  // One level of section tabs (Params, Headers, Body…) in a bar, with an optional trailing area at the
  // end of the bar. One Tab stop (the active tab); arrows pick the previous / next tab with wrap,
  // Home / End the first / last, and focus follows.
  import { tick, type Snippet } from 'svelte';
  import { t } from '../i18n';
  import CountBadge from './CountBadge.svelte';

  interface Tab {
    key: K;
    labelKey: string;
    count?: number;
    testid: string;
    /** DOM id of the tab and id of the panel it controls, for a panel labelled by its tab. */
    id?: string;
    controls?: string;
    /** Test id of the count after the label. */
    countTestid?: string;
    /** The tab holds content: a dot after the label, named for screen readers. */
    dot?: boolean;
    /** Test id of the dot. */
    dotTestid?: string;
  }

  interface Props {
    tabs: readonly Tab[];
    active: K;
    testid: string;
    /** Accessible name of the tab list, already translated. */
    label?: string;
    trailing?: Snippet;
    /** One row that scrolls sideways when narrow (no scrollbar drawn), tabs keeping their full label. */
    scroll?: boolean;
    onchange?: (key: K) => void;
  }

  let { tabs, active = $bindable(), testid, label, trailing, scroll = false, onchange }: Props = $props();

  let list: HTMLDivElement;

  const STEP: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

  function pick(key: K) {
    if (key === active) return;
    active = key;
    onchange?.(key);
  }

  async function onkeydown(e: KeyboardEvent, at: number) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const n = tabs.length;
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : e.key in STEP ? (at + STEP[e.key] + n) % n : null;
    if (to === null) return;
    e.preventDefault();
    pick(tabs[to].key);
    await tick();
    list.querySelectorAll<HTMLElement>('[role="tab"]')[to]?.focus();
  }

  const stop = $derived(Math.max(0, tabs.findIndex((tab) => tab.key === active)));
</script>

<div class="bar tabsbar" data-testid={testid}>
  <div class={['utabs', scroll && 'scroll']} role="tablist" aria-label={label} bind:this={list}>
    {#each tabs as tab, i (tab.key)}
      <button
        type="button"
        role="tab"
        id={tab.id}
        aria-controls={tab.controls}
        class:on={tab.key === active}
        aria-selected={tab.key === active}
        tabindex={i === stop ? 0 : -1}
        data-testid={tab.testid}
        onclick={() => pick(tab.key)}
        onkeydown={(e) => onkeydown(e, i)}
      >
        {t(tab.labelKey)}<CountBadge count={tab.count ?? 0} testid={tab.countTestid} />{#if tab.dot}<span
            class="dot"
            data-testid={tab.dotTestid}
            aria-hidden="true"
          ></span><span class="visually-hidden">{' '}{t('editor-tab-has-content')}</span>{/if}
      </button>
    {/each}
  </div>
  {#if trailing}<span class="sp"></span>{@render trailing()}{/if}
</div>

<style>
  .dot {
    flex: none;
    inline-size: var(--s15);
    block-size: var(--s15);
    border-radius: var(--r-pill);
    background: var(--accent);
  }
</style>
