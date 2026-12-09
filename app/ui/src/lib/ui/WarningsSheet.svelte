<script lang="ts">
  // The warnings an action left (an import, a delete), each translated by its `code` + `args`.
  import type { Diagnostic } from '../bindings';
  import { t, tCode } from '../i18n';
  import Button from './Button.svelte';
  import Sheet from './Sheet.svelte';

  let { warnings, onclose }: { warnings: Diagnostic[]; onclose: () => void } = $props();
</script>

<Sheet title={t('notify-warnings', { count: warnings.length })} width="md" {onclose} testid="warnings-sheet">
  <ul class="selectable">
    {#each warnings as w, i (i)}
      <li data-code={w.code}>{tCode(w.code, w.args)}</li>
    {/each}
  </ul>
  {#snippet footer()}
    <Button variant="default" onclick={onclose}>{t('notify-close')}</Button>
  {/snippet}
</Sheet>

<style>
  ul {
    margin: 0;
    padding-inline-start: var(--s4);
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    overflow-wrap: anywhere;
  }
</style>
