<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { get } from 'svelte/store';
  import type { Diagnostic, ErrorInfo, ImportPreview, ImportReport, ParentRef, TreeNode_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import { isMac } from '../../shortcuts';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';

  // Import a file or pasted text in three steps: Source (pick or paste), Review (what the engine
  // previewed in a table, where it goes, secrets and examples on the left, the warnings with their
  // location on the right), Done. The engine parses and counts; the sheet only shows that and commits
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
  /** File name of the picked source; null for pasted text. */
  let source = $state<string | null>(null);
  const platform = isMac() ? 'mac' : 'other';

  const keyOf = (p: ParentRef): string => (p === 'Workspace' ? p : p.Collection ? `Collection:${p.Collection}` : `Folder:${p.Folder}`);
  // The sheet opens on the parent it was given; the pop-up may change it afterwards.
  const initialTarget = () => keyOf(parent);
  let into = $state(initialTarget());

  /** Where the import may go: the workspace (as new collections), then every collection and folder. */
  const targets = $derived.by(() => {
    const out: { value: string; label: string; ref: ParentRef }[] = [
      { value: 'Workspace', label: t('import-into-workspace', { name: $workspace.tree?.name ?? '' }), ref: 'Workspace' },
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
    if (typeof path !== 'string') return;
    source = path.split(/[\\/]/).pop() ?? path;
    await show(() => ipc.call('import_preview_file', { path }));
  }

  function previewText() {
    if (!text.trim()) return;
    source = null;
    void show(() => ipc.call('import_preview_text', { text }));
  }

  /** A warning as its row shows it: the message, then where it is (its stable code when it has no location). */
  function warningParts(w: Diagnostic): { message: string; location: string | null; code: string } {
    const message = tCode(w.code, w.args);
    const location = typeof w.args?.location === 'string' ? w.args.location : null;
    const lead = location && `${location}: `;
    if (!lead || !message.startsWith(lead)) return { message, location: null, code: w.code };
    return { message: message.slice(lead.length), location, code: w.code };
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

<Sheet title={t('import-title')} width="lg" flush testid="import-dialog" {onclose}>
  {#snippet head(titleId)}
    <header class="head">
      <span class="heading">
        <b id={titleId}>{t('import-title')}</b>
        <span class="cap">{t('import-hint')}</span>
      </span>
      <!-- The steps only show where the import is; the buttons below move between them. -->
      <Segmented options={STEPS} value={step} readonly label={t('import-steps')} />
    </header>
  {/snippet}

  {#if step === 'source'}
    <div class="pad">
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
    </div>
  {:else if step === 'review' && preview}
    <div class="review">
      <div class="left">
        <div class="frame">
          <Table aria-label={t('import-review-contents')}>
            <thead>
              <tr><th>{t('import-col-item')}</th><th class="format">{t('import-review-format')}</th><th class="num">{t('import-col-requests')}</th></tr>
            </thead>
            <tbody>
              <tr>
                <td>
                  <b>{source ?? t('import-source-text')}</b>
                  <span class="dim counts" aria-live="polite">
                    {#each COUNTS as kind (kind)}
                      {#if kind !== 'requests'}<span data-testid="import-count-{kind}">{t(`import-count-${kind}`, { count: preview[kind] })}</span>{/if}
                    {/each}
                    {#if preview.globals > 0}
                      <span>{t('import-count-globals', { count: preview.globals })}</span>
                    {/if}
                  </span>
                </td>
                <td>{t(`import-format-${preview.format}`)}</td>
                <td class="mono" data-testid="import-count-requests">{t('import-count-requests', { count: preview.requests })}</td>
              </tr>
            </tbody>
          </Table>
        </div>
        <div class="box">
          <div class="frow">
            <span class="l" id="{uid}-into">{t('import-into')}</span>
            <PopUp testid="import-into" options={targets} bind:value={into} aria-labelledby="{uid}-into" />
          </div>
          {#if preview.secrets > 0}
            <div class="frow" data-testid="import-secrets">
              <span class="l"><span>{t('import-secrets')}</span><small>{t('import-secrets-hint', { platform })}</small></span>
              <span>{t('import-secrets-to', { count: preview.secrets, platform })}</span>
            </div>
          {/if}
          {#if preview.examples > 0}
            <div class="frow">
              <span class="l"><span>{t('import-scripts-examples')}</span><small>{t('import-scripts-examples-hint', { count: preview.examples })}</small></span>
            </div>
          {/if}
        </div>
      </div>
      <div class="right">
        {#if preview.warnings.length > 0}
          <b id="{uid}-warnings" class="count">{t('import-warnings-count', { count: preview.warnings.length })}</b>
          <div class="frame">
            <Table aria-labelledby="{uid}-warnings">
              <tbody>
                {#each preview.warnings as w, i (i)}
                  {@const part = warningParts(w)}
                  <tr data-testid="import-warning" data-code={w.code}>
                    <td class="wrap">
                      <!-- Read as the full message (location first); shown message first, location under it. -->
                      <span class="warning">
                        {#if part.location}<span class="mono dim">{part.location}</span><span class="sr">: </span>{:else}<span class="mono dim">{part.code}</span>{/if}
                        <span class="st warn mid">{part.message}</span>
                      </span>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </Table>
          </div>
          <span class="cap">{t('import-warnings-hint')}</span>
        {:else}
          <span class="cap">{t('import-no-warnings')}</span>
        {/if}
      </div>
    </div>
  {:else if step === 'done' && report}
    <div class="pad">
      <p class="done">{t('import-done', { count: report.created.length })}</p>
      <p class="cap">{t('import-done-hint')}</p>
    </div>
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
        {step === 'review' && preview && preview.requests > 0 ? t('import-commit-requests', { count: preview.requests }) : t('import-commit')}
      </Button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
    padding: var(--s4) calc(var(--s1) * 4.5) var(--s2);
  }
  .heading {
    flex: 1;
    display: flex;
    flex-direction: column;
  }
  .heading b {
    font-size: var(--fs-chrome);
    font-weight: var(--fw-bold);
    line-height: var(--lh-normal);
  }
  .pad {
    padding: var(--s2) calc(var(--s1) * 4.5) 0;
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
  .review {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--s1) * 3.5);
    padding: var(--s2) calc(var(--s1) * 4.5) 0;
  }
  .left,
  .right {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .left {
    flex: 1 1 calc(var(--s1) * 100);
    gap: calc(var(--s1) * 2.5);
  }
  .right {
    flex: 1 1 calc(var(--s1) * 85);
    gap: var(--s2);
  }
  .frame {
    overflow: hidden;
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .left .frame {
    min-height: calc(var(--s1) * 45);
  }
  .format {
    inline-size: calc(var(--s1) * 30);
  }
  .num {
    inline-size: calc(var(--s1) * 17.5);
  }
  .counts {
    display: inline-flex;
    gap: var(--s15);
    margin-inline-start: var(--s15);
  }
  td b,
  .count {
    font-weight: var(--fw-semibold);
  }
  .count {
    font-size: var(--fs-note);
    font-weight: var(--fw-bold);
  }
  .wrap {
    white-space: normal;
    height: auto;
    padding: calc(var(--s1) * 1.75) var(--s2);
  }
  .warning {
    display: flex;
    flex-direction: column-reverse;
    align-items: flex-start;
    gap: calc(var(--s05) * 0.6);
  }
  .done {
    margin: 0 0 var(--s1);
    font-weight: var(--fw-semibold);
  }
  .pad .cap {
    margin: 0;
  }
</style>
