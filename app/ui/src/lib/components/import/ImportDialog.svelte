<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onMount, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import type {
    Diagnostic,
    ErrorInfo,
    ImportBatch,
    ImportItem,
    ImportReport,
    ImportSource,
    ParentRef,
    TreeNode_Serialize,
  } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { openContextMenu } from '../../native-menu';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import { isMac } from '../../shortcuts';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Check from '../../ui/Check.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';

  // Import files, folders or pasted text in three steps: Source (pick or paste), Review (one row per
  // collection, environment or globals set the engine previewed, each with an include checkbox; where
  // it goes, secrets, scripts and examples on the left, the warnings with their location on the
  // right), Done. The engine parses and counts; the sheet only shows that, keeps the user's choice
  // across re-previews (Add Files…, a drop) and commits the batch id with the included keys and the
  // vars revision shown. Undo, offered by the status message, deletes what was created; environments
  // the import added are kept. `paths` (a drop) opens the sheet straight on the review of those paths.
  let { parent, paths, onclose }: { parent: ParentRef; paths?: string[]; onclose: () => void } = $props();

  type Step = 'source' | 'review' | 'done';
  const STEPS = [
    { value: 'source', labelKey: 'import-step-source', testid: 'import-step-source' },
    { value: 'review', labelKey: 'import-step-review', testid: 'import-step-review' },
    { value: 'done', labelKey: 'import-step-done', testid: 'import-step-done' },
  ] as const;

  /** One line of the Review table: an item of a source, or a source the engine could not read. */
  type Row =
    | { kind: 'item'; key: string; item: ImportItem; source: ImportSource; indent: boolean; parentOf: boolean }
    | { kind: 'error'; source: ImportSource; error: ErrorInfo };

  const uid = $props.id();
  let step = $state<Step>('source');
  let text = $state('');
  let batch = $state<ImportBatch | null>(null);
  /** The paths the batch was previewed from; empty for pasted text. */
  let picked = $state<string[]>([]);
  /** Include checkbox per item key of the current batch. */
  let included = $state<Record<string, boolean>>({});
  let report = $state<ImportReport | null>(null);
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);
  // The sheet opened on a drop: its caption says where the files came from.
  const dropped = untrack(() => (paths?.length ?? 0) > 0);
  const platform = isMac() ? 'mac' : 'other';
  /** The OS the App marked on `<html>` (`platform-<p>`), for the drop caption. */
  const dropPlatform =
    ['macos', 'windows', 'linux'].find((p) => document.documentElement.classList.contains(`platform-${p}`)) ?? 'other';

  const keyOf = (p: ParentRef): string =>
    p === 'Workspace' ? p : p.Collection ? `Collection:${p.Collection}` : `Folder:${p.Folder}`;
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

  /** Rows in source then item order; environments and globals sit indented under the collection before them. */
  const rows = $derived.by(() => {
    const out: Row[] = [];
    for (const source of batch?.sources ?? []) {
      if (source.error) {
        out.push({ kind: 'error', source, error: source.error });
        continue;
      }
      for (const item of source.items) {
        const indent = item.kind !== 'collection';
        const before = out.at(-1);
        if (indent && before?.kind === 'item' && !before.indent) before.parentOf = true;
        out.push({ kind: 'item', key: item.key, item, source, indent, parentOf: false });
      }
    }
    return out;
  });
  const chosen = $derived(rows.filter((r) => r.kind === 'item' && included[r.key]) as Extract<Row, { kind: 'item' }>[]);
  const requestCount = $derived(chosen.reduce((n, r) => n + r.item.requests, 0));
  const sum = (field: 'secrets' | 'scripts' | 'examples') => (batch?.sources ?? []).reduce((n, s) => n + s[field], 0);
  const secrets = $derived(sum('secrets'));
  const scripts = $derived(sum('scripts'));
  const examples = $derived(sum('examples'));
  /** Every warning with where it is: the source's warnings in order, then the batch's (which name a file). */
  const warnings = $derived([
    ...(batch?.sources ?? []).flatMap((s) => s.warnings.map((w) => ({ w, location: sourceLocation(s, w) }))),
    ...(batch?.warnings ?? []).map((w) => ({ w, location: String(w.args?.file ?? '') })),
  ]);
  const title = $derived(batch && picked.length > 0 ? t('import-title-files', { count: batch.inputs }) : t('import-title'));

  /** `<source> › <location>`, unless the location already starts with a collection of the source. */
  function sourceLocation(s: ImportSource, w: Diagnostic): string {
    const location = typeof w.args?.location === 'string' ? w.args.location : '';
    if (!location) return s.name;
    const own = s.items.some((i) => i.kind === 'collection' && location.startsWith(i.name));
    return own ? location : t('import-warning-location', { source: s.name, location });
  }

  /** The translated message of a warning, without the `location: ` its message may lead with. */
  function warningMessage(w: Diagnostic): string {
    const message = tCode(w.code, w.args);
    const location = typeof w.args?.location === 'string' ? w.args.location : '';
    return location && message.startsWith(`${location}: `) ? message.slice(location.length + 2) : message;
  }

  /** An item's identity across re-previews (keys are fresh each time). */
  const identity = (s: ImportSource, i: ImportItem) => JSON.stringify([s.path, i.kind, i.name]);

  async function show(load: () => Promise<ImportBatch>, from: string[]) {
    busy = true;
    error = null;
    try {
      const next = await load();
      // Items seen before keep the user's choice; new ones start at their default.
      const before = new Map<string, boolean>();
      for (const s of batch?.sources ?? []) for (const i of s.items) before.set(identity(s, i), included[i.key]);
      const choice: Record<string, boolean> = {};
      for (const s of next.sources) for (const i of s.items) choice[i.key] = before.get(identity(s, i)) ?? i.included_default;
      batch = next;
      included = choice;
      picked = from;
      step = 'review';
    } catch (e) {
      error = errorInfo(e);
    } finally {
      busy = false;
    }
  }

  /** Previews `more` on top of the batch's paths (a pasted batch is replaced): the union, in order, once.
   *  Ignored while a preview or commit runs. After an import, a fresh batch of only the paths not imported. */
  export function addPaths(more: string[]): Promise<void> {
    if (busy) return Promise.resolve();
    if (step === 'done') {
      const fresh: string[] = [];
      for (const p of more) if (!picked.includes(p) && !fresh.includes(p)) fresh.push(p);
      if (fresh.length === 0) return Promise.resolve();
      return show(() => ipc.call('import_preview_paths', { paths: fresh }), fresh);
    }
    const union = [...picked];
    for (const p of more) if (!union.includes(p)) union.push(p);
    if (union.length === 0 || (batch && union.length === picked.length)) return Promise.resolve();
    return show(() => ipc.call('import_preview_paths', { paths: union }), union);
  }

  const chosenPaths = (r: string | string[] | null): string[] => (r === null ? [] : Array.isArray(r) ? r : [r]);

  async function pick(directory: boolean): Promise<string[]> {
    const r = directory
      ? await open({ directory: true, title: t('import-title') })
      : await open({ multiple: true, directory: false, title: t('import-title') });
    return chosenPaths(r);
  }

  /** Source step: a new batch from the chosen files or folder. */
  async function choose(directory: boolean) {
    const chosen = await pick(directory);
    if (chosen.length === 0) return;
    await show(() => ipc.call('import_preview_paths', { paths: chosen }), chosen);
  }

  async function addFrom(directory: boolean) {
    const chosen = await pick(directory);
    if (chosen.length > 0) await addPaths(chosen);
  }

  function addFiles(e: MouseEvent) {
    void openContextMenu(e, [
      { id: 'import-add-files-files', label: t('import-add-files-files'), action: () => addFrom(false) },
      { id: 'import-add-files-folder', label: t('import-add-files-folder'), action: () => addFrom(true) },
    ]);
  }

  function previewText() {
    if (!text.trim()) return;
    batch = null;
    void show(() => ipc.call('import_preview_text', { text }), []);
  }

  async function undo(done: ImportReport) {
    const token = await workspace.remove(done.created);
    if (token !== undefined && done.environments.length > 0) notify.status('import-undo-env-kept');
  }

  /** All the warnings the preview showed, sources first, then the batch's. */
  const previewWarnings = (b: ImportBatch): Diagnostic[] => [...b.sources.flatMap((s) => s.warnings), ...b.warnings];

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
    if (!batch || busy || chosen.length === 0) return;
    const previewed = batch;
    const include = chosen.map((r) => r.key);
    busy = true;
    try {
      if (!get(env.snapshot)) await env.load();
      const expectedVarsRevision = get(env.snapshot)?.revision ?? 0;
      const done = await ipc.call('import_commit', { id: previewed.id, parent: target, include, expectedVarsRevision });
      report = done;
      step = 'done';
      notify.status(
        'import-done',
        { count: done.created.length },
        { undo: () => undo(done), warnings: commitAdded(previewWarnings(previewed), done.warnings) },
      );
    } catch (e) {
      const info = errorInfo(e);
      notify.error(info);
      if (info.code === 'vars.stale_revision') await env.load();
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (paths?.length) void addPaths(paths);
  });
