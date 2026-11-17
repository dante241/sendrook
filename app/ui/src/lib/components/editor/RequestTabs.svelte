<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import CountBadge from '../common/CountBadge.svelte';
  import { REQUEST_TABS, wheelScroll, type RequestTab } from './request-tabs';

  // Tab strip of the request pane: one roving tab stop, arrows wrap, Home/End jump. Tabs with a
  // count of enabled rows show it after the label; a zero count shows nothing. Tabs in `filled`
  // (Body, Docs) show a dot when the request has that content, named for screen readers.
  let {
    selected,
    counts,
    filled = {},
    tabId,
    panelId,
    onselect,
  }: {
    selected: RequestTab;
    counts: Partial<Record<RequestTab, number>>;
    filled?: Partial<Record<RequestTab, boolean>>;
    /** DOM id of the tab for `key`. */
    tabId: (key: RequestTab) => string;
    panelId: string;
    onselect: (key: RequestTab) => void;
  } = $props();

  const LABELS: Record<RequestTab, string> = {
    params: 'editor-tab-params',
    headers: 'editor-tab-headers',
    body: 'editor-tab-body',
    settings: 'editor-tab-settings',
    docs: 'editor-tab-docs',
    examples: 'editor-tab-examples',
  };

  const buttons: Partial<Record<RequestTab, HTMLButtonElement>> = $state({});

  async function onKey(e: KeyboardEvent) {
    const at = REQUEST_TABS.indexOf(selected);
    const n = REQUEST_TABS.length;
    const next =
      e.key === 'ArrowRight' ? REQUEST_TABS[(at + 1) % n]
      : e.key === 'ArrowLeft' ? REQUEST_TABS[(at - 1 + n) % n]
      : e.key === 'Home' ? REQUEST_TABS[0]
      : e.key === 'End' ? REQUEST_TABS[n - 1]
      : null;
    if (!next) return;
    e.preventDefault();
    onselect(next);
    await tick();
    buttons[next]?.focus();
  }
</script>

<div
  class="tabs"
  role="tablist"
  aria-label={t('editor-tabs-label')}
  tabindex="-1"
  onkeydown={onKey}
  {@attach (strip: HTMLElement) => {
    // Not passive: the wheel is consumed only when the strip actually scrolls.
    const onWheel = (e: WheelEvent) => wheelScroll(strip, e);
    strip.addEventListener('wheel', onWheel, { passive: false });
    return () => strip.removeEventListener('wheel', onWheel);
  }}
>
  {#each REQUEST_TABS as key (key)}
    {@const count = counts[key] ?? 0}
    <button
      type="button"
      role="tab"
      id={tabId(key)}
      data-testid="req-tab-{key}"
      aria-selected={selected === key}
      aria-controls={panelId}
      tabindex={selected === key ? 0 : -1}
      bind:this={buttons[key]}
      onclick={() => onselect(key)}
      onfocus={(e) => e.currentTarget.scrollIntoView({ block: 'nearest', inline: 'nearest' })}
    >
      {t(LABELS[key])}<CountBadge {count} testid="req-tab-count" />{#if filled[key]}<span
          class="dot"
          data-testid="req-tab-dot"
          aria-hidden="true"
        ></span><span class="visually-hidden">{' '}{t('editor-tab-has-content')}</span>{/if}
    </button>
  {/each}
</div>

<style>
  /* One row that scrolls sideways when the pane is narrow (wheel, trackpad, or focus), with no
     scrollbar drawn over the labels. The bottom rule is a background so the active tab's underline
     paints over it rather than being clipped by the scroll box. */
  .tabs {
    display: flex;
    flex-wrap: nowrap;
    flex-shrink: 0;
    gap: var(--space-2);
    padding-inline: var(--space-4);
    background: linear-gradient(var(--color-border), var(--color-border)) bottom / 100% var(--border-width) no-repeat;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  button {
    position: relative;
    flex-shrink: 0;
    padding: var(--space-3) var(--space-4);
    border: 0;
    border-block-end: calc(var(--border-width) * 2) solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
    white-space: nowrap;
    transition: color var(--duration-fast) var(--ease-out);
  }
  button:hover {
    color: var(--color-text);
  }
  button[aria-selected='true'] {
    border-block-end-color: var(--color-accent);
    color: var(--color-text);
  }
  /* Small accent mark after the label: the tab holds content (a body, a description). */
  .dot {
    display: inline-block;
    inline-size: var(--space-3);
    block-size: var(--space-3);
    margin-inline-start: var(--space-3);
    border-radius: var(--radius-round);
    background: var(--color-accent);
    vertical-align: middle;
  }
  .visually-hidden {
    position: absolute;
    inline-size: var(--border-width);
    block-size: var(--border-width);
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
