<script lang="ts">
  import { t } from '../../i18n';

  // Count shown after a tab label (request sub-tabs, response tabs): the bare number, muted;
  // nothing for zero.
  let { count, testid }: { count: number; testid?: string } = $props();
</script>

{#if count > 0}<span class="count-badge" data-testid={testid}>{t('editor-tab-count', { count })}</span>{/if}

<style>
  .count-badge {
    display: inline-block;
    margin-inline-start: var(--space-3);
    padding-inline: var(--space-2);
    border-radius: var(--radius-round);
    background: var(--color-surface-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
    font-weight: var(--font-weight-regular);
    font-variant-numeric: tabular-nums;
    vertical-align: baseline;
  }
</style>
