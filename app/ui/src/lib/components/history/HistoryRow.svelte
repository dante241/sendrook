<script lang="ts">
  import type { HistorySummary } from '../../bindings';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import { requestKindOf, workspace } from '../../stores/workspace';

  // One history entry in two lines: method, request name and time; then the preview and the status, or
  // the error code of a failed send, in the error colour from status 400 on.
  let { entry, time, selected, onpick }: { entry: HistorySummary; time: string; selected: boolean; onpick: () => void } =
    $props();

  const failed = $derived(entry.outcome === 'failed' || (entry.status ?? 0) >= 400);
  const status = $derived(entry.outcome === 'failed' ? (entry.error_code ?? '') : String(entry.status ?? ''));
</script>

<!-- The list owns the keyboard (↑/↓/Enter); a row is picked with the mouse. -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class={['row', 'hrow', selected && 'on']}
  id="history-{entry.id}"
  role="option"
  tabindex="-1"
  aria-selected={selected}
  data-testid="history-row"
  data-history-id={entry.id}
  title={entry.url}
  onclick={onpick}
>
  <div class="l1">
    <!-- The kind of the request as the tree knows it; a request gone from the tree keeps its method. -->
    <MethodBadge method={entry.method} kind={requestKindOf($workspace.tree, entry.request_id)} />
    <span class="name">{entry.request_name}</span>
    <span class="dim">{time}</span>
  </div>
  <div class={['l2', failed && 'err']}>
    <span class="prev" data-testid="history-row-preview">{entry.preview}</span><span class="sep">{' · '}</span><span
      class={['stat', failed && 'err']}
      data-testid="history-row-status">{status}</span
    >
  </div>
</div>

<style>
  .hrow {
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: var(--s05);
    padding-block-start: calc(var(--s1) * 1.5);
    block-size: var(--row-history);
  }
  .l1,
  .l2 {
    display: flex;
    align-items: center;
    min-inline-size: 0;
    white-space: nowrap;
  }
  /* The badge (line height 1) sits at the top of the line, the name and time on their own line height;
     the line is 17 px so the preview starts 25 px into the row, as on the artboard. */
  .l1 {
    align-items: flex-start;
    gap: calc(var(--s1) * 1.75);
    block-size: calc(var(--s1) * 4.25);
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: var(--fw-semibold);
  }
  /* The second line starts under the name: the method badge plus the gap. */
  .l2 {
    padding-inline-start: calc(var(--s1) * 11.75);
    font-family: var(--mono);
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  /* On the selected row the preview takes the selected text colour; an error keeps the error colour. */
  .hrow.on .l2 {
    color: inherit;
  }
  .hrow .l2.err {
    color: var(--err);
  }
  .prev {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sep,
  .stat {
    flex-shrink: 0;
    white-space: pre;
  }
</style>
