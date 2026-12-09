<script lang="ts">
  import type { OAuth2Flow_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import Modal from '../common/Modal.svelte';

  // OAuth2 device code sign-in: the code to type on the provider's page and a button opening that
  // page in the browser. Closing the dialog cancels the sign-in (`oncancel`).
  let { flow, oncancel }: { flow: OAuth2Flow_Serialize; oncancel: () => void } = $props();

  async function open() {
    if (!flow.verification_uri) return;
    try {
      await ipc.call('app_open_link', { url: flow.verification_uri });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }
</script>

<Modal title={t('auth-device-title')} testid="oauth2-device-dialog" onclose={oncancel}>
  <div class="body">
    <p>{t('auth-device-instructions')}</p>
    <code class="code" data-testid="oauth2-device-code" aria-label={t('auth-device-code-label')}>{flow.user_code ?? ''}</code>
    {#if flow.verification_uri}<span class="uri" data-selectable>{flow.verification_uri}</span>{/if}
    <p class="waiting" role="status">{t('auth-oauth2-waiting')}</p>
  </div>
  {#snippet footer()}
    <button type="button" data-testid="oauth2-device-cancel" onclick={oncancel}>{t('auth-device-cancel')}</button>
    <button type="button" class="primary" data-testid="oauth2-device-open" disabled={!flow.verification_uri} onclick={open}>
      {t('auth-device-open')}
    </button>
  {/snippet}
</Modal>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--s2);
  }
  p {
    margin: 0;
  }
  .code {
    padding: var(--s15) var(--s3);
    border-radius: var(--r-sm);
    background: var(--bg-3);
    font-family: var(--editor-font);
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
    user-select: all;
  }
  .uri {
    font-family: var(--editor-font);
    color: var(--link);
    word-break: break-all;
  }
  .waiting {
    color: var(--fg-2);
  }
</style>
