<script lang="ts">
  import { COMMAND_IDS } from '../../commands';
  import { t } from '../../i18n';
  import { ariaKeyshortcuts, bindingLabel, effectiveBindings, type Overrides } from '../../shortcuts';
  import Modal from '../common/Modal.svelte';

  // Every command that has a shortcut under the user's overrides, with its keys.
  let { overrides = {}, onclose }: { overrides?: Overrides; onclose: () => void } = $props();

  const rows = $derived.by(() => {
    const effective = effectiveBindings(overrides);
    return COMMAND_IDS.flatMap((id) => {
      const bindings = effective.get(id) ?? [];
      return bindings.length > 0 ? [{ id, bindings }] : [];
    });
  });
</script>

<Modal title={t('app-cheatsheet-title')} testid="cheatsheet" {onclose}>
  <dl>
    {#each rows as row (row.id)}
      <div class="row" data-shortcut-id={row.id}>
        <dt>{t(`palette-cmd-${row.id}`)}</dt>
        <dd>
          {#each row.bindings as b, i (i)}<kbd aria-keyshortcuts={ariaKeyshortcuts(b)}>{bindingLabel(b)}</kbd>{/each}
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
