<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { get } from 'svelte/store';
  import type { Diagnostic, ErrorInfo, ImportPreview, ImportReport, ParentRef } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
  import Modal from '../common/Modal.svelte';

  // Import a file or pasted text into `parent`: the engine parses and counts (preview), the dialog only
  // shows that and commits the previewed id with the vars revision shown. Undo deletes what was created;
  // environments the import added are kept.
  let { parent, onclose }: { parent: ParentRef; onclose: () => void } = $props();

  const uid = $props.id();
  let text = $state('');
  let preview = $state<ImportPreview | null>(null);
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);

  const COUNTS = ['collections', 'folders', 'requests', 'environments', 'examples'] as const;

  async function show(load: () => Promise<ImportPreview>) {
    busy = true;
    preview = null;
    error = null;
    try {
      preview = await load();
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

  async function undo(report: ImportReport) {
    const token = await workspace.remove(report.created);
    if (token !== undefined && report.environments.length > 0) toasts.info('import-undo-env-kept');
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
      const report = await ipc.call('import_commit', { id: previewed.id, parent, expectedVarsRevision });
      onclose();
      toasts.info(
        'import-done',
        { count: report.created.length },
        { label: 'import-undo', testid: 'import-undo', run: () => void undo(report) },
        commitAdded(previewed.warnings, report.warnings),
      );
    } catch (e) {
      const info = errorInfo(e);
      toasts.error(info);
      if (info.code === 'vars.stale_revision') await env.load();
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={t('import-title')} testid="import-dialog" {onclose}>
  <div class="body">
    <button type="button" data-testid="import-pick" disabled={busy} onclick={pick}>{t('import-pick')}</button>
    <label class="field" for="{uid}-text">{t('import-text-label')}</label>
    <textarea id="{uid}-text" rows="6" data-testid="import-text" bind:value={text}></textarea>
    <button
      type="button"
      class="preview-text"
      data-testid="import-preview-text"
      disabled={busy || !text.trim()}
      onclick={previewText}
    >
      {t('import-preview-text')}
    </button>

    {#if error}
      <p class="error" role="alert">{tCode(error.code, { message: error.message, ...error.detail })}</p>
    {/if}

    {#if preview}
      <section class="preview" aria-live="polite">
        <h3>{t(`import-format-${preview.format}`)}</h3>
        <ul class="counts">
          {#each COUNTS as kind (kind)}
            <li data-testid="import-count-{kind}">{t(`import-count-${kind}`, { count: preview[kind] })}</li>
          {/each}
          {#if preview.globals > 0}
            <li>{t('import-count-globals', { count: preview.globals })}</li>
          {/if}
        </ul>
        {#if preview.warnings.length > 0}
          <h3 id="{uid}-warnings">{t('import-warnings-title')}</h3>
          <ul class="warnings" aria-labelledby="{uid}-warnings">
            {#each preview.warnings as w, i (i)}
              <li data-testid="import-warning" data-code={w.code}>{tCode(w.code, w.args)}</li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  </div>
  {#snippet footer()}
    <button type="button" data-testid="import-cancel" onclick={onclose}>{t('import-cancel')}</button>
    <button type="button" class="primary" data-testid="import-commit" disabled={!preview || busy} onclick={commit}>
      {t('import-commit')}
    </button>
  {/snippet}
</Modal>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-4);
  }
  .field {
    color: var(--color-text-muted);
  }
  textarea {
    align-self: stretch;
    font-family: var(--font-mono);
    resize: vertical;
  }
  .error {
    margin: 0;
    color: var(--color-danger);
  }
  .preview {
    align-self: stretch;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
  }
  ul {
    margin: 0;
    padding-inline-start: var(--space-5);
  }
  .warnings {
    color: var(--color-text-muted);
  }
</style>
