<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onDestroy, untrack } from 'svelte';
  import { EditorView } from '@codemirror/view';
  import type { Body_Serialize, KeyValue_Serialize, MultipartPart_Serialize, RawLang, VariableContext } from '../../bindings';
  import { createEditor } from '../../cm';
  import { registerCommands } from '../../commands';
  import { classifyToken, updateVariableContext, variableExtensions } from '../../cm/variables';
  import { t } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { tabs } from '../../stores/tabs';
  import { workspace } from '../../stores/workspace';
  import { vars } from '../../stores/vars';
  import { notify } from '../../stores/notify';
  import { askTemplateName, pickBodySnippet } from '../../stores/templates';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Table from '../../ui/Table.svelte';
  import { tokenizeTemplate } from '../../template-tokens';
  import { holdEdits } from '../editor/pending';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';

  // Body of request `id`: raw text in CodeMirror, form fields, multipart parts or a binary file.
  // Picked files are stored exactly as the engine's `workspace_relative_path` returns them. Every body
  // the engine accepted for `id` is handed to `onchange`.
  let { id, onchange }: { id: string; onchange?: (body: Body_Serialize) => void } = $props();

  type Mode = RawLang | 'none' | 'form_urlencoded' | 'multipart' | 'binary' | 'graphql';
  /** Body types in the picker, structured first, then text, then the rest. */
  const MODES: { mode: Mode; key: string }[] = [
    { mode: 'form_urlencoded', key: 'body-mode-form' },
    { mode: 'multipart', key: 'body-mode-multipart' },
    { mode: 'json', key: 'body-mode-json' },
    { mode: 'xml', key: 'body-mode-xml' },
    { mode: 'html', key: 'body-mode-html' },
    { mode: 'javascript', key: 'body-mode-javascript' },
    { mode: 'text', key: 'body-mode-text' },
    { mode: 'binary', key: 'body-mode-binary' },
    { mode: 'none', key: 'body-mode-none' },
    // Turns the request into a GraphQL request (its own editor), not a body type of HTTP.
    { mode: 'graphql', key: 'request-kind-graphql' },
  ];
  const modeOptions = $derived(MODES.map((m) => ({ value: m.mode, label: t(m.key) })));
  const partKinds = $derived([
    { value: 'text' as const, label: t('body-part-kind-text') },
    { value: 'file' as const, label: t('body-part-kind-file') },
  ]);
  const FORMATTABLE: RawLang[] = ['json', 'xml'];
  /** Typing settles this long before the text is sent to the draft. */
  const EDIT_DELAY_MS = 300;

  let body = $state<Body_Serialize | null>(null);
  let host = $state<HTMLElement>();
  let view: EditorView | null = null;
  let pending: { id: string; body: Body_Serialize } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  // The GraphQL body has its own editor; here it shows as no HTTP body.
  const mode = $derived<Mode | null>(
    body ? (body.type === 'raw' ? body.lang : body.type === 'graphql' ? 'none' : body.type) : null,
  );
  const lang = $derived<RawLang | null>(body?.type === 'raw' ? body.lang : null);

  $effect(() => {
    const current = id;
    body = null;
    ipc
      .call('request_get', { id: current })
      .then((draft) => {
        if (current === id) body = draft.request.body ?? { type: 'none' };
      })
      .catch((e) => notify.error(errorInfo(e)));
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

  /** Sizes of the files the body points at, by path; a path is missing while unknown or unreadable. */
  let sizes = $state<Record<string, number>>({});
  const filePaths = $derived.by(() => {
    if (body?.type === 'binary') return body.path ? [body.path] : [];
    if (body?.type !== 'multipart') return [];
    return body.parts.flatMap((p) => (p.value.type === 'file' && p.value.path ? [p.value.path] : []));
  });

  $effect(() => {
    for (const path of filePaths) {
      if (untrack(() => path in sizes)) continue;
      ipc
        .call('workspace_file_size', { path })
        .then((size) => (sizes[path] = size))
        // A missing or unreadable file shows its name only; sending reports the error.
        .catch(() => {});
    }
  });

  /** Caret of the raw editor, 1-based. */
  let caret = $state({ line: 1, col: 1 });
  const rawText = $derived(body?.type === 'raw' ? body.text : '');
  const rawBytes = $derived(new TextEncoder().encode(rawText).length);
  /** Distinct variables of the raw text the variable context reports as undefined. */
  const undefinedCount = $derived(
    new Set(
      tokenizeTemplate(rawText)
        .filter((tok) => tok.kind === 'variable' && classifyToken(tok, context, { type: 'body' }) === 'undefined')
        .map((tok) => tok.name),
    ).size,
  );

  function trackCaret(v: EditorView) {
    const head = v.state.selection.main.head;
    const line = v.state.doc.lineAt(head);
    caret = { line: line.number, col: head - line.from + 1 };
  }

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
      extensions: [
        variableExtensions(untrack(() => context)),
        EditorView.updateListener.of((u) => {
          if (u.selectionSet || u.docChanged) trackCaret(u.view);
        }),
      ],
    });
    caret = { line: 1, col: 1 };
    return () => {
      flush();
      releaseSnippets();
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
      notify.error(errorInfo(e));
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
    if (next === 'graphql') void workspace.setRequestKind(id, 'graphql');
    else if (next === 'none') edit(id, { type: 'none' });
    else if (next === 'form_urlencoded') edit(id, { type: 'form_urlencoded', fields: [] });
    else if (next === 'multipart') edit(id, { type: 'multipart', parts: [] });
    else if (next === 'binary') edit(id, { type: 'binary', path: '' });
    else {
      const raw: Body_Serialize = { type: 'raw', lang: next, text };
      body = raw;
      edit(id, raw);
    }
  }

  // ---------------------------------------------------------------- snippets

  /** Removes the body snippet commands this editor added, while it has them. */
  let stopSnippets: (() => void) | null = null;

  /** Focus entering the text editor gives the palette's body snippet commands to it. */
  function onFocusIn() {
    if (stopSnippets || !view) return;
    stopSnippets = registerCommands({
      'snippet-save-body': { run: saveSnippet },
      'snippet-insert': { run: insertSnippet },
    });
    document.addEventListener('focusin', onFocusElsewhere);
  }

  /** The commands stay while focus is in a dialog opened over the editor (the palette, a prompt). */
  function onFocusElsewhere(e: FocusEvent) {
    const at = e.target instanceof Element ? e.target : null;
    if (at && (host?.contains(at) || at.closest('[role="dialog"], [role="alertdialog"]'))) return;
    releaseSnippets();
  }

  function releaseSnippets() {
    stopSnippets?.();
    stopSnippets = null;
    document.removeEventListener('focusin', onFocusElsewhere);
  }

  onDestroy(releaseSnippets);

  /** Saves the selected text, else the whole text, as a body snippet (its name asked first). */
  function saveSnippet() {
    if (!view) return;
    const { from, to } = view.state.selection.main;
    const text = from === to ? view.state.doc.toString() : view.state.sliceDoc(from, to);
    askTemplateName({ kind: 'snippet', headers: [], body: text });
  }

  /** Inserts the body of a snippet chosen in the palette at the cursor, as one undoable edit. */
  async function insertSnippet() {
    const target = view;
    if (!target) return;
    const path = await pickBodySnippet();
    if (!path) return;
    const content = await ipc.call('template_read', { path });
    const text = content.kind === 'snippet' ? content.snippet.body : null;
    if (!text || target !== view) return;
    target.dispatch(target.state.replaceSelection(text), { scrollIntoView: true, userEvent: 'input.paste' });
  }

  async function format() {
    if (!view || !lang) return;
    const target = view;
    try {
      const pretty = await ipc.call('request_format_body', { lang, text: target.state.doc.toString() });
      target.dispatch({ changes: { from: 0, to: target.state.doc.length, insert: pretty } });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Asks for a file and returns its path as the engine stores it, or null (cancelled / refused). */
  async function pickFile(): Promise<string | null> {
    const abs = await open({ multiple: false, directory: false, title: t('body-pick-title') });
    if (typeof abs !== 'string') return null;
    try {
      return await ipc.call('workspace_relative_path', { path: abs });
    } catch (e) {
      notify.error(errorInfo(e));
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
    <div class="bar sub">
      <PopUp
        testid="body-mode"
        plain
        aria-label={t('body-mode-label')}
        size="sm"
        value={mode ?? 'none'}
        options={modeOptions}
        onchange={setMode}
      />
      {#if lang && FORMATTABLE.includes(lang)}
        <span class="sp"></span>
        <Button variant="link" testid="body-format" onclick={format}>{t('body-format')}</Button>
      {/if}
    </div>

    {#if body.type === 'raw'}
      <div class="code" bind:this={host} onfocusin={onFocusIn}></div>
      <div class="bar bot footer" data-testid="body-footer">
        <span>{t('body-footer-pos', { line: caret.line, col: caret.col })}</span> <span>·</span>
        <span>{formatSize(rawBytes)}</span>
        {#if undefinedCount > 0}<span class="sp"></span>
          <span class="warn">{t('body-footer-undefined', { count: undefinedCount })}</span>{/if}
      </div>
    {:else if body.type === 'none'}
      <Empty>{t('body-none')}</Empty>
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
            <Button variant="plain" size="sm" onclick={() => setFields(fields.filter((_, j) => j !== i))}
              >{t('body-field-remove')}</Button
            >
          </div>
        {/each}
        <span class="add">
          <Button variant="link" onclick={() => setFields([...fields, { key: '', value: '' }])}>{t('body-field-add')}</Button>
        </span>
      </div>
    {:else if body.type === 'multipart'}
      {@const parts = body.parts}
      <div class="parts">
        <Table>
          <colgroup>
            <col class="col-on" />
            <col />
            <col class="col-kind" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th scope="col" class="cc"><span class="visually-hidden">{t('body-field-enabled')}</span></th>
              <th scope="col">{t('body-field-key')}</th>
              <th scope="col">{t('body-col-type')}</th>
              <th scope="col">{t('body-field-value')}</th>
            </tr>
          </thead>
          <tbody>
            {#each parts as part, i (i)}
              <tr>
                <td class="cc">
                  <input
                    type="checkbox"
                    aria-label={t('body-field-enabled')}
                    checked={part.enabled ?? true}
                    onchange={(e) => setParts(replace(parts, i, { ...part, enabled: e.currentTarget.checked }))}
                  />
                </td>
                <td class="mono">
                  <input
                    class="cell mono"
                    aria-label={t('body-field-name')}
                    placeholder={t('body-field-key')}
                    value={part.name}
                    onchange={(e) => setParts(replace(parts, i, { ...part, name: e.currentTarget.value }))}
                  />
                </td>
                <td class="kind">
                  <PopUp
                    plain
                    size="sm"
                    aria-label={t('body-part-kind')}
                    value={part.value.type}
                    options={partKinds}
                    onchange={(kind) =>
                      setParts(
                        replace(parts, i, {
                          ...part,
                          value: kind === 'file' ? { type: 'file', path: '' } : { type: 'text', value: '' },
                        }),
                      )}
                  />
                </td>
                <td class="part-value">
                  <span class="value">
                    {#if part.value.type === 'file'}
                      {@const path = part.value.path}
                      <button
                        type="button"
                        class="tag pick"
                        data-testid="multipart-pick"
                        data-index={i}
                        title={path || undefined}
                        aria-label={path ? `${t('body-pick-file')} ${fileName(path)}` : t('body-pick-file')}
                        onclick={() => pickPart(parts, i)}>{path ? fileName(path) : t('body-pick-file')}</button
                      >
                      {#if path}
                        <span class="meta">
                          {#if sizes[path] !== undefined}<span class="size">{formatSize(sizes[path])}</span> ·{/if}
                          <span class:auto={!part.value.content_type}>{part.value.content_type || t('body-mime-auto')}</span>
                        </span>
                      {/if}
                    {:else}
                      <span class="field mono">
                        <input
                          class="cell mono"
                          aria-label={t('body-field-value')}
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
                  </span>
                  <span class="remove">
                    <Button variant="plain" size="sm" onclick={() => setParts(parts.filter((_, j) => j !== i))}
                      >{t('body-field-remove')}</Button
                    >
                  </span>
                </td>
              </tr>
            {/each}
            <tr>
              <td class="cc"></td>
              <td colspan="3">
                <button
                  type="button"
                  class="add-part"
                  onclick={() => setParts([...parts, { name: '', enabled: true, value: { type: 'text', value: '' } }])}
                  >{t('body-part-add')}</button
                >
              </td>
            </tr>
          </tbody>
        </Table>
      </div>
      <div class="bar bot footer">{t('body-multipart-footer')}</div>
    {:else if body.type === 'binary'}
      <div class="binary">
        <Card>
          <div class="binary-row">
            <span class="file" data-testid="binary-file-info" title={body.path}
              >{body.path
                ? fileName(body.path) + (sizes[body.path] === undefined ? '' : ` · ${formatSize(sizes[body.path])}`)
                : t('body-file-none')}</span
            >
            <Button testid="binary-pick" onclick={pickBinary}>{t('body-pick-file')}</Button>
          </div>
        </Card>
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
  .code {
    flex: 1;
    min-block-size: calc(var(--s8) * 4);
    /* Clip, not hidden: focus in the editor scrolls its own scroller only. */
    overflow: clip;
  }
  .footer {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
  }
  .warn {
    color: var(--warn);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    padding: var(--s2) var(--s3);
    overflow: auto;
  }
  .row {
    display: flex;
    gap: var(--s2);
    align-items: center;
  }
  .row input:not([type='checkbox']) {
    flex: 1;
    min-inline-size: 0;
  }
  .parts {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  .col-on {
    inline-size: calc(var(--s1) * 8.5);
  }
  .col-kind {
    inline-size: calc(var(--s1) * 20);
  }
  /* Remove shows at the row's end on hover, over the value cell. */
  .part-value {
    position: relative;
  }
  .remove {
    position: absolute;
    inset-block: 0;
    inset-inline-end: 0;
    display: flex;
    align-items: center;
    padding-inline: var(--s1);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  tr:hover .remove,
  .remove:focus-within {
    opacity: 1;
  }
  @media (hover: none) {
    .remove {
      opacity: 1;
    }
  }
  .pick {
    border: 0;
    cursor: default;
  }
  .meta {
    color: var(--fg-2);
    white-space: nowrap;
  }
  .add-part {
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-2);
    font: inherit;
  }
  .add-part:hover {
    color: var(--fg);
  }
  .cell {
    inline-size: 100%;
    box-sizing: border-box;
    border: 0;
    background: none;
  }
  .value {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
  }
  .auto {
    color: var(--fg-2);
  }
  .size {
    font-variant-numeric: tabular-nums;
    color: var(--fg-2);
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
    padding-inline: var(--s3);
  }
  .binary {
    padding: var(--s3);
  }
  .binary-row {
    display: flex;
    gap: var(--s3);
    align-items: center;
    padding: var(--s2) var(--s3);
  }
</style>
