<script lang="ts">
  // Names a spec, for New Spec and Rename…: `onsubmit` creates or renames it; when the engine refuses
  // (a spec of that name exists, a bad name) its error shows under the field and the sheet stays open.
  import { t, tCode } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  interface Props {
    /** Fluent keys of the sheet's title and of its default button. */
    titleKey: string;
    okKey: string;
    initial?: string;
    onsubmit: (name: string) => Promise<void>;
    onclose: () => void;
  }

  let { titleKey, okKey, initial = '', onsubmit, onclose }: Props = $props();

  const uid = $props.id();
  // Initial value only: the sheet is opened for one name.
  // svelte-ignore state_referenced_locally
  let name = $state(initial);
  let error = $state('');
  let busy = $state(false);
  const blank = $derived(name.trim() === '');

  async function submit(e?: SubmitEvent) {
    e?.preventDefault();
    if (busy || blank) return;
    busy = true;
    error = '';
    try {
      await onsubmit(name.trim());
      onclose();
    } catch (err) {
      const info = errorInfo(err);
      error = tCode(info.code, { message: info.message, ...info.detail });
    } finally {
      busy = false;
    }
  }
</script>

<Sheet titleKey={titleKey} width="sm" testid="spec-name-sheet" {onclose}>
  <form id="{uid}-form" onsubmit={submit}>
    <Card>
      <FormRow label={t('apidesign-spec-name')} id="{uid}-name">
        <span class="answer">
          <TextField
            bind:value={name}
            testid="spec-name-input"
            aria-labelledby="{uid}-name"
            invalid={error !== ''}
            help={error || undefined}
            oninput={() => (error = '')}
          />
        </span>
      </FormRow>
    </Card>
  </form>
  {#snippet footer()}
    <Button onclick={onclose}>{t('apidesign-spec-cancel')}</Button>
    <Button variant="default" testid="spec-name-ok" disabled={busy || blank} onclick={() => void submit()}>{t(okKey)}</Button>
  {/snippet}
</Sheet>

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