</script>

<Sheet title={t('import-title')} width="lg" flush testid="import-dialog" {onclose}>
  {#snippet head(titleId)}
    <header class="head">
      <span class="heading">
        <b id={titleId}>{title}</b>
        <span class="cap" data-testid="import-caption">
          {dropped ? t('import-caption-dropped', { platform: dropPlatform }) : t('import-hint')}
        </span>
      </span>
      <!-- The steps only show where the import is; the buttons below move between them. -->
      <Segmented options={STEPS} value={step} readonly label={t('import-steps')} />
    </header>
  {/snippet}

  {#if step === 'source'}
    <div class="pad">
      <Card>
        <FormRow label={t('import-file-label')}>
          <span class="picks">
            <Button testid="import-pick" disabled={busy} onclick={() => choose(false)}>{t('import-pick')}</Button>
            <Button testid="import-pick-folder" disabled={busy} onclick={() => choose(true)}>
              {t('import-pick-folder')}
            </Button>
          </span>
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
  {:else if step === 'review' && batch}
    <div class="review">
      <div class="left">
        <div class="frame">
          <Table aria-label={t('import-review-contents')}>
            <thead>
              <tr>
                <th class="cc"></th>
                <th>{t('import-col-item')}</th>
                <th class="format">{t('import-review-format')}</th>
                <th class="num">{t('import-col-requests')}</th>
              </tr>
            </thead>
            <tbody>
              {#each rows as row, i (row.kind === 'item' ? row.key : `error-${i}`)}
                {#if row.kind === 'error'}
                  <!-- A source the engine could not read: a row of the table with nothing to include. -->
                  <tr data-testid="import-row" data-kind="error">
                    <td class="cc"></td>
                    <td class="wrap" colspan="3" data-testid="import-row-error" data-code={row.error.code}>
                      <span class="mono dim">{row.source.name}</span>
                      <span class="st err">{tCode(row.error.code, { message: row.error.message, ...row.error.detail })}</span>
                    </td>
                  </tr>
                {:else}
                  {@const dim = !included[row.key]}
                  <tr
                    data-testid="import-row"
                    data-key={row.key}
                    data-kind={row.item.kind}
                    data-dim={dim ? 'true' : undefined}
                    class={{ indent: row.indent, off: dim }}
                  >
                    <td class="cc" data-testid="import-row-check">
                      <Check
                        checked={included[row.key]}
                        label={t('import-row-include', { name: row.item.name })}
                        onchange={(e) => (included[row.key] = e.currentTarget.checked)}
                      />
                    </td>
                    <td class="item">
                      {#if row.item.kind === 'collection'}
                        <span aria-hidden="true">{row.parentOf ? '▾' : '▸'}</span>
                        <b data-testid="import-row-name">{row.item.name}</b>
                        <span class="dim mono" data-testid="import-row-file">
                          {row.source.format === 'bruno'
                            ? t('import-row-folder', { name: row.source.name, count: row.source.files })
                            : row.source.name}
                        </span>
                      {:else if row.item.kind === 'environment'}
                        {t('import-row-environment', { name: row.item.name, rename: row.item.rename ?? 'none' })}
                      {:else}
                        {t('import-row-globals', { count: row.item.variables })}
                      {/if}
                    </td>
                    <td class:dim={row.indent || dim} data-testid="import-row-format">
                      {row.source.format ? t(`import-format-${row.source.format}`, { label: row.source.plugin?.label ?? '' }) : ''}
                    </td>
                    <td class="mono" class:dim data-testid="import-row-requests">
                      {row.indent ? '' : row.item.requests}
                    </td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </Table>
        </div>
        <div class="box">
          <div class="frow">
            <span class="l" id="{uid}-into">{t('import-into')}</span>
            <PopUp testid="import-into" options={targets} bind:value={into} aria-labelledby="{uid}-into" />
          </div>
          {#if secrets > 0}
            <div class="frow" data-testid="import-secrets">
              <span class="l">
                <span>{t('import-secrets')}</span>
                {#if batch.secret_names.length > 0}
                  <small data-testid="import-secret-names">{batch.secret_names.join(', ')}</small>
                {:else}
                  <small>{t('import-secrets-hint', { platform })}</small>
                {/if}
              </span>
              <span>{t('import-secrets-to', { count: secrets, platform })}</span>
            </div>
          {/if}
          {#if scripts > 0 || examples > 0}
            <div class="frow">
              <span class="l">
                <span>{t('import-scripts-examples')}</span>
                <small data-testid="import-scripts-examples">{t('import-scripts-examples-hint', { scripts, examples })}</small>
              </span>
            </div>
          {/if}
        </div>
      </div>
      <div class="right">
        {#if warnings.length > 0}
          <b id="{uid}-warnings" class="count">{t('import-warnings-count', { count: warnings.length })}</b>
          <div class="frame">
            <Table aria-labelledby="{uid}-warnings">
              <tbody>
                {#each warnings as { w, location }, i (i)}
                  <tr data-testid="import-warning" data-code={w.code}>
                    <td class="wrap">
                      <!-- Read as the full message (location first); shown message first, location under it. -->
                      <span class="warning">
                        <span class="mono dim" data-testid="import-warning-location">{location}</span><span class="sr">: </span>
                        <span class="st warn mid">{warningMessage(w)}</span>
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
        {#if error}
          <p class="error" role="alert">{tCode(error.code, { message: error.message, ...error.detail })}</p>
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
        <Button testid="import-add-files" disabled={busy} onclick={addFiles}>{t('import-add-files')}</Button>
        <span class="sp"></span>
      {/if}
      <Button testid="import-cancel" onclick={onclose}>{t('import-cancel')}</Button>
      <Button variant="default" testid="import-commit" disabled={!batch || busy || chosen.length === 0} onclick={commit}>
        {step === 'review' && requestCount > 0 ? t('import-commit-requests', { count: requestCount }) : t('import-commit')}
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
  .picks {
    display: inline-flex;
    flex-wrap: wrap;
    gap: var(--s2);
  }
  .item {
    max-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Environments and globals sit under the collection before them (the width of its mark). */
  .indent .item {
    padding-inline-start: calc(var(--s1) * 6.5);
  }
  /* A row left out of the import: its name reads secondary, like the rest of its cells. */
  .off b {
    color: var(--fg-2);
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
