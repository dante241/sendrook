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
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  // The secret store is locked: asks for its passphrase and unlocks it. A wrong passphrase is
  // reported here and the dialog stays open; `onclose` says whether the store got unlocked.
  let { onclose }: { onclose: (unlocked: boolean) => void } = $props();

  const uid = $props.id();

  let passphrase = $state('');
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);

  function close(unlocked: boolean) {
    passphrase = '';
    onclose(unlocked);
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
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

<Sheet title={t('secrets-unlock-title')} width="sm" testid="secret-unlock-dialog" onclose={() => close(false)}>
  <!-- Enter in the field submits: the Unlock button in the foot belongs to this form. -->
  <form id="{uid}-form" onsubmit={submit}>
    <p class="cap">{t('secrets-unlock-hint')}</p>
    <Card>
      <FormRow label={t('secrets-passphrase')} id="{uid}-label">
        <span class="answer">
          <TextField
            type="password"
            bind:value={passphrase}
            invalid={error !== null}
            testid="secret-passphrase"
            aria-labelledby="{uid}-label"
            autocomplete="off"
            spellcheck="false"
          />
        </span>
      </FormRow>
    </Card>
    {#if error}
      <p class="error" role="alert">{tCode(error.code, { message: error.message, ...error.detail })}</p>
    {/if}
  </form>
  {#snippet footer()}
    <Button testid="secret-unlock-cancel" onclick={() => close(false)}>{t('secrets-cancel')}</Button>
    <Button variant="default" type="submit" form="{uid}-form" testid="secret-unlock-submit" disabled={busy}>
      {t('secrets-unlock-submit')}
    </Button>
  {/snippet}
</Sheet>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  p {
    margin: 0;
  }
  .answer {
    display: flex;
    width: calc(var(--s1) * 45);
  }
  .answer > :global(input) {
    flex: 1;
  }
  .error {
    color: var(--err);
  }
</style>
