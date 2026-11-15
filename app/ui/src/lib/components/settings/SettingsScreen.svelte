<script lang="ts">
  import { t } from '../../i18n';
  import Modal from '../common/Modal.svelte';

  // Region entry: the settings screen. Empty until the settings screen is built.
  let { onclose }: { onclose: () => void } = $props();
</script>

<Modal title={t('app-settings-title')} testid="settings-screen" {onclose}>
  <div class="settings"></div>
</Modal>
