<script lang="ts">
  // Sync Collection: the open spec's sync plan into a collection; `onclose` closes the sheet.
  import { t } from '../../i18n';
  import Sheet from '../../ui/Sheet.svelte';

  let { onclose }: { onclose: () => void } = $props();
</script>

<Sheet title={t('apidesign-sync')} testid="spec-sync-sheet" {onclose}>
  <div></div>
</Sheet>
