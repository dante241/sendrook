<script lang="ts">
  // Asks before moving the spec `spec` to the trash; a refusal of the engine is shown as an error card.
  import type { SpecEntry_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { deleteSpec } from '../../stores/apidesign';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Sheet from '../../ui/Sheet.svelte';

  let { spec, onclose }: { spec: SpecEntry_Serialize; onclose: () => void } = $props();

  let busy = $state(false);

  async function confirm() {
    busy = true;
    try {
      await deleteSpec(spec.path);
    } catch (e) {
      notify.error(errorInfo(e));
    }
    onclose();
  }
</script>

<Sheet titleKey="apidesign-spec-delete-title" width="sm" testid="spec-delete-sheet" {onclose}>
  <p class="msg">{t('apidesign-spec-delete-confirm', { name: spec.name })}</p>
  {#snippet footer()}
    <Button onclick={onclose}>{t('apidesign-spec-cancel')}</Button>
    <Button variant="danger" testid="spec-delete-ok" disabled={busy} onclick={() => void confirm()}>{t('apidesign-spec-delete')}</Button>
  {/snippet}
</Sheet>

<style>
  .msg {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
