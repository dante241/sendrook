<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import Modal from '../common/Modal.svelte';

  // Saves response snapshot `snapshotId` as an example of `requestId`. Sensitive headers are left out
  // unless the user keeps them; the ones left out are listed before the dialog closes.
  let {
    requestId,
    snapshotId,
    status,
    reason,
    onclose,
  }: { requestId: string; snapshotId: string; status: number; reason: string; onclose: () => void } = $props();

  // Initial values only: the dialog is opened for one response and does not follow later changes.
  const proposed = () => `${status} ${reason}`.trim();
  let name = $state(proposed());
  let keepSensitive = $state(false);
  let saving = $state(false);
  let error = $state('');
  let stripped = $state<string[] | null>(null);

  async function save() {
    saving = true;
    error = '';
    try {
      const saved = await ipc.call('example_save', {
        requestId,
        source: { type: 'snapshot', id: snapshotId },
        name,
        keepSensitive,
      });
      if (saved.stripped_headers.length) stripped = saved.stripped_headers;
      else onclose();
    } catch (e) {
      const info = errorInfo(e);
      error = tCode(info.code, { message: info.message, ...info.detail });
    } finally {
      saving = false;
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!saving) save();
  }
</script>

<Modal title={t('docs-example-save-title')} testid="example-save-dialog" {onclose}>
  {#if stripped}
    <p>{t('docs-example-stripped')}</p>
    <ul class="stripped" data-testid="example-stripped">
      {#each stripped as header (header)}
        <li><code>{header}</code></li>
      {/each}
    </ul>
  {:else}
    <form onsubmit={submit}>
      <p class="warning">{t('docs-example-warning')}</p>
      <label>
        <span>{t('docs-example-name')}</span>
        <input data-testid="example-name" bind:value={name} aria-invalid={error ? 'true' : undefined} />
      </label>
      <label class="check">
        <input type="checkbox" data-testid="example-keep-sensitive" bind:checked={keepSensitive} />
        <span>{t('docs-example-keep-sensitive')}</span>
      </label>
      {#if error}
        <p class="error" role="alert" data-testid="example-error">{error}</p>
      {/if}
    </form>
  {/if}
  {#snippet footer()}
    {#if stripped}
      <button type="button" class="primary" onclick={onclose}>{t('docs-example-done')}</button>
    {:else}
      <button type="button" onclick={onclose}>{t('docs-example-cancel')}</button>
      <button type="button" class="primary" data-testid="example-save-confirm" disabled={saving} onclick={save}>
        {t('docs-example-save')}
      </button>
    {/if}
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
  .warning {
    color: var(--color-text-muted);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: var(--space-2);
  }
  .error {
    color: var(--color-danger);
  }
  .stripped {
    margin: var(--space-2) 0 0;
    padding-inline-start: var(--space-5);
  }
</style>
