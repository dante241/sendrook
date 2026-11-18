<script module lang="ts">
  import { mount, unmount } from 'svelte';
  import SecretUnlockDialog from './SecretUnlockDialog.svelte';

  /** The unlock already being asked for: a second caller waits for the same answer. */
  let asking: Promise<boolean> | null = null;

  /**
   * Asks for the secret store's passphrase in a dialog of its own and unlocks the store: resolves
   * `true` once it is unlocked, `false` when the user cancels. The passphrase is never kept.
   */
  export function unlockSecrets(): Promise<boolean> {
    asking ??= new Promise((resolve) => {
      const dialog = mount(SecretUnlockDialog, {
        target: document.body,
        props: {
          onclose: (unlocked: boolean) => {
            void unmount(dialog);
            asking = null;
            resolve(unlocked);
          },
        },
      });
    });
    return asking;
  }
</script>

<script lang="ts">
  import type { ErrorInfo } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { secrets } from '../../stores/secrets';
  import Modal from '../common/Modal.svelte';

  // The secret store is locked: asks for its passphrase and unlocks it. A wrong passphrase is
  // reported here and the dialog stays open; `onclose` says whether the store got unlocked.
  let { onclose }: { onclose: (unlocked: boolean) => void } = $props();

  let passphrase = $state('');
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);

  function close(unlocked: boolean) {
    passphrase = '';
    onclose(unlocked);
  }

  async function submit(e?: SubmitEvent) {
    e?.preventDefault();
    if (busy) return;
    busy = true;
    error = null;
    try {
      await secrets.unlock(passphrase);
      close(true);
    } catch (err) {
      error = errorInfo(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={t('secrets-unlock-title')} testid="secret-unlock-dialog" onclose={() => close(false)}>
  <form onsubmit={submit}>
    <p class="hint">{t('secrets-unlock-hint')}</p>
    <label>
      <span>{t('secrets-passphrase')}</span>
      <input
        type="password"
        data-testid="secret-passphrase"
        bind:value={passphrase}
        autocomplete="off"
        spellcheck="false"
        aria-invalid={error !== null}
      />
    </label>
    {#if error}
      <p class="error" role="alert">{tCode(error.code, { message: error.message, ...error.detail })}</p>
    {/if}
    <!-- Enter in the field submits the form. -->
    <button type="submit" hidden aria-label={t('secrets-unlock-submit')}></button>
  </form>
  {#snippet footer()}
    <button type="button" data-testid="secret-unlock-cancel" onclick={() => close(false)}>{t('secrets-cancel')}</button>
    <button type="button" class="primary" data-testid="secret-unlock-submit" disabled={busy} onclick={() => submit()}>
      {t('secrets-unlock-submit')}
    </button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  p {
    margin: 0;
  }
  .hint {
    color: var(--color-text-muted);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .error {
    color: var(--color-danger);
  }
</style>
