<!-- The automatic headers of a request, folded under one row at the end of its headers table (KvTable's
     `extraRows`); each row's checkbox turns that header off or back on through `onchange`. -->
<script lang="ts">
  import type { AutoHeader_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import Icon from '../../ui/Icon.svelte';

  let {
    id,
    rows,
    describe,
    disabled,
    open = $bindable(false),
    onchange,
  }: {
    /** Id of the folded body, named by the toggle's `aria-controls`. */
    id: string;
    rows: AutoHeader_Serialize[];
    /** The table shows a Description column. */
    describe: boolean;
    /** Names of the automatic headers turned off on the request. */
    disabled: string[];
    open?: boolean;
    /** The new list of turned-off names after a row's checkbox changed. */
    onchange: (disabled: string[]) => void;
  } = $props();

  function toggle(name: string) {
    const same = (n: string) => n.toLowerCase() === name.toLowerCase();
    onchange(disabled.some(same) ? disabled.filter((n) => !same(n)) : [...disabled, name]);
  }
</script>

{#if rows.length > 0}
  <tbody class="auto" {id} aria-label={t('editor-auto-headers')}>
    <tr class="auto-toggle-row">
      <td colspan={describe ? 5 : 4}>
        <button
          type="button"
          class="auto-toggle"
          data-testid="auto-headers-toggle"
          aria-expanded={open}
          aria-controls={id}
          onclick={() => (open = !open)}
        >
          <Icon name="chevron-right" size={12} />
          {t('editor-auto-headers-toggle', { count: rows.length })}
        </button>
      </td>
    </tr>
    {#if open}
      {#each rows as h (h.name)}
        <tr
          class="auto-row"
          data-testid="auto-header-row"
          data-name={h.name}
          data-disabled={h.disabled || undefined}
          data-overridden={h.overridden || undefined}
          title={h.overridden ? t('editor-auto-overridden', { name: h.name }) : t('editor-auto-hint')}
        >
          <td class="cc">
            <input
              type="checkbox"
              checked={!h.disabled}
              aria-label={t('editor-auto-toggle', { name: h.name })}
              onchange={() => toggle(h.name)}
            />
          </td>
          <td class="mono name" title={h.name}>{h.name}</td>
          <td class="mono value" title={h.value ?? t('editor-auto-computed')}>
            {h.value ?? t('editor-auto-computed')}{#if h.overridden}<span class="tag-note">{t('editor-auto-overridden-tag')}</span>{/if}
          </td>
          {#if describe}<td></td>{/if}
          <td class="dim">{t('editor-from-auto')}</td>
        </tr>
      {/each}
    {/if}
  </tbody>
{/if}

<style>
  .auto-toggle-row td {
    padding: 0;
  }
  .auto-toggle {
    display: inline-flex;
    gap: var(--s1);
    align-items: center;
    padding: 0 var(--s2);
    border: 0;
    background: transparent;
    color: var(--fg-2);
    font-size: var(--fs-small);
    transition: color var(--fast) var(--ease);
  }
  .auto-toggle:hover {
    color: var(--fg);
  }
  .auto-toggle :global(svg) {
    transition: transform var(--fast) var(--ease);
  }
  .auto-toggle[aria-expanded='true'] :global(svg) {
    transform: rotate(90deg);
  }
  .auto-row td {
    color: var(--fg-2);
  }
  .auto-row .name,
  .auto-row .value {
    overflow: hidden;
    font-family: var(--mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .auto-row input {
    margin: 0;
    accent-color: var(--accent);
  }
  .auto-row[data-disabled] .name,
  .auto-row[data-disabled] .value,
  .auto-row[data-overridden] .value {
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--fg-2), transparent 40%);
  }
  .tag-note {
    margin-inline-start: var(--s2);
    font-family: var(--font);
  }
</style>
