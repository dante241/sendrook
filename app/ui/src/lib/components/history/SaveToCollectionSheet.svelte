<script lang="ts">
  import type { TreeNode_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';

  // Where a request from history goes: a collection or folder of the workspace (indented by depth) and
  // its name. Without any collection there is nowhere to save, and the sheet says so.
  let {
    name: initialName,
    parent: initialParent,
    onsave,
    onclose,
  }: {
    name: string;
    /** Proposed collection or folder, kept when it still exists. */
    parent: string | null;
    /** Saves; the sheet closes once it resolves `true`. */
    onsave: (parent: string, name: string) => Promise<boolean>;
    onclose: () => void;
  } = $props();

  const uid = $props.id();

  const options = $derived.by(() => {
    const out: { value: string; label: string }[] = [];
    const walk = (nodes: TreeNode_Serialize[], depth: number) => {
      for (const n of nodes) {
        if (n.kind === 'Request') continue;
        out.push({ value: n.id, label: `${'\u2003'.repeat(depth)}${n.name}` });
        walk(n.children, depth + 1);
      }
    };
    walk($workspace.tree?.nodes ?? [], 0);
    return out;
  });

  // Initial values only: the sheet is opened for one request.
  const proposed = () => initialName;
  let name = $state(proposed());
  let chosen = $state('');
  let saving = $state(false);

  $effect(() => {
    if (options.some((o) => o.value === chosen)) return;
    chosen = options.find((o) => o.value === initialParent)?.value ?? options[0]?.value ?? '';
  });

  const none = $derived(options.length === 0);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (saving || none || !chosen) return;
    saving = true;
    try {
      if (await onsave(chosen, name.trim())) onclose();
    } finally {
      saving = false;
    }
  }
</script>

<Sheet titleKey="history-stc-title" width="sm" testid="save-to-collection" {onclose}>
  <form id="{uid}-form" onsubmit={submit}>
    <Card>
      <FormRow label={t('history-stc-parent')} id="{uid}-parent">
        <span class="answer">
          <PopUp bind:value={chosen} {options} testid="stc-parent" disabled={none} aria-labelledby="{uid}-parent" />
        </span>
      </FormRow>
      <FormRow label={t('history-stc-name')} id="{uid}-name">
        <span class="answer">
          <TextField bind:value={name} testid="stc-name" aria-labelledby="{uid}-name" />
        </span>
      </FormRow>
    </Card>
    {#if none}
      <p class="cap" id="{uid}-why" role="note">{t('history-stc-no-collection')}</p>
    {/if}
  </form>
  {#snippet footer()}
    <Button onclick={onclose}>{t('history-stc-cancel')}</Button>
    <Button
      variant="default"
      type="submit"
      form="{uid}-form"
      testid="stc-save"
      disabled={saving || none}
      title={none ? t('history-stc-no-collection') : undefined}
      aria-describedby={none ? `${uid}-why` : undefined}
    >
      {t('history-stc-save')}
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
    width: calc(var(--s1) * 50);
    min-width: 0;
  }
  .answer > :global(*) {
    flex: 1;
    min-width: 0;
  }
</style>
