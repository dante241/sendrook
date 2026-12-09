<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Check from '../../ui/Check.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  // Saves response snapshot `snapshotId` as an example of `requestId`. Sensitive headers are left out
  // unless the user keeps them; the ones left out are listed before the dialog closes.
  let {
    requestId,
    snapshotId,
    status,
    reason,
    onclose,
  }: { requestId: string; snapshotId: string; status: number; reason: string; onclose: () => void } = $props();

  const uid = $props.id();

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

<Sheet title={t('docs-example-save-title')} width="sm" testid="example-save-dialog" {onclose}>
  {#if stripped}
    <p>{t('docs-example-stripped')}</p>
    <ul class="stripped selectable" data-testid="example-stripped">
      {#each stripped as header (header)}
        <li><code class="mono">{header}</code></li>
      {/each}
    </ul>
  {:else}
    <!-- Enter in the name submits: the Save button in the foot belongs to this form. -->
    <form id="{uid}-form" onsubmit={submit}>
      <p class="cap">{t('docs-example-warning')}</p>
      <Card>
        <FormRow label={t('docs-example-name')} id="{uid}-name">
          <span class="answer">
            <TextField bind:value={name} invalid={error !== ''} testid="example-name" aria-labelledby="{uid}-name" />
          </span>
        </FormRow>
      </Card>
      <Check bind:checked={keepSensitive} testid="example-keep-sensitive">{t('docs-example-keep-sensitive')}</Check>
      {#if error}
        <p class="error" role="alert" data-testid="example-error">{error}</p>
      {/if}
    </form>
  {/if}
  {#snippet footer()}
    {#if stripped}
      <Button variant="default" onclick={onclose}>{t('docs-example-done')}</Button>
    {:else}
      <Button onclick={onclose}>{t('docs-example-cancel')}</Button>
      <Button variant="default" type="submit" form="{uid}-form" testid="example-save-confirm" disabled={saving}>
        {t('docs-example-save')}
      </Button>
    {/if}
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
    width: calc(var(--s1) * 50);
  }
  .answer > :global(input) {
    flex: 1;
  }
  .error {
    color: var(--err);
  }
  .stripped {
    margin: var(--s1) 0 0;
    padding-inline-start: var(--s3);
  }
</style>
