<script module lang="ts">
  import { writable } from 'svelte/store';
  import type { PromptField } from '../../bindings';

  /** What the user gave: one answer per key, and whether to keep them until the app quits. */
  export type PromptAnswers = { answers: Record<string, string>; remember: boolean };

  type Pending = { fields: PromptField[]; name: string; resolve: (given: PromptAnswers | null) => void };

  const pending = writable<Pending | null>(null);

  /** What the engine needs asked before sending: detail `keys` (one per line) and `default:<key>`; none without keys. */
  export function promptFields(detail: Record<string, string> | undefined | null): PromptField[] {
    return (detail?.keys ?? '')
      .split('\n')
      .filter(Boolean)
      .map((key) => ({ key, default: detail?.[`default:${key}`] ?? '' }));
  }

  /**
   * Asks the user for `fields` of request `name` in the mounted dialog: resolves with one answer per
   * key and the Remember choice on Submit, or `null` when cancelled. The answers are only returned,
   * never kept here. A newer ask cancels an open one.
   */
  export function promptVariables(fields: PromptField[], name: string): Promise<PromptAnswers | null> {
    return new Promise((resolve) => {
      pending.update((open) => {
        open?.resolve(null);
        return { fields, name, resolve };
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
  let remember = $state(false);

  const uid = $props.id();

  onMount(() => {
    const unsubscribe = pending.subscribe((next) => {
      request = next;
      values = Object.fromEntries((next?.fields ?? []).map((f) => [f.key, f.default]));
      remember = false;
    });
    // Nobody is left to answer: an open ask is cancelled.
    return () => {
      unsubscribe();
      finish(null);
    };
  });

  function finish(given: PromptAnswers | null) {
    const open = request;
    pending.set(null);
    open?.resolve(given);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    finish({ answers: { ...values }, remember });
  }
</script>

{#if request}
  {#key request}
    <Sheet width="sm" flush testid="prompt-dialog" onclose={() => finish(null)}>
      {#snippet head(titleId)}
        <header class="head">
          <h2 id={titleId}>{t('prompt-title', { name: request?.name ?? '' })}</h2>
          <p class="cap">{t('prompt-hint')}</p>
        </header>
      {/snippet}
      <!-- Enter in a field submits: the Send button in the foot belongs to this form. -->
      <form id="{uid}-form" class="fields" onsubmit={submit}>
        <div class="answers"><Card surface="window">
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
        </Card></div>
        <label class="check remember">
          <input type="checkbox" bind:checked={remember} data-testid="prompt-remember" />{t('prompt-remember')}
        </label>
      </form>
      {#snippet footer()}
        <Button narrow testid="prompt-cancel" onclick={() => finish(null)}>{t('prompt-cancel')}</Button>
        <Button narrow variant="default" type="submit" form="{uid}-form" testid="prompt-submit">{t('prompt-submit')}</Button>
      {/snippet}
    </Sheet>
  {/key}
{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
  }
  p {
    margin: 0;
  }
  /* The title and, under it, what the values are for. */
  .head {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    padding: calc(var(--s1) * 4.5) var(--s5) var(--s2);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  /* The answers card, inset from the sheet's edges. */
  .answers {
    margin: var(--s2) var(--s5) 0;
  }
  .remember {
    align-self: flex-start;
    margin: var(--s3) var(--s5) 0;
  }
  /* The variable names read as code, like the values typed for them. */
  .fields :global(.l > span:first-child) {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .answer {
    display: flex;
    width: calc(var(--s1) * 37.5);
  }
  .answer > :global(input) {
    flex: 1;
  }
</style>
