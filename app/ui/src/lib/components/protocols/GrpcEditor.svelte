<script lang="ts">
  // The request pane of a gRPC request. The request line: the kind pop-up, the URL (cut with `…`, the full
  // URL as its title), the method pop-up, Invoke and the descriptor source (server reflection or .proto
  // files). Under it three columns: the Services aside (folds away below 1285 px), the request (Message
  // in a JSON code editor with its input type and Fill with example, Metadata, Auth) and the results of
  // the tab's call (Messages, Trailers, Timeline) with the status pill. A client or bidi stream adds the
  // composer and End stream under the messages. The engine owns the request: every change is one
  // `request_edit`.
  import { untrack } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { open as pickFile } from '@tauri-apps/plugin-dialog';
  import type {
    Auth,
    Auth_Deserialize,
    GrpcMethodInfo,
    GrpcServices as Services,
    GrpcSource_Serialize,
    GrpcSpec_Serialize,
    GrpcSpec_Deserialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
    VariableContext,
  } from '../../bindings';
  import { createEditor } from '../../cm';
  import { updateVariableContext, variableExtensions } from '../../cm/variables';
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSeconds } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { forgetServices, grpcServices, loadServices } from '../../stores/grpc';
  import { notify } from '../../stores/notify';
  import { connect, endStream, send, sessions } from '../../stores/session';
  import { tabs } from '../../stores/tabs';
  import { vars } from '../../stores/vars';
  import { findParent, workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import KindPicker from './KindPicker.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import InheritedAuth from '../auth/InheritedAuth.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { holdEdits } from '../editor/pending';
  import KvTable from '../kv/KvTable.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import GrpcServices from './GrpcServices.svelte';
  import MessageLog from './MessageLog.svelte';
  import { prettyBody } from './message-log';
  import { setComposer, type ProtocolEditorProps } from './index';

  let { id, tabId, initial = null }: ProtocolEditorProps = $props();

  type Section = 'message' | 'metadata' | 'auth';
  type Result = 'messages' | 'trailers' | 'timeline';

  const EDIT_DELAY_MS = 300;
  const SOURCES = [
    { value: 'reflection', labelKey: 'grpc-source-reflection' },
    { value: 'proto', labelKey: 'grpc-source-proto' },
  ] as const;
  const PHASES = ['dns', 'connect', 'tls', 'ttfb'] as const;

  let request = $state<Request_Serialize | null>(null);
  let section = $state<Section>('message');
  let result = $state<Result>('messages');
  let urlEl = $state<HTMLInputElement>();
  /** The URL as typed and not yet committed, drawn by the template overlay. */
  let typedUrl = $state<string | null>(null);
  let host = $state<HTMLDivElement>();
  let view: EditorView | null = null;
  let loading = $state(false);
  let loadError = $state('');
  let invokeError = $state('');
  let outgoing = $state('');
  let asideOpen = $state(false);
  let configuring = $state<string | null>(null);
  let context = $state<VariableContext | null>(null);
  $effect(() => vars.context(id).subscribe((c) => (context = c)));

  const tabItem = $derived($tabs.items.find((tab) => tab.requestId === id));
  const tab = $derived(tabId ?? tabItem?.id ?? '');
  const session = $derived($sessions[tab]);
  const phase = $derived(session?.state ?? 'idle');
  const active = $derived(phase === 'live' || phase === 'connecting');
  const spec = $derived<GrpcSpec_Serialize>((request?.grpc as GrpcSpec_Serialize | undefined) ?? { source: { type: 'reflection' } });
  const source = $derived<GrpcSource_Serialize>(spec.source ?? { type: 'reflection' });
  const protoFilesOf = $derived(source.type === 'proto' ? source.files : []);
  const method = $derived(spec.method ?? '');
  const services = $derived<Services | null>($grpcServices[id] ?? null);
  const methods = $derived<GrpcMethodInfo[]>(services?.services.flatMap((s) => s.methods) ?? []);
  const current = $derived(methods.find((m) => m.path === method) ?? null);
  const streaming = $derived(current?.kind === 'client' || current?.kind === 'bidi');
  const methodOptions = $derived.by(() => {
    const options = methods.map((m) => ({ value: m.path, label: m.path }));
    return options.some((o) => o.value === method) ? options : [{ value: method, label: method }, ...options];
  });
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  const authParent = $derived.by(() => {
    const node = findParent($workspace.tree, id);
    return node ? { kind: node.kind === 'Folder' ? ('folder' as const) : ('collection' as const), name: node.name } : null;
  });
  const metadataCount = $derived((request?.headers ?? []).filter((h) => h.enabled ?? true).length);
  const sections = $derived(
    (
      [
        ['message', 'grpc-tab-message', undefined],
        ['metadata', 'grpc-tab-metadata', metadataCount ? String(metadataCount) : undefined],
        ['auth', 'grpc-tab-auth', undefined],
      ] as const
    ).map(([key, labelKey, count]) => ({
      key,
      labelKey,
      count,
      testid: `grpc-tab-${key}`,
      id: `grpc-tab-${key}-${id}`,
      controls: `grpc-panel-${id}`,
    })),
  );
  const results = $derived(
    (
      [
        ['messages', 'grpc-tab-messages', session?.count ? String(session.count) : undefined],
        ['trailers', 'grpc-tab-trailers', undefined],
        ['timeline', 'grpc-tab-timeline', undefined],
      ] as const
    ).map(([key, labelKey, count]) => ({
      key,
      labelKey,
      count,
      testid: `grpc-tab-${key}`,
      id: `grpc-tab-${key}-${id}`,
      controls: `grpc-results-${id}`,
    })),
  );
  const status = $derived(session?.status ?? null);
  const openedUs = $derived(session?.handshake?.at_unix_us ?? null);
  /** Status minus open time, in seconds with one decimal, in the language's number format. */
  const duration = $derived.by(() => {
    if (!status || openedUs === null) return '';
    return formatSeconds(Math.max(0, status.at_unix_us - openedUs) / 1e6, 1);
  });

  /** `loaded`: the answer of `request_get`, which only ever sets the dirty mark. */
  function apply(draft: RequestDraft_Serialize, loaded = false) {
    request = draft.request;
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    if (urlEl && document.activeElement !== urlEl) {
      urlEl.value = draft.request.url;
      typedUrl = null;
    }
  }

  /** Replaces the text of the message editor (a load or Fill with example). */
  function showMessage(text: string) {
    if (view && view.state.doc.toString() !== text) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
  }

  async function load(prefetched?: RequestDraft_Serialize | null): Promise<void> {
    const current = id;
    try {
      const draft = prefetched ?? (await ipc.call('request_get', { id: current }));
      if (current !== id) return;
      apply(draft, true);
      showMessage(draft.request.grpc?.message ?? '');
    } catch (e) {
      const error = errorInfo(e);
      if (error.code === 'engine.not_found') tabs.closeRequests([current]);
      else notify.error(error);
    }
  }

  $effect(() => {
    void id;
    untrack(() => void load(initial));
  });

  // A reload from disk (tab revision bumped) swaps the draft: show what the engine holds.
  let seen: { id: string; revision: number } | null = null;
  $effect(() => {
    const now = { id, revision: tabItem?.revision ?? 0 };
    if (seen?.id === now.id && now.revision > seen.revision) untrack(() => void load());
    seen = now;
  });

  /**
   * Edits run one after another so drafts come back in the order they were made. A function `change`
   * is built when its turn comes, from the draft the edits before it left, and dropped once the editor
   * shows another request.
   */
  let queue: Promise<unknown> = Promise.resolve();
  function edit(change: RequestEdit_Deserialize | (() => RequestEdit_Deserialize)): Promise<void> {
    const target = id;
    const next = queue
      .then(async () => {
        if (typeof change === 'function' && target !== id) return;
        const made = typeof change === 'function' ? change() : change;
        const draft = await ipc.call('request_edit', { id: target, edit: made });
        if (target === id) apply(draft);
      })
      .catch((e) => notify.error(errorInfo(e)));
    queue = next;
    return next;
  }

  /** The gRPC block with `change`, keeping the rest as the latest draft holds it (the edit replaces it whole). */
  function editGrpc(change: Partial<GrpcSpec_Serialize>): Promise<void> {
    return edit(() => ({ Grpc: { ...spec, ...change } as GrpcSpec_Deserialize }));
  }

  // The message is typed in its code editor; its edit goes out after a pause, or at once on Invoke / save.
  let pendingMessage: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function flushMessage(): Promise<void> {
    clearTimeout(timer);
    if (pendingMessage === null) return queue.then(() => undefined);
    const message = pendingMessage;
    pendingMessage = null;
    return editGrpc({ message });
  }
  function commitUrl() {
    const url = urlEl?.value.trim();
    if (request && url !== undefined && url !== request.url) void edit({ Url: url });
  }
  $effect(() =>
    holdEdits(() => {
      commitUrl();
      return flushMessage();
    }),
  );

  // One code editor per request while the Message tab shows.
  $effect(() => {
    const target = id;
    if (!host || section !== 'message') return;
    view = createEditor({
      parent: host,
      doc: untrack(() => request?.grpc?.message ?? ''),
      lang: 'json',
      onChange: (text) => {
        if (target !== id) return;
        pendingMessage = text;
        clearTimeout(timer);
        timer = setTimeout(() => void flushMessage(), EDIT_DELAY_MS);
      },
      extensions: [variableExtensions(untrack(() => context))],
    });
    return () => {
      void flushMessage();
      view?.destroy();
      view = null;
    };
  });
  $effect(() => {
    if (view && context) updateVariableContext(view, context);
  });

  async function loadAll(refresh: boolean) {
    const target = id;
    loading = true;
    loadError = '';
    try {
      await flushMessage();
      await loadServices(target, refresh);
    } catch (e) {
      const info = errorInfo(e);
      if (target === id) loadError = tCode(info.code, { message: info.message, ...info.detail });
    } finally {
      if (target === id) loading = false;
    }
  }

  function pickMethod(path: string) {
    if (path !== method) void editGrpc({ method: path });
  }

  function pickSource(next: 'reflection' | 'proto') {
    if (next === source.type) return;
    forgetServices(id);
    void editGrpc({ source: next === 'proto' ? { type: 'proto', files: protoFilesOf } : { type: 'reflection' } });
  }

  async function addProto() {
    if (source.type !== 'proto') return;
    const abs = await pickFile({ multiple: false, directory: false, title: t('grpc-proto-add') });
    if (typeof abs !== 'string') return;
    try {
      const path = await ipc.call('workspace_relative_path', { path: abs });
      if (protoFilesOf.includes(path)) return;
      forgetServices(id);
      await editGrpc({ source: { ...source, type: 'proto', files: [...protoFilesOf, path] } });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function fillExample() {
    const target = id;
    try {
      await flushMessage();
      const message = await ipc.call('grpc_skeleton', { id: target, method, draft: null });
      if (target !== id) return;
      showMessage(message);
      clearTimeout(timer);
      pendingMessage = null;
      await editGrpc({ message });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function pickKind(kind: RequestKind) {
    commitUrl();
    await flushMessage();
    await workspace.setRequestKind(id, kind);
  }

  async function invoke() {
    if (!tab || active) return;
    invokeError = '';
    commitUrl();
    await flushMessage();
    try {
      await connect(tab, id);
    } catch (e) {
      const info = errorInfo(e);
      invokeError = tCode(info.code, { message: info.message, ...info.detail });
      notify.error(info);
    }
  }

  async function sendOutgoing() {
    if (!tab || phase !== 'live') return;
    try {
      await send(tab, { format: 'json', text: outgoing });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function end() {
    try {
      await endStream(tab);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  // Send (Mod+Enter) on a live client / bidi call sends what the composer holds.
  $effect(() => {
    if (!tab || !streaming) return;
    return setComposer(tab, sendOutgoing);
  });
</script>

<section class="grpc" data-testid="grpc-editor" data-request-id={id} aria-label={t('request-kind-grpc')}>
  <div class="url-row">
    <KindPicker testid="grpc-kind" kind="grpc" disabled={!request} onkind={pickKind} />
    <span class="fld lg url-field">
      <input
        class="url"
        class:drawn={!!context}
        bind:this={urlEl}
        data-testid="grpc-url"
        title={request?.url ?? ''}
        aria-label={t('app-request-url')}
        placeholder={t('editor-url-placeholder')}
        spellcheck="false"
        autocomplete="off"
        value={request?.url ?? ''}
        readonly={!request}
        oninput={(e) => (typedUrl = e.currentTarget.value)}
        onchange={commitUrl}
      />
      {#if context}<TemplateOverlay value={typedUrl ?? request?.url ?? ''} {context} field={{ type: 'url' }} draw />{/if}
    </span>
    <span class="method">
      <PopUp size="lg" testid="grpc-method" value={method} options={methodOptions} aria-label={t('grpc-method')} onchange={pickMethod} />
    </span>
    <Button testid="grpc-invoke" variant="default" size="lg" disabled={!request || !tab || active} onclick={invoke}>{t('grpc-invoke')}</Button>
    <Segmented options={SOURCES} value={source.type} label={t('grpc-source')} testid="grpc-source" onchange={pickSource} />
    <span class="aside-toggle">
      <Button size="lg" aria-expanded={asideOpen} onclick={() => (asideOpen = !asideOpen)}>{t('grpc-services')}</Button>
    </span>
  </div>
  {#if invokeError}<p class="err-line">{invokeError}</p>{/if}

  <div class="cols">
    <div class={['aside', asideOpen && 'open']}>
      <GrpcServices {services} {method} {loading} error={loadError} onload={(refresh) => void loadAll(refresh)} onpick={pickMethod} head={protoFiles} />
    </div>

    <div class="pane request">
      <SectionTabs tabs={sections} bind:active={section} testid="grpc-tabs" label={t('editor-tabs-label')} />
      <div class="panel" role="tabpanel" id="grpc-panel-{id}" aria-labelledby="grpc-tab-{section}-{id}">
        {#if section === 'message'}
          <div class="code" bind:this={host}></div>
          <div class="foot">
            <span class="type" data-testid="grpc-message-type">
              {#if current}{t('grpc-message-type', { type: current.input.split('.').pop() ?? current.input })}{/if}
            </span>
            <Button testid="grpc-fill-example" variant="link" size="sm" disabled={!method} onclick={fillExample}>{t('grpc-fill-example')}</Button>
          </div>
        {:else if section === 'metadata' && request}
          <KvTable
            rows={request.headers ?? []}
            label={t('grpc-tab-metadata')}
            keyLabel={t('editor-header')}
            addLabel={t('editor-headers-add')}
            {context}
            templateField="header"
            onchange={(rows) => edit({ Headers: rows })}
          />
        {:else if section === 'auth'}
          <div class="pad">
            <AuthEditor {auth} {context} parent={authParent} tokenOwner={id} onchange={(next) => edit({ Auth: next as Auth_Deserialize })} />
            {#if auth.type === 'inherit'}
              <InheritedAuth requestId={id} onopen={(owner) => (configuring = owner)} />
            {/if}
          </div>
        {/if}
      </div>
    </div>

    <div class="pane results">
      <SectionTabs tabs={results} bind:active={result} testid="grpc-results" label={t('editor-tabs-label')} trailing={statusLine} />
      <div class="panel" role="tabpanel" id="grpc-results-{id}" aria-labelledby="grpc-tab-{result}-{id}">
        {#if result === 'messages'}
          {#if tab}
            <MessageLog
              tabId={tab}
              variant="grpc"
              origin={openedUs}
              rows={session?.rows ?? []}
              closed={session?.closed ?? null}
              foot={streaming ? composer : undefined}
            />
          {/if}
        {:else if result === 'trailers'}
          <div class="pad" data-testid="grpc-trailers">
            {#if status}
              <p class="status-text">
                <StatusPill tone={status.code === 0 ? 'ok' : 'err'}>{t('grpc-status', { name: status.name, code: status.code })}</StatusPill>
                {#if status.message}<span class="server-message">{status.message}</span>{/if}
              </p>
              <dl class="pairs">
                {#each status.trailers as [name, value], i (i)}
                  <dt class="mono">{name}</dt>
                  <dd class="mono">{value}</dd>
                {/each}
              </dl>
              {#if status.details_json}<pre class="mono details">{prettyBody(status.details_json)}</pre>{/if}
            {/if}
          </div>
        {:else if session?.handshake}
          <dl class="pad pairs">
            {#each PHASES as p (p)}
              <dt>{t(`sent-phase-${p}`)}</dt>
              <dd class="mono">{formatDuration((session.handshake.timing[p] ?? 0) / 1000)}</dd>
            {/each}
            <dt>{t('sent-phase-total')}</dt>
            <dd class="mono">{formatDuration(session.handshake.timing.total / 1000)}</dd>
          </dl>
        {/if}
      </div>
    </div>
  </div>
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</section>

{#snippet protoFiles()}
  {#if source.type === 'proto'}
    <div class="protos">
      <ul>
        {#each protoFilesOf as file (file)}
          <li class="mono" data-testid="grpc-proto-file" title={file}>{file}</li>
        {/each}
      </ul>
      <Button testid="grpc-proto-add" size="sm" onclick={addProto}>{t('grpc-proto-add')}</Button>
    </div>
  {/if}
{/snippet}

{#snippet statusLine()}
  <span class="status-line" aria-live="polite">
    {#if status}
      <span data-testid="grpc-status">
        <StatusPill tone={status.code === 0 ? 'ok' : 'err'}>{t('grpc-status', { name: status.name, code: status.code })}</StatusPill>
        {#if duration}<span class="duration">{duration}</span>{/if}
      </span>
      {#if status.code !== 0 && status.message}<span class="server-message" title={status.message}>{status.message}</span>{/if}
    {/if}
  </span>
{/snippet}

{#snippet composer()}
  <div class="composer" data-testid="grpc-composer">
    <textarea class="mono" bind:value={outgoing} aria-label={t('grpc-tab-message')} spellcheck="false" rows="2"></textarea>
    <div class="actions">
      <Button testid="grpc-send" variant="default" disabled={phase !== 'live'} onclick={sendOutgoing}>{t('grpc-send')}</Button>
      <Button testid="grpc-end-stream" disabled={phase !== 'live'} onclick={end}>{t('grpc-end-stream')}</Button>
    </div>
  </div>
{/snippet}

<style>
  .grpc {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Badge, URL, method, Invoke and source on one line that wraps when the pane is narrow. */
  .url-row {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    align-items: center;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  .url-field {
    position: relative;
    flex: 1 1 calc(var(--s8) * 6);
    min-inline-size: 0;
    padding: 0;
    overflow: visible;
    font-family: var(--mono);
    font-size: var(--fs-url);
  }
  /* A long URL ends in `…`; its title holds it whole. */
  .url {
    align-self: stretch;
    flex: 1;
    min-inline-size: 0;
    padding-inline: var(--s2);
    border: var(--hairline) solid transparent;
    font: inherit;
    text-overflow: ellipsis;
  }
  .url.drawn {
    color: transparent;
    caret-color: var(--fg);
  }
  /* As wide as the artboard's method pop-up; it gives way first when the line is short. */
  .method {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    flex: 0 1 calc(var(--s5) * 14.25);
    min-inline-size: 0;
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .aside-toggle {
    display: none;
  }
  .err-line {
    flex: none;
    margin: 0;
    padding: var(--s1) var(--s3);
    color: var(--err);
  }
  .cols {
    position: relative;
    display: flex;
    flex: 1;
    min-block-size: 0;
  }
  .aside {
    display: flex;
    flex: 0 0 calc(var(--s5) * 12);
    flex-direction: column;
    min-inline-size: 0;
    border-inline-end: var(--hairline) solid var(--sep);
  }
  .aside > :global(*) {
    flex: 1;
  }
  /* Two equal halves, the separator inside the first (a zero basis would add it to that half). */
  .pane {
    display: flex;
    flex: 1 1 50%;
    flex-direction: column;
    min-inline-size: 0;
  }
  .request {
    border-inline-end: var(--hairline) solid var(--sep);
  }
  .panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    overflow: auto;
  }
  .code {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  /* The kit's foot bar (`.bar.bot`): one 28 px line. */
  .foot {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: var(--s2);
    min-block-size: var(--h-lg);
    padding: 0 var(--s3);
    border-block-start: var(--hairline) solid var(--sep);
    background: var(--bg-2);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .type {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pad {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    padding: calc(var(--s1) * 3.5);
  }
  .status-line {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
    min-inline-size: 0;
    font-size: var(--fs-note);
  }
  .status-line > span:first-child {
    display: inline-flex;
    align-items: center;
    gap: var(--s3);
    flex: none;
  }
  .duration {
    color: var(--fg-2);
  }
  .server-message {
    overflow: hidden;
    color: var(--fg);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status-text {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    margin: 0;
  }
  .pairs {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s1) var(--s3);
    margin: 0;
  }
  .pairs dt {
    color: var(--fg-2);
  }
  .pairs dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .details {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .protos {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    padding: var(--s1) var(--s3) var(--s2);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .protos ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .protos li {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .protos > :global([data-testid='grpc-proto-add']) {
    align-self: flex-start;
  }
  .composer {
    display: flex;
    gap: var(--s2);
    align-items: flex-end;
  }
  .composer textarea {
    flex: 1;
    min-inline-size: 0;
    resize: vertical;
    padding: var(--s1) var(--s2);
    border: var(--hairline) solid var(--field-border);
    border-radius: var(--r-sm);
    background: var(--field-bg);
    color: var(--fg);
  }
  .actions {
    display: flex;
    flex: none;
    gap: var(--s2);
  }
  /* Below 1285 px the Services aside folds into a button that lays it over the panes. */
  @media (max-width: 1284px) {
    .aside-toggle {
      display: inline-flex;
    }
    .aside {
      display: none;
    }
    .aside.open {
      position: absolute;
      inset-block: 0;
      inset-inline-start: 0;
      z-index: 2;
      display: flex;
      inline-size: min(calc(var(--s5) * 12), 80%);
      box-shadow: var(--sh-1);
      background: var(--bg-2);
    }
  }
</style>
