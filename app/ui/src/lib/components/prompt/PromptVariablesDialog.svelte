<script module lang="ts">
  import { writable } from 'svelte/store';

  /** A prompt variable the send needs: its key and the default the input starts from. */
  export type PromptField = { key: string; default: string | null };

  type Pending = { fields: PromptField[]; resolve: (answers: Record<string, string> | null) => void };

  const pending = writable<Pending | null>(null);

  /**
   * Asks the user for `fields` in the mounted dialog: resolves with one answer per key on Submit, or
   * `null` when cancelled. The answers are only returned, never kept. A newer ask cancels an open one.
   */
  export function promptVariables(fields: PromptField[]): Promise<Record<string, string> | null> {
    return new Promise((resolve) => {
      pending.update((open) => {
        open?.resolve(null);
        return { fields, resolve };
      });
    });
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import Modal from '../common/Modal.svelte';

  // Mounted once by the app; shows whatever `promptVariables` is asking for.
  let request = $state<Pending | null>(null);
  let values = $state<Record<string, string>>({});

  onMount(() => {
    const unsubscribe = pending.subscribe((next) => {
      request = next;
      values = Object.fromEntries((next?.fields ?? []).map((f) => [f.key, f.default ?? '']));
    });
    // Nobody is left to answer: an open ask is cancelled.
    return () => {
      unsubscribe();
      finish(null);
    };
  });

  function finish(answers: Record<string, string> | null) {
    const open = request;
    pending.set(null);
    open?.resolve(answers);
  }

  function submit(e?: SubmitEvent) {
    e?.preventDefault();
    finish({ ...values });
  }
</script>

{#if request}
  {#key request}
    <Modal title={t('prompt-title')} testid="prompt-dialog" onclose={() => finish(null)}>
      <form onsubmit={submit}>
        <p class="hint">{t('prompt-hint')}</p>
        {#each request.fields as field (field.key)}
          <label>
            <span class="key">{field.key}</span>
            <input
              data-testid="prompt-input"
              data-key={field.key}
              bind:value={values[field.key]}
              autocomplete="off"
              spellcheck="false"
            />
          </label>
        {/each}
        <!-- Enter in an input submits the form. -->
        <button type="submit" hidden aria-label={t('prompt-submit')}></button>
      </form>
      {#snippet footer()}
        <button type="button" data-testid="prompt-cancel" onclick={() => finish(null)}>{t('prompt-cancel')}</button>
        <button type="button" class="primary" data-testid="prompt-submit" onclick={() => submit()}>
          {t('prompt-submit')}
        </button>
      {/snippet}
    </Modal>
  {/key}
{/if}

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
  .key {
    font-family: var(--font-mono);
  }
</style>
