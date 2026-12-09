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
    gap: var(--s4);
    padding-block: var(--s15);
    border-block-end: 1px solid var(--sep);
  }
  .row:last-child {
    border-block-end: 0;
  }
  dd {
    display: flex;
    gap: var(--s15);
    margin: 0;
  }
  kbd {
    padding: var(--s05) var(--s15);
    border: 1px solid var(--sep);
    border-block-end-width: calc(var(--hairline) * 2);
    border-radius: var(--r-xs);
    background: var(--bg-2);
    font-family: inherit;
    font-size: var(--fs-chrome);
  }
</style>
