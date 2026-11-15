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
    gap: 1rem;
    padding-block: 0.375rem;
    border-block-end: 1px solid var(--border);
  }
  .row:last-child {
    border-block-end: 0;
  }
  dd {
    display: flex;
    gap: 0.375rem;
    margin: 0;
  }
  kbd {
    padding: 0.0625rem 0.375rem;
    border: 1px solid var(--border);
    border-block-end-width: 2px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    font-family: inherit;
    font-size: 0.8125rem;
  }
</style>
