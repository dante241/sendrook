<script lang="ts">
  // The request pane of a SOAP request: kind pop-up, URL and Send on one line, the Operations aside (WSDL,
  // services › ports › operations), then the sections (Envelope · Headers · Auth · Scripts · Settings)
  // beside the response. The engine owns the request: every change is one `request_edit`; the envelope
  // text is sent after a typing pause (and before Send / Save). Picking an operation asks the engine for
  // its envelope and fills the request from it; an envelope edited since is only replaced once confirmed.
  // SOAP is sent as HTTP, so the response is the HTTP one (with the fault card of a SOAP fault).
  import { untrack } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import type {
    Auth,
    AutoHeader_Serialize,
    Auth_Deserialize,
    Body_Deserialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
    SoapSpec_Deserialize,
    VariableContext,
  } from '../../bindings';
  import { createEditor } from '../../cm';
  import { updateVariableContext, variableExtensions } from '../../cm/variables';
  import { executeCommand } from '../../commands';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { layout } from '../../stores/layout';
  import { notify } from '../../stores/notify';
  import { responses } from '../../stores/responses';
  import { filledEnvelope, loadOperations, rememberEnvelope, soapServices } from '../../stores/soap';
  import { tabs } from '../../stores/tabs';
  import { vars } from '../../stores/vars';
  import { findParent, workspace } from '../../stores/workspace';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import { kindLook } from '../../ui/method';
  import PopUp from '../../ui/PopUp.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import InheritedAuth from '../auth/InheritedAuth.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { holdEdits } from '../editor/pending';
  import { rememberScriptKind, rememberedScriptKind } from '../editor/request-tabs';
  import KvTable from '../kv/KvTable.svelte';
  import SplitPane from '../layout/SplitPane.svelte';
  import RequestSettings from '../request-settings/RequestSettings.svelte';
  import ScriptsPanel from '../scripts/ScriptsPanel.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import SoapOperations, { type SoapPick } from './SoapOperations.svelte';
  import type { ProtocolEditorProps } from './index';

  let { id, initial = null, response }: ProtocolEditorProps = $props();

  type Section = 'envelope' | 'headers' | 'auth' | 'scripts' | 'settings';
  type RawBody = Extract<Body_Deserialize, { type: 'raw' }>;

  const REQUEST_KINDS: readonly RequestKind[] = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];
  /** Short labels, as the GraphQL editor's kind pop-up reads them. */
  const SHORT_KINDS: readonly RequestKind[] = ['graphql', 'websocket', 'sse'];
  /** Typing settles this long before the text is sent to the draft. */
  const EDIT_DELAY_MS = 300;
  /** An envelope whose Body holds nothing yet: picking an operation fills it without asking. */
  const EMPTY_BODY = /<([\w.-]+:)?Body\b[^>]*?(\/>|>\s*<\/([\w.-]+:)?Body>)/;

  let request = $state<Request_Serialize | null>(null);
  /** Bumped when the envelope is replaced from outside the editor (reload, operation picked), so it reloads. */
  let revision = $state(0);
  let section = $state<Section>('envelope');
  /** Envelope text as typed; the code editor owns it while it lives. */
  let envelope = $state('');
  /** The WSDL as typed in the aside; Load commits it. */
  let wsdl = $state('');
  let typedUrl = $state<string | null>(null);
  let urlEl = $state<HTMLInputElement>();
  let envelopeHost = $state<HTMLElement>();
  let envelopeView: EditorView | null = null;
  let auto = $state<AutoHeader_Serialize[]>([]);
  let autoOpen = $state(false);
  let loading = $state(false);
  /** Why the last WSDL load or operation pick failed, translated. */
  let soapError = $state('');
  /** The operation waiting for the replace-envelope answer. */
  let confirming = $state<SoapPick | null>(null);
  /** Folder or collection whose settings are open from the inherited-auth line. */
  let configuring = $state<string | null>(null);
  /** Bumped to redraw the kind pop-up on SOAP after another kind was picked from it. */
  let kindPicks = $state(0);
  /** Below 1285 px the Operations aside lies over the panes while open. */
  let asideOpen = $state(false);
  let context = $state<VariableContext | null>(null);
  $effect(() => vars.context(id).subscribe((c) => (context = c)));
  $effect(() => {
    const c = context;
    if (envelopeView) updateVariableContext(envelopeView, c);
  });

  const body = $derived(request?.body?.type === 'raw' ? request.body : null);
  const soap = $derived<SoapSpec_Deserialize>(request?.soap ?? {});
  const selected = $derived<SoapPick>({ service: soap.service ?? '', port: soap.port ?? '', operation: soap.operation ?? '' });
  const services = $derived($soapServices[id] ?? null);
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  const authParent = $derived.by(() => {
    const node = findParent($workspace.tree, id);
    return node ? { kind: node.kind === 'Folder' ? ('folder' as const) : ('collection' as const), name: node.name } : null;
  });
  const tabItem = $derived($tabs.items.find((tab) => tab.requestId === id));
  const sending = $derived(tabItem !== undefined && $responses[tabItem.id]?.state === 'sending');

  const sections = $derived(
    (
      [
        ['envelope', 'soap-tab-envelope'],
        ['headers', 'editor-tab-headers'],
        ['auth', 'editor-tab-auth'],
        ['scripts', 'editor-tab-scripts'],
        ['settings', 'editor-tab-settings'],
      ] as const
    ).map(([key, labelKey]) => ({
      key,
      labelKey,
      testid: `soap-tab-${key}`,
      id: `soap-tab-${key}-${id}`,
      controls: `soap-panel-${id}`,
    })),
  );
  const kindOptions = $derived(
    REQUEST_KINDS.map((k) => ({ value: k, label: SHORT_KINDS.includes(k) ? kindLook(k, '').short : t(`request-kind-${k}`) })),
  );

  function composeUrl(r: Request_Serialize): string {
    const enc = (s: string, key: boolean) =>
      s.replace(key ? /[%&#= ]/g : /[%&# ]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`);
    const params = (r.params ?? []).filter((p) => p.enabled ?? true).map((p) => `${enc(p.key, true)}=${enc(p.value, false)}`);
    return params.length ? `${r.url}?${params.join('&')}` : r.url;
  }
  const shownUrl = $derived(request ? composeUrl(request) : '');

  /** `loaded`: the answer of `request_get`, which only ever sets the dirty mark. `text`: take the envelope and WSDL too. */
  function apply(draft: RequestDraft_Serialize, loaded = false, text = false) {
    request = draft.request;
    if (text) {
      envelope = draft.request.body?.type === 'raw' ? draft.request.body.text : '';
      wsdl = draft.request.soap?.wsdl ?? '';
    }
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    if (urlEl) urlEl.value = composeUrl(draft.request);
    typedUrl = null;
    void loadAuto();
  }

  async function loadAuto() {
    const current = id;
    try {
      const rows = await ipc.call('request_auto_headers', { id: current });
      if (current === id) auto = rows;
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function load(prefetched?: RequestDraft_Serialize | null): Promise<boolean> {
    const current = id;
    try {
      const draft = prefetched ?? (await ipc.call('request_get', { id: current }));
      if (current === id) apply(draft, true, true);
      return true;
    } catch (e) {
      const error = errorInfo(e);
      if (error.code === 'engine.not_found') tabs.closeRequests([current]);
      else notify.error(error);
      return false;
    }
  }

  $effect(() => {
    void id;
    untrack(() => void load(initial));
  });

  // A reload from disk (tab revision bumped) or a settled conflict swaps the draft: show what the engine holds.
  let seen: { id: string; revision: number } | null = null;
  $effect(() => {
    const current = { id, revision: tabItem?.revision ?? 0 };
    if (seen?.id === current.id && current.revision > seen.revision) {
      untrack(() => void load().then((loaded) => loaded && revision++));
    }
    seen = current;
  });
  let conflicted = false;
  $effect(() => {
    const now = $workspace.conflicts[id] !== undefined;
    if (conflicted && !now) untrack(() => void load().then((loaded) => loaded && revision++));
    conflicted = now;
  });

  /** Edits run one after another so drafts come back in the order they were made. */
  let queue: Promise<unknown> = Promise.resolve();
  function edit(change: RequestEdit_Deserialize): Promise<void> {
    const target = id;
    const next = queue
      .then(async () => {
        const draft = await ipc.call('request_edit', { id: target, edit: change });
        if (target === id) apply(draft);
      })
      .catch((e) => notify.error(errorInfo(e)));
    queue = next;
    return next;
  }

  /** The raw XML body holding `text`, keeping fields this editor does not know. */
  function bodyWith(text: string): RawBody {
    return { ...body, type: 'raw', lang: 'xml', text } as RawBody;
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending = false;
  function typed() {
    pending = true;
    clearTimeout(timer);
    timer = setTimeout(flush, EDIT_DELAY_MS);
  }
  function flush(): Promise<unknown> {
    clearTimeout(timer);
    if (pending && request) {
      pending = false;
      void edit({ Body: bodyWith(envelope) });
    }
    return queue;
  }
  /** Commits the WSDL as typed when it differs from the saved one. */
  function commitWsdl(): Promise<unknown> {
    const next = wsdl.trim();
    return request && next !== (soap.wsdl ?? '') ? edit({ Soap: { ...soap, wsdl: next } }) : queue;
  }
  // Send and save first commit the URL, WSDL and envelope still waiting.
  $effect(() =>
    holdEdits(() => {
      if (urlEl) onUrlChange(urlEl.value);
      void commitWsdl();
      return flush();
    }),
  );

  function onUrlChange(value: string) {
    const url = value.trim();
    if (request && url !== shownUrl) void edit({ Url: url });
  }

  async function loadAll(refresh: boolean) {
    const target = id;
    loading = true;
    soapError = '';
    try {
      await flush();
      await commitWsdl();
      if (target === id) await loadOperations(target, refresh, request);
    } catch (e) {
      const info = errorInfo(e);
      if (target === id) soapError = tCode(info.code, { message: info.message, ...info.detail });
    } finally {
      if (target === id) loading = false;
    }
  }

  /** The envelope holds text the user wrote: neither empty nor the one last filled from an operation. */
  function edited(): boolean {
    const text = envelope.trim();
    return text !== '' && envelope !== filledEnvelope(id) && !EMPTY_BODY.test(text);
  }

  function pick(p: SoapPick) {
    if (!request) return;
    if (edited()) confirming = p;
    else void fill(p);
  }

  /** Fills the request from operation `p`: the engine's envelope, the operation and its port's address. */
  async function fill(p: SoapPick) {
    const target = id;
    soapError = '';
    try {
      await flush();
      const text = await ipc.call('soap_envelope', { id: target, ...p, draft: request });
      if (target !== id) return;
      const port = services?.services.find((s) => s.name === p.service)?.ports.find((x) => x.name === p.port);
      const op = port?.operations.find((o) => o.name === p.operation);
      await edit({ Soap: { ...soap, ...p, version: port?.version ?? 'soap11', action: op?.action ?? '' } });
      if (port?.address) await edit({ Url: port.address });
      rememberEnvelope(target, text);
      envelope = text;
      pending = false;
      await edit({ Body: bodyWith(text) });
      if (target === id) revision++;
    } catch (e) {
      const info = errorInfo(e);
      if (target === id) soapError = tCode(info.code, { message: info.message, ...info.detail });
    }
  }

  function toggleAuto(name: string) {
    const disabled = request?.disabled_auto_headers ?? [];
    const off = disabled.some((n) => n.toLowerCase() === name.toLowerCase());
    void edit({ DisabledAutoHeaders: off ? disabled.filter((n) => n.toLowerCase() !== name.toLowerCase()) : [...disabled, name] });
  }

  async function pickKind(kind: RequestKind) {
    kindPicks++;
    await flush();
    await workspace.setRequestKind(id, kind);
  }

  /** Runs `command` for this pane: the pressed button takes focus first, so the focused pane is this one. */
  function press(e: MouseEvent, command: 'send' | 'cancel') {
    (e.currentTarget as HTMLElement).focus();
    void executeCommand(command);
  }

  // The envelope editor: XML with the request's variables highlighted, as in the body editor.
  $effect(() => {
    const host = envelopeHost;
    void revision;
    if (!host) return;
    const view = createEditor({
      parent: host,
      doc: untrack(() => envelope),
      lang: 'xml',
      onChange: (text) => {
        envelope = text;
        typed();
      },
      extensions: [variableExtensions(untrack(() => context))],
    });
    envelopeView = view;
    return () => {
      void flush();
      view.destroy();
      envelopeView = null;
    };
  });
</script>

<section class="soap" data-testid="soap-editor" aria-label={t('request-kind-soap')}>
  <div class="url-row">
    <span class="kind {kindLook('soap', '').cls}">
      {#key kindPicks}
        <PopUp
          testid="soap-kind"
          value="soap"
          options={kindOptions}
          size="lg"
          disabled={!request}
          aria-label={t('ctx-request-kind')}
          onchange={(kind) => void pickKind(kind)}
        />
      {/key}
    </span>
    <span class="fld lg url-field">
      <input
        class="url"
        class:drawn={!!context}
        data-testid="soap-url"
        bind:this={urlEl}
        title={shownUrl}
        aria-label={t('app-request-url')}
        placeholder={t('editor-url-placeholder')}
        spellcheck="false"
        autocomplete="off"
        value={shownUrl}
        readonly={!request}
        oninput={(e) => (typedUrl = e.currentTarget.value)}
        onchange={(e) => onUrlChange(e.currentTarget.value)}
      />
      {#if context}<TemplateOverlay value={typedUrl ?? shownUrl} {context} field={{ type: 'url' }} draw />{/if}
    </span>
    <Button testid="soap-send" variant="default" size="lg" disabled={!request} onclick={(e) => press(e, sending ? 'cancel' : 'send')}>
      {t(sending ? 'editor-cancel' : 'editor-send')}
    </Button>
    <span class="aside-toggle">
      <Button size="lg" aria-expanded={asideOpen} onclick={() => (asideOpen = !asideOpen)}>{t('soap-operations')}</Button>
    </span>
  </div>

  <div class="cols">
    <div class={['aside', asideOpen && 'open']}>
      <SoapOperations {services} bind:wsdl {selected} {loading} error={soapError} onload={(refresh) => void loadAll(refresh)} onpick={pick} />
    </div>
    <div class="work">
      {#if response}
        <SplitPane
          orientation={$layout.orientation}
          ratio={$layout.split_ratio ?? 0.5}
          oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
        >
          {#snippet first()}{@render parts()}{/snippet}
          {#snippet second()}{@render response()}{/snippet}
        </SplitPane>
      {:else}
        {@render parts()}
      {/if}
    </div>
  </div>
  {#if confirming}
    {@const p = confirming}
    <Alert
      titleKey="soap-envelope-replace-title"
      message={t('soap-envelope-replace-body', { operation: p.operation })}
      testid="soap-envelope-replace"
      onclose={() => (confirming = null)}
      actions={[
        {
          labelKey: 'app-confirm-cancel',
          variant: 'normal',
          testid: 'soap-envelope-replace-cancel',
          cancel: true,
          run: () => (confirming = null),
        },
        {
          labelKey: 'soap-envelope-replace-confirm',
          variant: 'default',
          testid: 'soap-envelope-replace-confirm',
          run: () => {
            const chosen = { ...p };
            confirming = null;
            void fill(chosen);
          },
        },
      ]}
    />
  {/if}
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</section>

{#snippet parts()}
  {#if request}
    <div class="parts">
      <SectionTabs tabs={sections} bind:active={section} testid="soap-tabs" label={t('editor-tabs-label')} overflow />
      <div class="panel" role="tabpanel" id="soap-panel-{id}" data-tab={section} aria-labelledby="soap-tab-{section}-{id}">
        {#if section === 'envelope'}
          <div class="code" data-testid="soap-envelope" bind:this={envelopeHost}></div>
        {:else if section === 'headers'}
          <KvTable
            rows={request.headers ?? []}
            label={t('editor-headers')}
            keyLabel={t('editor-header')}
            addLabel={t('editor-headers-add')}
            {context}
            templateField="header"
            from={t('editor-from-request')}
            onchange={(rows) => edit({ Headers: rows })}
          >
            {#snippet extraRows(describe)}
              {#if auto.length > 0}
                <tbody class="auto" id="soap-auto-{id}" aria-label={t('editor-auto-headers')}>
                  <tr class="auto-toggle-row">
                    <td colspan={describe ? 5 : 4}>
                      <button
                        type="button"
                        class="auto-toggle"
                        data-testid="auto-headers-toggle"
                        aria-expanded={autoOpen}
                        aria-controls="soap-auto-{id}"
                        onclick={() => (autoOpen = !autoOpen)}
                      >
                        <Icon name="chevron-right" size={12} />
                        {t('editor-auto-headers-toggle', { count: auto.length })}
                      </button>
                    </td>
                  </tr>
                  {#if autoOpen}
                    {#each auto as h (h.name)}
                      <tr
                        class="auto-row"
                        data-testid="auto-header-row"
                        data-name={h.name}
                        data-disabled={h.disabled || undefined}
                        data-overridden={h.overridden || undefined}
                        title={h.overridden ? t('editor-auto-overridden', { name: h.name }) : t('editor-auto-hint')}
                      >
                        <td class="cc">
                          <input
                            type="checkbox"
                            checked={!h.disabled}
                            aria-label={t('editor-auto-toggle', { name: h.name })}
                            onchange={() => toggleAuto(h.name)}
                          />
                        </td>
                        <td class="name" title={h.name}>{h.name}</td>
                        <td class="value" title={h.value ?? t('editor-auto-computed')}>
                          {h.value ?? t('editor-auto-computed')}{#if h.overridden}<span class="tag-note"
                              >{t('editor-auto-overridden-tag')}</span
                            >{/if}
                        </td>
                        {#if describe}<td></td>{/if}
                        <td class="dim">{t('editor-from-auto')}</td>
                      </tr>
                    {/each}
                  {/if}
                </tbody>
              {/if}
            {/snippet}
          </KvTable>
        {:else if section === 'auth'}
          <div class="pad">
            <AuthEditor {auth} {context} parent={authParent} tokenOwner={id} onchange={(next) => edit({ Auth: next as Auth_Deserialize })} />
            {#if auth.type === 'inherit'}
              <InheritedAuth requestId={id} onopen={(owner) => (configuring = owner)} />
            {/if}
          </div>
        {:else if section === 'scripts'}
          {#key revision}<ScriptsPanel
              scripts={request.scripts ?? {}}
              bind:kind={() => rememberedScriptKind(id), (k) => k && rememberScriptKind(id, k)}
              onchange={(scripts) => edit({ Scripts: scripts })}
              assertions={{ rows: request.assertions ?? [], onchange: (rows) => edit({ Assertions: rows }) }}
            />{/key}
        {:else}
          {#key revision}<RequestSettings {id} />{/key}
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

<style>
  .soap {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Kind pop-up, URL field and Send on one line that wraps when the pane is narrow. */
  .url-row {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    align-items: center;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  .kind {
    display: flex;
    flex: none;
    font-family: var(--mono);
    font-size: var(--fs-mono);
    font-weight: var(--fw-semibold);
  }
  .kind > :global(*) {
    flex: 1;
    color: inherit;
    border-radius: var(--r-inset);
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
  .aside-toggle {
    display: none;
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
  .work {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-inline-size: 0;
    min-block-size: 0;
  }
  .parts {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .panel {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
  }
  .code {
    flex: 1;
    min-block-size: 0;
  }
  .pad {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    padding: calc(var(--s1) * 3.5);
  }
  /* The automatic headers fold under one row of the headers table, as in the HTTP editor. */
  .auto-toggle-row td {
    padding: 0;
  }
  .auto-toggle {
    display: inline-flex;
    gap: var(--s1);
    align-items: center;
    padding: 0 var(--s2);
    border: 0;
    background: transparent;
    color: var(--fg-2);
    font-size: var(--fs-small);
    transition: color var(--fast) var(--ease);
  }
  .auto-toggle:hover {
    color: var(--fg);
  }
  .auto-toggle :global(svg) {
    transition: transform var(--fast) var(--ease);
  }
  .auto-toggle[aria-expanded='true'] :global(svg) {
    transform: rotate(90deg);
  }
  .auto-row td {
    color: var(--fg-2);
  }
  .auto-row .name,
  .auto-row .value {
    overflow: hidden;
    font-family: var(--mono);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .auto-row input {
    margin: 0;
    accent-color: var(--accent);
  }
  .auto-row[data-disabled] .name,
  .auto-row[data-disabled] .value,
  .auto-row[data-overridden] .value {
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--fg-2), transparent 40%);
  }
  .tag-note {
    margin-inline-start: var(--s2);
    font-family: var(--font);
  }
  /* Below 1285 px the Operations aside folds into a button that lays it over the panes. */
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
