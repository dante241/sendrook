<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import CountBadge from '../common/CountBadge.svelte';
  import { REQUEST_TABS, type RequestTab } from './request-tabs';

  // Tab strip of the request pane: one roving tab stop, arrows wrap, Home/End jump. Tabs with a
  // count of enabled rows show it after the label; a zero count shows nothing.
  let {
    selected,
    counts,
    tabId,
    panelId,
    onselect,
  }: {
    selected: RequestTab;
    counts: Partial<Record<RequestTab, number>>;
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

<div class="tabs" role="tablist" aria-label={t('editor-tabs-label')} tabindex="-1" onkeydown={onKey}>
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
      {t(LABELS[key])}<CountBadge {count} testid="req-tab-count" />
    </button>
  {/each}
</div>

<style>
  /* One row that scrolls sideways when the pane is narrow; a thin scrollbar shows there is more. */
  .tabs {
    display: flex;
    flex-wrap: nowrap;
    flex-shrink: 0;
    gap: var(--space-2);
    padding-inline: var(--space-4);
    border-block-end: var(--border-width) solid var(--color-border);
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: thin;
  }
  button {
    flex-shrink: 0;
    padding: var(--space-3) var(--space-4);
    border: 0;
    border-block-end: calc(var(--border-width) * 2) solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
    white-space: nowrap;
    transition: color var(--duration-fast) ease-out;
  }
  button:hover {
    color: var(--color-text);
  }
  button[aria-selected='true'] {
    border-block-end-color: var(--color-accent);
    color: var(--color-text);
  }
</style>
