<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { get } from 'svelte/store';
  import type { Diagnostic, ErrorInfo, ImportPreview, ImportReport, ParentRef, TreeNode_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';

  // Import a file or pasted text in three steps: Source (pick or paste), Review (what the engine
  // previewed, where it goes), Done. The engine parses and counts; the sheet only shows that and commits
  // the previewed id with the vars revision shown. Undo, offered by the status message, deletes what
  // was created; environments the import added are kept.
  let { parent, onclose }: { parent: ParentRef; onclose: () => void } = $props();

  type Step = 'source' | 'review' | 'done';
  const STEPS = [
    { value: 'source', labelKey: 'import-step-source', testid: 'import-step-source' },
    { value: 'review', labelKey: 'import-step-review', testid: 'import-step-review' },
    { value: 'done', labelKey: 'import-step-done', testid: 'import-step-done' },
  ] as const;
  const COUNTS = ['collections', 'folders', 'requests', 'environments', 'examples'] as const;

  const uid = $props.id();
  let step = $state<Step>('source');
  let text = $state('');
  let preview = $state<ImportPreview | null>(null);
  let report = $state<ImportReport | null>(null);
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);

  const keyOf = (p: ParentRef): string => (p === 'Workspace' ? p : p.Collection ? `Collection:${p.Collection}` : `Folder:${p.Folder}`);
  // The sheet opens on the parent it was given; the pop-up may change it afterwards.
  const initialTarget = () => keyOf(parent);
  let into = $state(initialTarget());

  /** Where the import may go: the workspace (as new collections), then every collection and folder. */
  const targets = $derived.by(() => {
    const out: { value: string; label: string; ref: ParentRef }[] = [
      { value: 'Workspace', label: t('import-into-workspace'), ref: 'Workspace' },
    ];
    const walk = (nodes: TreeNode_Serialize[], path: string | null) => {
      for (const n of nodes) {
        if (n.kind === 'Request') continue;
        const ref: ParentRef = n.kind === 'Collection' ? { Collection: n.id } : { Folder: n.id };
        const label = path === null ? n.name : t('import-into-path', { parent: path, name: n.name });
        out.push({ value: keyOf(ref), label, ref });
        walk(n.children, label);
      }
    };
    walk($workspace.tree?.nodes ?? [], null);
    return out;
  });
  const target = $derived(targets.find((o) => o.value === into)?.ref ?? parent);

  async function show(load: () => Promise<ImportPreview>) {
    busy = true;
    preview = null;
    error = null;
    try {
      preview = await load();
      step = 'review';
    } catch (e) {
      error = errorInfo(e);
    } finally {
      busy = false;
    }
  }

  async function pick() {
    const path = await open({ multiple: false, directory: false, title: t('import-title') });
    if (typeof path === 'string') await show(() => ipc.call('import_preview_file', { path }));
  }

  function previewText() {
    if (text.trim()) void show(() => ipc.call('import_preview_text', { text }));
  }

  async function undo(done: ImportReport) {
    const token = await workspace.remove(done.created);
    if (token !== undefined && done.environments.length > 0) notify.status('import-undo-env-kept');
  }

  /** The report's warnings minus the preview's (which it repeats): what only the commit found, e.g. an
   *  environment renamed or a plaintext credential. Each preview warning cancels one equal report one. */
  function commitAdded(previewed: Diagnostic[], reported: Diagnostic[]): Diagnostic[] {
    const key = (d: Diagnostic) => JSON.stringify([d.code, Object.entries(d.args ?? {}).sort()]);
    const left = previewed.map(key);
    return reported.filter((w) => {
      const i = left.indexOf(key(w));
      if (i < 0) return true;
      left.splice(i, 1);
      return false;
    });
  }

  async function commit() {
    if (!preview || busy) return;
    const previewed = preview;
    busy = true;
    try {
      if (!get(env.snapshot)) await env.load();
      const expectedVarsRevision = get(env.snapshot)?.revision ?? 0;
      const done = await ipc.call('import_commit', { id: previewed.id, parent: target, expectedVarsRevision });
      report = done;
      step = 'done';
      notify.status(
        'import-done',
        { count: done.created.length },
        { undo: () => undo(done), warnings: commitAdded(previewed.warnings, done.warnings) },
      );
    } catch (e) {
      const info = errorInfo(e);
      notify.error(info);
      if (info.code === 'vars.stale_revision') await env.load();
    } finally {
      busy = false;
    }
  }
