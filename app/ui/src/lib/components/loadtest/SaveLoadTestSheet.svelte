<script lang="ts">
  // Names the current setup and saves it as a load test; the chosen test's name is proposed, so
  // saving it again under the same name replaces it.
  import { t } from '../../i18n';
  import { chosenTest, loadtest } from '../../stores/loadtest';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  let { onclose }: { onclose: () => void } = $props();

  const uid = $props.id();
  // Initial value only: the sheet is opened for one save.
  let name = $state($chosenTest?.name ?? '');
  let saving = $state(false);
  const blank = $derived(name.trim() === '');

  async function save() {
    if (saving || blank) return;
    saving = true;
    const ok = await loadtest.save(name);
    saving = false;
    if (ok) onclose();
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    void save();
  }
</script>

<Sheet title={t('loadtest-save-title')} width="sm" testid="loadtest-save-sheet" {onclose}>
  <form id="{uid}-form" onsubmit={submit}>
    <Card>
      <FormRow label={t('loadtest-save-name')} id="{uid}-name">
        <span class="answer">
          <TextField bind:value={name} aria-labelledby="{uid}-name" />
        </span>
      </FormRow>
    </Card>
  </form>
  {#snippet footer()}
    <Button onclick={onclose}>{t('loadtest-save-cancel')}</Button>
    <Button variant="default" disabled={saving || blank} onclick={() => void save()}>{t('loadtest-save-confirm')}</Button>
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
