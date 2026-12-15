<script lang="ts">
  // Asks for one line of text (a new branch name): a small sheet with a labelled field, Cancel and the
  // default button, which stays off while the text is blank. Enter submits, Esc cancels; modal while
  // open (the sheet holds it through `holdModal`). `onsubmit` gets the text trimmed.
  import { untrack } from 'svelte';
  import { t } from '../i18n';
  import Button from './Button.svelte';
  import Card from './Card.svelte';
  import FormRow from './FormRow.svelte';
  import Sheet from './Sheet.svelte';
  import TextField from './TextField.svelte';

  interface Props {
    open: boolean;
    /** Fluent keys of the title, the field's label, the default button and Cancel. */
    titleKey: string;
    labelKey: string;
    okKey: string;
    cancelKey: string;
    /** Text the field starts with each time the dialog opens. */
    value?: string;
    onsubmit: (value: string) => void;
    oncancel: () => void;
  }

  let { open, titleKey, labelKey, okKey, cancelKey, value = '', onsubmit, oncancel }: Props = $props();

  const uid = $props.id();
  let text = $state('');
  const blank = $derived(text.trim() === '');

  // Opening starts again from `value`.
  $effect.pre(() => {
    if (open) text = untrack(() => value);
  });

  function submit(e?: SubmitEvent) {
    e?.preventDefault();
    if (!blank) onsubmit(text.trim());
  }
</script>

{#if open}
  <Sheet {titleKey} width="sm" testid="prompt-dialog" onclose={oncancel}>
    <form id="{uid}-form" onsubmit={submit}>
      <Card>
        <FormRow label={t(labelKey)} id="{uid}-label">
          <span class="answer">
            <TextField bind:value={text} testid="prompt-dialog-input" aria-labelledby="{uid}-label" autocomplete="off" spellcheck={false} />
          </span>
        </FormRow>
      </Card>
    </form>
    {#snippet footer()}
      <Button testid="prompt-dialog-cancel" onclick={oncancel}>{t(cancelKey)}</Button>
      <Button variant="default" testid="prompt-dialog-ok" disabled={blank} onclick={() => submit()}>{t(okKey)}</Button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .answer {
    display: flex;
    inline-size: calc(var(--s1) * 50);
    max-inline-size: 100%;
  }
  .answer > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
</style>
