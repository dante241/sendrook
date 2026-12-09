<script module lang="ts">
  import { writable } from 'svelte/store';
  import type { PromptField } from '../../bindings';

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
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  // Mounted once by the app; shows whatever `promptVariables` is asking for.
  let request = $state<Pending | null>(null);
  let values = $state<Record<string, string>>({});

  const uid = $props.id();

  onMount(() => {
    const unsubscribe = pending.subscribe((next) => {
      request = next;
      values = Object.fromEntries((next?.fields ?? []).map((f) => [f.key, f.default]));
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

  function submit(e: SubmitEvent) {
    e.preventDefault();
    finish({ ...values });
  }
</script>

{#if request}
  {#key request}
    <Sheet title={t('prompt-title')} width="sm" testid="prompt-dialog" onclose={() => finish(null)}>
      <!-- Enter in a field submits: the Send button in the foot belongs to this form. -->
      <form id="{uid}-form" class="fields" onsubmit={submit}>
        <p class="cap">{t('prompt-hint')}</p>
        <Card>
          {#each request.fields as field, i (field.key)}
            <FormRow label={field.key} hint={field.description ?? undefined} id="{uid}-key-{i}">
              <span class="answer">
                <TextField
                  bind:value={values[field.key]}
                  mono
                  testid="prompt-input"
                  data-key={field.key}
                  aria-labelledby="{uid}-key-{i}"
                  autocomplete="off"
                  spellcheck="false"
                />
              </span>
            </FormRow>
          {/each}
        </Card>
      </form>
      {#snippet footer()}
        <Button testid="prompt-cancel" onclick={() => finish(null)}>{t('prompt-cancel')}</Button>
        <Button variant="default" type="submit" form="{uid}-form" testid="prompt-submit">{t('prompt-submit')}</Button>
      {/snippet}
    </Sheet>
  {/key}
{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  p {
    margin: 0;
  }
  /* The variable names read as code, like the values typed for them. */
  .fields :global(.l > span:first-child) {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .answer {
    display: flex;
    width: calc(var(--s1) * 38);
  }
  .answer > :global(input) {
    flex: 1;
  }
</style>
