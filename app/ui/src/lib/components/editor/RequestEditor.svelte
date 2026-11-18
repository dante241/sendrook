<script lang="ts">
  import { untrack } from 'svelte';
  import type {
    Auth,
    Auth_Deserialize,
    AutoHeader_Serialize,
    KeyValue_Deserialize,
    KeyValue_Serialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    Request_Serialize,
    VariableContext,
  } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { HEADER_NAMES, headerValues, matching } from '../../data/headers';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { settings } from '../../stores/settings';
  import { tabs } from '../../stores/tabs';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import InheritedAuth from '../auth/InheritedAuth.svelte';
  import OAuth2Panel from '../auth/OAuth2Panel.svelte';
  import BodyEditor from '../body/BodyEditor.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import DescriptionEditor from '../docs/DescriptionEditor.svelte';
  import ExampleList from '../examples/ExampleList.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import RequestSettings from '../request-settings/RequestSettings.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import { vars } from '../../stores/vars';
  import InheritedHeaders from './InheritedHeaders.svelte';
  import { holdEdits } from './pending';
  import RequestTabs from './RequestTabs.svelte';
  import { defaultTab, rememberTab, rememberedTab, type RequestTab } from './request-tabs';

  // Editor of request `id`. The engine owns the request: every change is one `request_edit` and the
  // returned draft (URL split into params and path params, curl parsed, …) is what is shown. The Send
  // button calls `onsend`, or `oncancel` while `sending`; opening a saved example from the Examples
  // sub-tab is handed to `onopenexample`.
  let {
    id,
    sending = false,
    onsend,
    oncancel,
    onopenexample,
  }: {
    id: string;
    sending?: boolean;
    onsend?: () => void;
    oncancel?: () => void;
    onopenexample?: (exampleId: string) => void;
  } = $props();

  const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];
  /** The method field is as wide as the longest standard method (`OPTIONS`). */
  const METHOD_CHARS = Math.max(...METHODS.map((m) => m.length));

  let request = $state<Request_Serialize | null>(null);
  let auto = $state<AutoHeader_Serialize[]>([]);
  /** Bumped when the whole draft is replaced from outside this editor (curl import, disk version taken),
   *  so panels holding their own copy of the request reload it. */
  let revision = $state(0);
  let urlEl = $state<HTMLInputElement>();
  /** URL bar text typed but not committed yet, so the template overlay follows the typing. */
  let typedUrl = $state<string | null>(null);
  /** Variables of this request for the template overlays (`vars_context`); none until loaded. */
  let context = $state<VariableContext | null>(null);
  $effect(() => vars.context(id).subscribe((c) => (context = c)));
  let inherited = $state<{ reload: () => Promise<void> }>();
  /** Edits run one after another so drafts come back in the order they were made. */
  let queue: Promise<unknown> = Promise.resolve();

  const params = $derived(request?.params ?? []);
  const pathParams = $derived(request?.path_params ?? []);
  const headers = $derived(request?.headers ?? []);
  /** The request's auth; absent = inherit (the model's default). */
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  /** Folder or collection whose settings are open from the inherited-auth line. */
  let configuring = $state<string | null>(null);
  // The request's own headers decide which inherited ones are replaced or turned off: re-read them on change.
  const headersKey = $derived(JSON.stringify(headers));
  $effect(() => {
    void headersKey;
    untrack(() => void inherited?.reload());
  });
  const shownUrl = $derived(request ? composeUrl(request.url, params) : '');
  /** Shortcut named on the Send / Cancel button; none when the user removed it. */
  const shortcut = $derived.by(() => {
    const b = effectiveBindings($settings?.shortcuts ?? {}).get(sending ? 'cancel' : 'send')?.[0];
    return b ? bindingLabel(b) : null;
  });

  /** Sub-tab shown for `id`: fixed when its draft first loads (remembered, else the default rule), so
   *  later edits such as clearing the body never move it; changed only by the user. */
  let selection = $state<{ id: string; tab: RequestTab } | null>(null);
  const tab = $derived<RequestTab>(selection?.id === id ? selection.tab : (rememberedTab(id) ?? 'params'));
  const counts = $derived({
    params: params.filter((p) => p.enabled ?? true).length + pathParams.length,
    headers: headers.filter((h) => h.enabled ?? true).length,
  });
  /** Body and Docs carry a content dot when the request has a body / a description. */
  const filled = $derived({
    body: (request?.body?.type ?? 'none') !== 'none',
    docs: (request?.description ?? '').trim() !== '',
  });
  /** Automatic headers start collapsed behind their toggle. */
  let autoOpen = $state(false);

  function select(next: RequestTab) {
    selection = { id, tab: next };
    rememberTab(id, next);
  }

  /** The URL bar text for the draft: its URL plus the enabled params, escaped as the engine does. */
  function composeUrl(base: string, rows: KeyValue_Serialize[]): string {
    const enc = (s: string, key: boolean) =>
      s.replace(key ? /[%&#= ]/g : /[%&# ]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`);
    const query = rows.filter((p) => p.enabled ?? true).map((p) => `${enc(p.key, true)}=${enc(p.value, false)}`);
    return query.length ? `${base}?${query.join('&')}` : base;
  }

  /** `loaded`: the draft answers `request_get`, which may predate an edit made meanwhile, so it only
   *  ever sets the dirty mark, never clears it. */
  function apply(draft: RequestDraft_Serialize, loaded = false) {
    request = draft.request;
    if (selection?.id !== id) selection = { id, tab: rememberedTab(id) ?? defaultTab(draft.request) };
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    // The bar may hold text the engine rewrote into the same draft; show the draft.
    if (urlEl) urlEl.value = composeUrl(draft.request.url, draft.request.params ?? []);
    typedUrl = null;
    void loadAuto();
  }

  async function loadAuto() {
    const current = id;
    try {
      const rows = await ipc.call('request_auto_headers', { id: current });
      if (current === id) auto = rows;
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  /** Shows the engine's draft; resolves false when there is none. A request gone from the workspace
   *  (deleted on disk, its deletion taken) just closes its tab. */
  async function load(): Promise<boolean> {
    const current = id;
    try {
      const draft = await ipc.call('request_get', { id: current });
      if (current === id) apply(draft, true);
      return true;
    } catch (e) {
      const error = errorInfo(e);
      if (error.code === 'engine.not_found') tabs.closeRequests([current]);
      else toasts.error(error);
      return false;
    }
  }

  $effect(() => {
    void id;
    untrack(load);
  });

  // Settling an on-disk conflict may swap the whole draft (take disk): show what the engine now holds.
  let conflicted = false;
  $effect(() => {
    const now = $workspace.conflicts[id] !== undefined;
    if (conflicted && !now) {
      untrack(() => {
        void load().then((loaded) => loaded && revision++);
      });
    }
    conflicted = now;
  });

  // The tab's revision is bumped when its request was reloaded from disk (and had no edits): show it.
  let seen: { id: string; revision: number } | null = null;
  $effect(() => {
    const current = { id, revision: $tabs.items.find((t) => t.requestId === id)?.revision ?? 0 };
    if (seen?.id === current.id && current.revision > seen.revision) {
      untrack(() => {
        void load().then((loaded) => loaded && revision++);
      });
    }
    seen = current;
  });

  // Send and save first commit URL bar text that has not been committed by leaving the field.
  $effect(() =>
    holdEdits(() => {
      if (urlEl) onUrlChange(urlEl.value);
      return queue;
    }),
  );

  function run(task: () => Promise<void>): Promise<void> {
    const next = queue.then(task).catch((e) => {
      toasts.error(errorInfo(e));
    });
    queue = next;
    return next;
  }

  function edit(change: RequestEdit_Deserialize): Promise<void> {
    return run(async () => apply(await ipc.call('request_edit', { id, edit: change })));
  }

  function importCurl(text: string) {
    return run(async () => {
      const [draft, warnings] = await ipc.call('request_import_curl', { id, text });
      apply(draft);
      revision++;
      for (const w of warnings) toasts.info(w.code.replaceAll('.', '-'), w.args ?? {});
    });
  }

  function onPaste(e: ClipboardEvent) {
    const text = (e.clipboardData?.getData('text/plain') ?? '').trim();
    if (!request || !text.startsWith('curl ')) return;
    e.preventDefault();
    void importCurl(text);
  }

  function onUrlChange(value: string) {
    const url = value.trim();
    if (request && url !== shownUrl) void edit({ Url: url });
  }

  function onMethodChange(el: HTMLInputElement) {
    const method = el.value.trim().toUpperCase();
    if (!request) return;
    if (!method || method === request.method) {
      el.value = request.method;
      return;
    }
    void edit({ Method: method });
  }

  function setPathParam(index: number, field: 'value' | 'description', value: string) {
    const row = pathParams[index];
    if (!row || (row[field] ?? '') === value) return;
    const rows: KeyValue_Deserialize[] = pathParams.map((p, i) => {
      if (i !== index) return p;
      const next: KeyValue_Deserialize = { ...p, [field]: value };
      if (!next.description) delete next.description;
      return next;
    });
    void edit({ PathParams: rows });
  }

  function toggleAuto(name: string) {
    const disabled = request?.disabled_auto_headers ?? [];
    const off = disabled.some((n) => n.toLowerCase() === name.toLowerCase());
    void edit({ DisabledAutoHeaders: off ? disabled.filter((n) => n.toLowerCase() !== name.toLowerCase()) : [...disabled, name] });
  }

  function suggestHeader(field: 'key' | 'value', key: string, query: string): string[] {
    return field === 'key' ? matching(HEADER_NAMES, query) : matching(headerValues(key), query);
  }
</script>

<div class="editor" data-testid="request-editor">
  <div class="pane-header" data-testid="url-bar">
    <div class="field">
      <input
        class="method-field"
        data-testid="method-select"
        data-method={request?.method}
        list="methods-{id}"
        size={METHOD_CHARS}
        aria-label={t('editor-method')}
        spellcheck="false"
        autocomplete="off"
        value={request?.method ?? ''}
        disabled={!request}
        onchange={(e) => onMethodChange(e.currentTarget)}
      />
      <datalist id="methods-{id}">
        {#each METHODS as m (m)}<option value={m}></option>{/each}
      </datalist>
      <span class="url-box">
        <input
          class="url"
          data-testid="url-input"
          bind:this={urlEl}
          aria-label={t('app-request-url')}
          placeholder={t('editor-url-placeholder')}
          spellcheck="false"
          autocomplete="off"
          value={shownUrl}
          readonly={!request}
          onpaste={onPaste}
          oninput={(e) => (typedUrl = e.currentTarget.value)}
          onchange={(e) => onUrlChange(e.currentTarget.value)}
        />
        {#if context}<TemplateOverlay value={typedUrl ?? shownUrl} {context} field={{ type: 'url' }} />{/if}
      </span>
    </div>
    <button
      type="button"
      class="cookies"
      data-testid="cookies-open"
      title={t('palette-cmd-cookies-open')}
      onclick={() => executeCommand('cookies-open')}
    >
      {t('cookies-title')}
    </button>
    <button
      type="button"
      class="send"
      class:primary={!sending}
      data-testid="send-button"
      disabled={!request}
      title={shortcut ? `${t(sending ? 'editor-cancel' : 'editor-send')} (${shortcut})` : undefined}
      onclick={() => (sending ? oncancel?.() : onsend?.())}
    >
      {t(sending ? 'editor-cancel' : 'editor-send')}
    </button>
  </div>

  {#if request}
    <RequestTabs selected={tab} {counts} {filled} tabId={(key) => `req-tab-${key}-${id}`} panelId="req-panel-{id}" onselect={select} />

    <div
      class="panel"
      role="tabpanel"
      id="req-panel-{id}"
      data-testid="req-panel"
      data-tab={tab}
      aria-labelledby="req-tab-{tab}-{id}"
    >
      {#if tab === 'params'}
        <KvTable
          rows={params}
          label={t('editor-params')}
          {context}
          templateField="param"
          onchange={(rows) => edit({ Params: rows })}
        />
        {#if pathParams.length > 0}
        <section aria-labelledby="path-{id}">
          <h3 id="path-{id}">{t('editor-path-params')}</h3>
          <div class="path" role="list">
            {#each pathParams as p, index (p.key)}
              <div class="path-row" role="listitem" data-testid="path-param-row" data-name={p.key} class:empty={!p.value}>
                <span class="name">:{p.key}</span>
                <input
                  value={p.value}
                  placeholder={t('editor-path-value')}
                  aria-label={t('editor-path-value-label', { name: p.key })}
                  spellcheck="false"
                  autocomplete="off"
                  onchange={(e) => setPathParam(index, 'value', e.currentTarget.value)}
                />
                <input
                  value={p.description ?? ''}
                  placeholder={t('editor-kv-description')}
                  aria-label={t('editor-kv-description')}
                  spellcheck="false"
                  autocomplete="off"
                  onchange={(e) => setPathParam(index, 'description', e.currentTarget.value)}
                />
              </div>
            {/each}
          </div>
        </section>
        {/if}
      {:else if tab === 'auth'}
        <AuthEditor {auth} {context} onchange={(next) => edit({ Auth: next as Auth_Deserialize })} />
        {#if auth.type === 'inherit'}
          <InheritedAuth requestId={id} onopen={(owner) => (configuring = owner)} />
        {:else if auth.type === 'oauth2'}
          <OAuth2Panel ownerId={id} />
        {/if}
      {:else if tab === 'headers'}
        <KvTable
          rows={headers}
          label={t('editor-headers')}
          suggest={suggestHeader}
          {context}
          templateField="header"
          onchange={(rows) => edit({ Headers: rows })}
        />
        <InheritedHeaders bind:this={inherited} requestId={id} onedit={(draft) => run(async () => apply(draft))} />
        {#if auto.length > 0}
          <button
            type="button"
            class="auto-toggle"
            data-testid="auto-headers-toggle"
            aria-expanded={autoOpen}
            aria-controls="auto-{id}"
            onclick={() => (autoOpen = !autoOpen)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 4l4 4-4 4" /></svg>
            {t('editor-auto-headers-toggle', { count: auto.length })}
          </button>
        {/if}
        {#if auto.length > 0 && autoOpen}
          <div class="auto" id="auto-{id}" role="list" aria-label={t('editor-auto-headers')}>
            {#each auto as h (h.name)}
              <div
                class="auto-row"
                role="listitem"
                data-testid="auto-header-row"
                data-name={h.name}
                data-disabled={h.disabled || undefined}
                data-overridden={h.overridden || undefined}
                title={h.overridden ? t('editor-auto-overridden', { name: h.name }) : t('editor-auto-hint')}
              >
                <input
                  type="checkbox"
                  checked={!h.disabled}
                  aria-label={t('editor-auto-toggle', { name: h.name })}
                  onchange={() => toggleAuto(h.name)}
                />
                <span class="name" title={h.name}>{h.name}</span>
                <span class="value" title={h.value ?? t('editor-auto-computed')}>{h.value ?? t('editor-auto-computed')}</span>
                <span class="tag">{h.overridden ? t('editor-auto-overridden-tag') : t('editor-auto-tag')}</span>
              </div>
            {/each}
          </div>
        {/if}
      {:else if tab === 'body'}
        {#key revision}<BodyEditor {id} onchange={(body) => request && (request = { ...request, body })} />{/key}
      {:else if tab === 'settings'}
        {#key revision}<RequestSettings {id} />{/key}
      {:else if tab === 'docs'}
        <DescriptionEditor value={request.description ?? ''} onchange={(v) => edit({ Description: v })} />
      {:else}
        <ExampleList requestId={id} onopen={(example) => onopenexample?.(example)} />
      {/if}
    </div>
  {/if}
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Method and URL read as one field: one border, one focus ring, a hairline between them. */
  .field {
    display: flex;
    flex: 1;
    min-inline-size: 0;
    block-size: var(--size-field);
    box-sizing: border-box;
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
    background: var(--color-bg);
  }
  .field:focus-within {
    outline: calc(var(--border-width) * 2) solid var(--color-focus-ring);
    outline-offset: var(--border-width);
  }
  .field input {
    padding-block: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    outline: none;
  }
  .field .method-field {
    flex: none;
    inline-size: auto;
    padding-inline: var(--space-5) var(--space-4);
    border-inline-end: var(--border-width) solid var(--color-border);
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-method-other);
  }
  .method-field[data-method='GET'] {
    color: var(--color-method-get);
  }
  .method-field[data-method='POST'] {
    color: var(--color-method-post);
  }
  .method-field[data-method='PUT'] {
    color: var(--color-method-put);
  }
  .method-field[data-method='PATCH'] {
    color: var(--color-method-patch);
  }
  .method-field[data-method='DELETE'] {
    color: var(--color-method-delete);
  }
  .method-field[data-method='HEAD'] {
    color: var(--color-method-head);
  }
  .method-field[data-method='OPTIONS'] {
    color: var(--color-method-options);
  }
  /* Positions the template overlay over the URL input (same box, same font and inline padding). */
  .url-box {
    position: relative;
    display: flex;
    flex: 1;
    min-inline-size: 0;
    font-family: var(--editor-font);
  }
  .url {
    flex: 1;
    min-inline-size: 0;
    padding-inline: var(--space-4);
    font-family: var(--editor-font);
  }
  /* A transparent border keeps the text where the overlay (inset by one border) draws its tokens. */
  .field .url {
    border: var(--border-width) solid transparent;
  }
  .send,
  .cookies {
    flex: none;
    block-size: var(--size-field);
    box-sizing: border-box;
    padding-block: 0;
  }
  .send {
    min-inline-size: calc(var(--space-8) * 2.5);
    font-weight: var(--font-weight-medium);
  }
  .panel {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
  }
  .panel[data-tab='params'],
  .panel[data-tab='auth'],
  .panel[data-tab='headers'],
  .panel[data-tab='docs'] {
    gap: var(--space-6);
    padding: var(--space-5) var(--space-5) var(--space-7);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
  }
  /* Same columns and row lines as the query table above, so the two read as one list. */
  .path {
    display: flex;
    flex-direction: column;
    border-block-start: var(--border-width) solid var(--color-border);
  }
  .path-row {
    display: grid;
    grid-template-columns:
      var(--space-7) var(--size-control) minmax(calc(var(--space-8) * 3.5), 1fr) minmax(calc(var(--space-8) * 4), 1.5fr)
      minmax(calc(var(--space-8) * 3), 1fr) var(--size-control);
    align-items: center;
    min-block-size: calc(var(--size-control) + var(--space-2));
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .path-row .name {
    grid-column: 3;
    padding-inline: var(--space-4);
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
    color: var(--color-link);
  }
  .path-row input {
    min-inline-size: 0;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
  }
  .path-row input:hover {
    background: var(--color-surface-2);
  }
  .path-row input:focus-visible {
    outline-offset: calc(var(--border-width) * -2);
  }
  .path-row.empty input:first-of-type::placeholder {
    color: var(--color-danger);
  }
  .auto-toggle {
    display: inline-flex;
    gap: var(--space-3);
    align-items: center;
    align-self: flex-start;
    padding: var(--space-2) var(--space-3);
    margin-block-start: calc(var(--space-4) * -1);
    border: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
    transition: color var(--duration-fast) var(--ease-out);
  }
  .auto-toggle:hover {
    color: var(--color-text);
  }
  .auto-toggle svg {
    inline-size: var(--space-5);
    flex-shrink: 0;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform var(--duration-fast) var(--ease-out);
  }
  .auto-toggle[aria-expanded='true'] svg {
    transform: rotate(90deg);
  }
  .auto {
    display: flex;
    flex-direction: column;
    margin-block-start: calc(var(--space-4) * -1);
  }
  .auto-row {
    display: grid;
    /* Same columns as a KvTable row (handle, toggle, key, value, description, remove) so keys and values align. */
    grid-template-columns:
      var(--space-7) var(--size-control) minmax(calc(var(--space-8) * 3.5), 1fr) minmax(calc(var(--space-8) * 4), 1.5fr)
      minmax(calc(var(--space-8) * 3), 1fr) var(--size-control);
    align-items: center;
    min-block-size: var(--size-control);
    color: var(--color-text-muted);
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
  }
  .auto-row input {
    grid-column: 2;
    justify-self: center;
    margin: 0;
    accent-color: var(--color-accent);
  }
  .auto-row .name,
  .auto-row .value {
    padding-inline: var(--space-4);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .auto-row .tag {
    grid-column: 5 / -1;
    justify-self: end;
    padding-inline: var(--space-4);
    font-family: var(--font-ui);
    font-size: var(--font-size-small);
  }
  .auto-row[data-disabled] .name,
  .auto-row[data-disabled] .value,
  .auto-row[data-overridden] .value {
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--color-text-muted), transparent 40%);
  }
  .auto-row[data-disabled] {
    opacity: 0.7;
  }
</style>
