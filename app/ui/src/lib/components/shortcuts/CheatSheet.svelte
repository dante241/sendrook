<script lang="ts">
  import { t } from '../../i18n';
  import { comboLabel, SHORTCUTS } from '../../shortcuts';
  import Modal from '../common/Modal.svelte';

  // Region entry: every registered shortcut with its keys.
  let { onclose }: { onclose: () => void } = $props();
</script>

<Modal title={t('app-cheatsheet-title')} testid="cheatsheet" {onclose}>
  <dl>
    {#each SHORTCUTS as shortcut (shortcut.id)}
      <div class="row" data-shortcut-id={shortcut.id}>
        <dt>{t(`shortcuts-${shortcut.id}`)}</dt>
        <dd>
          {#each shortcut.combos as combo, i (i)}<kbd>{comboLabel(combo)}</kbd>{/each}
        </dd>
      </div>
    {/each}
  </dl>
</Modal>

<style>
  dl {
    margin: 0;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: var(--space-6);
    padding-block: var(--space-3);
    border-block-end: 1px solid var(--color-border);
  }
  .row:last-child {
    border-block-end: 0;
  }
  dd {
    display: flex;
    gap: var(--space-3);
    margin: 0;
  }
  kbd {
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--color-border);
    border-block-end-width: calc(var(--border-width) * 2);
    border-radius: var(--radius-sm);
    background: var(--color-surface);
    font-family: inherit;
    font-size: var(--font-size-chrome);
  }
</style>