</script>

<Sheet title={t('import-title')} width="lg" testid="import-dialog" {onclose}>
  <div class="steps">
    <!-- The steps only show where the import is; the buttons below move between them. -->
    <Segmented options={STEPS} bind:value={() => step, () => {}} label={t('import-steps')} />
  </div>

  {#if step === 'source'}
    <Card>
      <FormRow label={t('import-file-label')}>
        <Button testid="import-pick" disabled={busy} onclick={pick}>{t('import-pick')}</Button>
      </FormRow>
    </Card>
    <label class="field" for="{uid}-text">{t('import-text-label')}</label>
    <textarea id="{uid}-text" class="input mono" rows="6" data-testid="import-text" bind:value={text}></textarea>
    <div class="actions">
      <Button testid="import-preview-text" disabled={busy || !text.trim()} onclick={previewText}>
        {t('import-preview-text')}
      </Button>
    </div>
    {#if error}
      <p class="error" role="alert">{tCode(error.code, { message: error.message, ...error.detail })}</p>
    {/if}
  {:else if step === 'review' && preview}
    <Card>
      <FormRow label={t('import-review-format')}>
        <span>{t(`import-format-${preview.format}`)}</span>
      </FormRow>
      <FormRow label={t('import-review-contents')}>
        <span class="counts" aria-live="polite">
          {#each COUNTS as kind (kind)}
            <span data-testid="import-count-{kind}">{t(`import-count-${kind}`, { count: preview[kind] })}</span>
          {/each}
          {#if preview.globals > 0}
            <span>{t('import-count-globals', { count: preview.globals })}</span>
          {/if}
        </span>
      </FormRow>
      <FormRow label={t('import-into')} id="{uid}-into">
        <PopUp testid="import-into" options={targets} bind:value={into} aria-labelledby="{uid}-into" />
      </FormRow>
    </Card>
    {#if preview.warnings.length > 0}
      <h3 id="{uid}-warnings">{t('import-warnings-title')}</h3>
      <Table aria-labelledby="{uid}-warnings">
        <tbody>
          {#each preview.warnings as w, i (i)}
            <tr data-testid="import-warning" data-code={w.code}>
              <td class="wrap"><span class="st warn">{tCode(w.code, w.args)}</span></td>
            </tr>
          {/each}
        </tbody>
      </Table>
    {/if}
  {:else if step === 'done' && report}
    <p class="done">{t('import-done', { count: report.created.length })}</p>
    <p class="cap">{t('import-done-hint')}</p>
  {/if}

  {#snippet footer()}
    {#if step === 'done'}
      <Button variant="default" testid="import-close" onclick={onclose}>{t('import-close')}</Button>
    {:else}
      {#if step === 'review'}
        <Button testid="import-back" disabled={busy} onclick={() => (step = 'source')}>{t('import-back')}</Button>
        <span class="sp"></span>
      {/if}
      <Button testid="import-cancel" onclick={onclose}>{t('import-cancel')}</Button>
      <Button variant="default" testid="import-commit" disabled={!preview || busy} onclick={commit}>
        {t('import-commit')}
      </Button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .steps {
    display: flex;
    justify-content: center;
    margin-bottom: var(--s3);
  }
  .field {
    display: block;
    margin: var(--s3) 0 var(--s1);
    color: var(--fg-2);
  }
  textarea {
    width: 100%;
    resize: vertical;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--s2);
  }
  .error {
    margin: var(--s2) 0 0;
    color: var(--err);
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--s1) var(--s3);
  }
  h3 {
    margin: var(--s4) 0 var(--s2);
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .wrap {
    white-space: normal;
    height: auto;
  }
  .done {
    margin: 0 0 var(--s1);
    font-weight: var(--fw-semibold);
  }
  .cap {
    margin: 0;
  }
</style>
