<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { untrack } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import type { Body_Serialize, KeyValue_Serialize, MultipartPart_Serialize, RawLang, VariableContext } from '../../bindings';
  import { createEditor } from '../../cm';
  import { updateVariableContext, variableExtensions } from '../../cm/variables';
  import { t } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { tabs } from '../../stores/tabs';
  import { vars } from '../../stores/vars';
  import { toasts } from '../../stores/toasts';
  import EmptyState from '../common/EmptyState.svelte';
  import { holdEdits } from '../editor/pending';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';

  // Body of request `id`: raw text in CodeMirror, form fields, multipart parts or a binary file.
  // Picked files are stored exactly as the engine's `workspace_relative_path` returns them. Every body
  // the engine accepted for `id` is handed to `onchange`.
  let { id, onchange }: { id: string; onchange?: (body: Body_Serialize) => void } = $props();

  type Mode = RawLang | 'none' | 'form_urlencoded' | 'multipart' | 'binary';
  /** Body types in the picker, grouped by what the body holds. */
  const GROUPS: { key: string; modes: { mode: Mode; key: string }[] }[] = [
    {
      key: 'body-mode-group-structured',
      modes: [
        { mode: 'form_urlencoded', key: 'body-mode-form' },
        { mode: 'multipart', key: 'body-mode-multipart' },
      ],
    },
    {
      key: 'body-mode-group-text',
      modes: [
        { mode: 'json', key: 'body-mode-json' },
        { mode: 'xml', key: 'body-mode-xml' },
        { mode: 'html', key: 'body-mode-html' },
        { mode: 'javascript', key: 'body-mode-javascript' },
        { mode: 'text', key: 'body-mode-text' },
      ],
    },
    {
      key: 'body-mode-group-other',
      modes: [
        { mode: 'binary', key: 'body-mode-binary' },
        { mode: 'none', key: 'body-mode-none' },
      ],
    },
  ];
  const FORMATTABLE: RawLang[] = ['json', 'xml'];
  /** Typing settles this long before the text is sent to the draft. */
  const EDIT_DELAY_MS = 300;

  let body = $state<Body_Serialize | null>(null);
  let host = $state<HTMLElement>();
  let view: EditorView | null = null;
  let pending: { id: string; body: Body_Serialize } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const mode = $derived<Mode | null>(body ? (body.type === 'raw' ? body.lang : body.type) : null);
  const lang = $derived<RawLang | null>(body?.type === 'raw' ? body.lang : null);

  $effect(() => {
    const current = id;
    body = null;
    ipc
      .call('request_get', { id: current })
      .then((draft) => {
        if (current === id) body = draft.request.body ?? { type: 'none' };
      })
      .catch((e) => toasts.error(errorInfo(e)));
  });

  /** Variables of the request, for template highlighting in the editor and the form fields. */
  let context = $state<VariableContext | null>(null);
  /** What a form or multipart text value holds while it is being typed in (committed on `change`), so its overlay follows the keystrokes. */
  let typed = $state<Record<string, string>>({});
  $effect(() => vars.context(id).subscribe((c) => (context = c)));
  $effect(() => {
    const c = context;
    if (view) updateVariableContext(view, c);
  });

  const binaryPath = $derived(body?.type === 'binary' ? body.path : '');
  /** Size of the binary body file; `null` while unknown or when the file cannot be read. */
  let binarySize = $state<number | null>(null);

  $effect(() => {
    const path = binaryPath;
    binarySize = null;
    if (!path) return;
    ipc
      .call('workspace_file_size', { path })
      .then((size) => {
        if (path === binaryPath) binarySize = size;
      })
      // A missing or unreadable file shows its name only; sending reports the error.
      .catch(() => {});
  });

  // One CodeMirror view per request and language; the view owns the text while it lives.
  $effect(() => {
    const current = id;
    const l = lang;
    if (!host || !l) return;
    const doc = untrack(() => (body?.type === 'raw' ? body.text : ''));
    view = createEditor({
      parent: host,
      doc,
      lang: l,
      onChange: (text) => schedule(current, { type: 'raw', lang: l, text }),
      extensions: variableExtensions(untrack(() => context)),
    });
    return () => {
      flush();
      view?.destroy();
      view = null;
    };
  });

  async function edit(target: string, next: Body_Serialize) {
    try {
      const draft = await ipc.call('request_edit', { id: target, edit: { Body: next } });
      tabs.markDirty(target, draft.dirty);
      if (target === id) onchange?.(draft.request.body ?? next);
      if (target === id && next.type !== 'raw') body = draft.request.body ?? next;
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function schedule(target: string, next: Body_Serialize) {
    body = next;
    pending = { id: target, body: next };
    clearTimeout(timer);
    timer = setTimeout(flush, EDIT_DELAY_MS);
  }

  /** The latest text edit sent to the engine. */
  let sent: Promise<void> = Promise.resolve();

  function flush(): Promise<void> {
    clearTimeout(timer);
    if (pending) sent = edit(pending.id, pending.body);
    pending = null;
    return sent;
  }

  // Send and save first commit text still waiting for the typing pause.
  $effect(() => holdEdits(flush));

  function setMode(next: Mode) {
    const text = body?.type === 'raw' ? body.text : '';
    flush();
    if (next === 'none') edit(id, { type: 'none' });
    else if (next === 'form_urlencoded') edit(id, { type: 'form_urlencoded', fields: [] });
    else if (next === 'multipart') edit(id, { type: 'multipart', parts: [] });
    else if (next === 'binary') edit(id, { type: 'binary', path: '' });
    else {
      const raw: Body_Serialize = { type: 'raw', lang: next, text };
      body = raw;
      edit(id, raw);
    }
  }

  async function format() {
    if (!view || !lang) return;
    const target = view;
    try {
      const pretty = await ipc.call('request_format_body', { lang, text: target.state.doc.toString() });
      target.dispatch({ changes: { from: 0, to: target.state.doc.length, insert: pretty } });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  /** Asks for a file and returns its path as the engine stores it, or null (cancelled / refused). */
  async function pickFile(): Promise<string | null> {
    const abs = await open({ multiple: false, directory: false, title: t('body-pick-title') });
    if (typeof abs !== 'string') return null;
    try {
      return await ipc.call('workspace_relative_path', { path: abs });
    } catch (e) {
      toasts.error(errorInfo(e));
      return null;
    }
  }

  function fileName(path: string): string {
    return path.split(/[\\/]/).pop() ?? path;
  }

  function setFields(fields: KeyValue_Serialize[]) {
    edit(id, { type: 'form_urlencoded', fields });
  }

  function setParts(parts: MultipartPart_Serialize[]) {
    edit(id, { type: 'multipart', parts });
  }

  function replace<T>(list: T[], index: number, item: T): T[] {
    return list.map((x, i) => (i === index ? item : x));
  }

  async function pickPart(parts: MultipartPart_Serialize[], index: number) {
    const path = await pickFile();
    if (path !== null) setParts(replace(parts, index, { ...parts[index], value: { type: 'file', path } }));
  }

  async function pickBinary() {
    const path = await pickFile();
    if (path !== null) edit(id, { type: 'binary', path });
  }
</script>

<section class="body" data-testid="body-editor" aria-label={t('body-label')}>
  {#if body}
    <div class="toolbar">
      <select
        data-testid="body-mode"
        aria-label={t('body-mode-label')}
        value={mode}
        onchange={(e) => setMode(e.currentTarget.value as Mode)}
      >
        {#each GROUPS as g (g.key)}
          <optgroup label={t(g.key)}>
            {#each g.modes as m (m.mode)}
              <option value={m.mode}>{t(m.key)}</option>
            {/each}
          </optgroup>
        {/each}
      </select>
      {#if lang && FORMATTABLE.includes(lang)}
        <button type="button" class="subtle" data-testid="body-format" onclick={format}>{t('body-format')}</button>
      {/if}
    </div>

    {#if body.type === 'raw'}
      <div class="code" bind:this={host}></div>
    {:else if body.type === 'none'}
      <EmptyState message={t('body-none')} />
    {:else if body.type === 'form_urlencoded'}
      {@const fields = body.fields}
      <div class="rows">
        {#each fields as field, i (i)}
          <div class="row">
            <input
              type="checkbox"
              aria-label={t('body-field-enabled')}
              checked={field.enabled ?? true}
              onchange={(e) => setFields(replace(fields, i, { ...field, enabled: e.currentTarget.checked }))}
            />
            <input
              class="mono"
              placeholder={t('body-field-key')}
              value={field.key}
              onchange={(e) => setFields(replace(fields, i, { ...field, key: e.currentTarget.value }))}
            />
            <span class="field mono">
              <input
                class="mono"
                placeholder={t('body-field-value')}
                value={field.value}
                oninput={(e) => (typed[`form:${i}`] = e.currentTarget.value)}
                onchange={(e) => {
                  delete typed[`form:${i}`];
                  setFields(replace(fields, i, { ...field, value: e.currentTarget.value }));
                }}
              />
              {#if context}<TemplateOverlay
                  value={typed[`form:${i}`] ?? field.value}
                  {context}
                  field={{ type: 'form', index: i, part: 'value' }}
                />{/if}
            </span>
            <button type="button" class="subtle" onclick={() => setFields(fields.filter((_, j) => j !== i))}
              >{t('body-field-remove')}</button
            >
          </div>
        {/each}
        <button type="button" class="subtle add" onclick={() => setFields([...fields, { key: '', value: '' }])}
          >{t('body-field-add')}</button
        >
      </div>
    {:else if body.type === 'multipart'}
      {@const parts = body.parts}
      <div class="rows">
        {#each parts as part, i (i)}
          <div class="row">
            <input
              type="checkbox"
              aria-label={t('body-field-enabled')}
              checked={part.enabled ?? true}
              onchange={(e) => setParts(replace(parts, i, { ...part, enabled: e.currentTarget.checked }))}
            />
            <input
              class="mono"
              placeholder={t('body-field-name')}
              value={part.name}
              onchange={(e) => setParts(replace(parts, i, { ...part, name: e.currentTarget.value }))}
            />
            <select
              aria-label={t('body-part-kind')}
              value={part.value.type}
              onchange={(e) =>
                setParts(
                  replace(parts, i, {
                    ...part,
                    value: e.currentTarget.value === 'file' ? { type: 'file', path: '' } : { type: 'text', value: '' },
                  }),
                )}
            >
              <option value="text">{t('body-part-kind-text')}</option>
              <option value="file">{t('body-part-kind-file')}</option>
            </select>
            {#if part.value.type === 'file'}
              {@const path = part.value.path}
              <span class="file" title={path}>{path ? fileName(path) : t('body-file-none')}</span>
              <button type="button" data-testid="multipart-pick" data-index={i} onclick={() => pickPart(parts, i)}
                >{t('body-pick-file')}</button
              >
            {:else}
              <span class="field mono">
                <input
                  class="mono"
                  placeholder={t('body-field-value')}
                  value={part.value.value}
                  oninput={(e) => (typed[`multipart:${i}`] = e.currentTarget.value)}
                  onchange={(e) => {
                    delete typed[`multipart:${i}`];
                    setParts(replace(parts, i, { ...part, value: { type: 'text', value: e.currentTarget.value } }));
                  }}
                />
                {#if context}<TemplateOverlay
                    value={typed[`multipart:${i}`] ?? part.value.value}
                    {context}
                    field={{ type: 'multipart', index: i, part: 'value' }}
                  />{/if}
              </span>
            {/if}
            <button type="button" class="subtle" onclick={() => setParts(parts.filter((_, j) => j !== i))}
              >{t('body-field-remove')}</button
            >
          </div>
        {/each}
        <button
          type="button"
          class="subtle add"
          onclick={() => setParts([...parts, { name: '', enabled: true, value: { type: 'text', value: '' } }])}
          >{t('body-field-add')}</button
        >
      </div>
    {:else if body.type === 'binary'}
      <div class="binary">
        <span class="file" data-testid="binary-file-info" title={body.path}
          >{body.path
            ? fileName(body.path) + (binarySize === null ? '' : ` · ${formatSize(binarySize)}`)
            : t('body-file-none')}</span
        >
        <button type="button" data-testid="binary-pick" onclick={pickBinary}>{t('body-pick-file')}</button>
      </div>
    {/if}
  {/if}
</section>

<style>
  .body {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .toolbar {
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .code {
    flex: 1;
    min-block-size: calc(var(--space-8) * 4);
    overflow: hidden;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-5);
    overflow: auto;
  }
  .row {
    display: flex;
    gap: var(--space-4);
    align-items: center;
  }
  .row input:not([type='checkbox']) {
    flex: 1;
    min-inline-size: 0;
  }
  /* A value field and its template overlay share one box. */
  .field {
    position: relative;
    display: flex;
    flex: 1;
    min-inline-size: 0;
  }
  .mono,
  .file {
    font-family: var(--editor-font);
  }
  .file {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .add {
    align-self: flex-start;
  }
  .binary {
    display: flex;
    gap: var(--space-5);
    align-items: center;
    padding: var(--space-5);
  }
</style>
