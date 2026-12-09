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
    margin-inline-start: var(--s15);
    padding-inline: var(--s1);
    border-radius: var(--r-pill);
    background: var(--bg-3);
    color: var(--fg-2);
    font-size: var(--fs-small);
    font-weight: var(--fw-regular);
    font-variant-numeric: tabular-nums;
    vertical-align: baseline;
  }
</style>
