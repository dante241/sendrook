<script lang="ts">
  // The API Design sidebar: the workspace's spec files in `spec_list` order, the open one selected,
  // each with its error + warning count (the open spec's from its live lint); New Spec asks the
  // window for its name sheet, the row's context menu for Rename… and Move to Trash. With no spec
  // the list gives way to an empty state with New Spec.
  import type { SpecEntry_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { openContextMenu } from '../../native-menu';
  import { current, lint, openSpec, specs } from '../../stores/apidesign';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';

  interface Props {
    /** The first `spec_list` answered: an empty list before it is not "no specs yet". */
    loaded: boolean;
    onnew: () => void;
    onrename: (spec: SpecEntry_Serialize) => void;
    ondelete: (spec: SpecEntry_Serialize) => void;
  }

  let { loaded, onnew, onrename, ondelete }: Props = $props();

  function count(spec: SpecEntry_Serialize): number {
    const live = spec.path === $current?.path ? $lint : null;
    return live ? live.errors + live.warnings : spec.errors + spec.warnings;
  }

  function rowMenu(e: MouseEvent, spec: SpecEntry_Serialize) {
    void openContextMenu(e, [
      { id: 'spec-rename', label: t('apidesign-spec-rename'), action: () => onrename(spec) },
      { id: 'spec-delete', label: t('apidesign-spec-delete'), action: () => ondelete(spec) },
    ]);
  }
</script>

<nav class="lists" aria-label={t('apidesign-specs')} data-testid="apidesign-sidebar">
  <div class="sec">
    <span class="grow">{t('apidesign-specs')}</span>
    {#if $specs.length > 0}
      <span class="new">
        <Button variant="icon" size="sm" testid="spec-new" title={t('apidesign-spec-new')} onclick={onnew}>
          <Icon name="plus" size={12} />
        </Button>
      </span>
    {/if}
  </div>
  {#if $specs.length > 0}
    <div role="listbox" aria-label={t('apidesign-specs')} data-testid="spec-list">
      {#each $specs as spec (spec.path)}
        {@const on = spec.path === $current?.path}
        {@const n = count(spec)}
        <button
          type="button"
          role="option"
          class={['row', on && 'on']}
          aria-selected={on}
          title={spec.path}
          data-testid="spec-row"
          data-path={spec.path}
          onclick={() => void openSpec(spec.path)}
          oncontextmenu={(e) => rowMenu(e, spec)}
        >
          {#if on}
            <Icon name="file-text" size={15} />
          {:else}
            <span class="tile" aria-hidden="true"><Icon name="file-text" size={15} /></span>
          {/if}
          <span class="txt">{spec.name}</span>
          {#if n > 0}
            {@const label = t('apidesign-spec-count', { count: n })}
            <span class="n" data-testid="spec-row-count" title={label} aria-label={label}>{n}</span>
          {/if}
        </button>
      {/each}
    </div>
  {:else if loaded}
    <Empty side data-testid="spec-empty">
      <b>{t('apidesign-empty-title')}</b>
      <span>{t('apidesign-empty-body')}</span>
      {#snippet action()}
        <Button testid="spec-new" onclick={onnew}>{t('apidesign-spec-new')}</Button>
      {/snippet}
    </Empty>
  {/if}
</nav>

<style>
  /* The window's sidebar scrolls the specs together with the mock servers under them. */
  .lists {
    padding: 0 calc(var(--s1) * 2.5) var(--s2);
  }
  .grow {
    flex: 1;
    min-inline-size: 0;
  }
  /* The New Spec button overhangs its heading line, so the heading stands as tall as the others. */
  .new {
    display: flex;
    margin-block: calc(var(--s1) * -1.25);
  }
  .row {
    border: 0;
    background: transparent;
    font: inherit;
    text-align: start;
  }
  /* The artboard's selection: a solid accent row with on-accent text in medium weight, its icon without a tile. */
  .row.on {
    background: var(--accent);
    color: var(--fg-on-accent);
    font-weight: var(--fw-medium);
  }
  .txt {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .n {
    flex: none;
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
    color: var(--fg-2);
  }
  .row.on .n {
    color: inherit;
  }
</style>
