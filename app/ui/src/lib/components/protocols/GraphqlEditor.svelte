<script lang="ts">
  // The request pane of a GraphQL request: kind pop-up, URL, operation pop-up and Run on one line, then
  // the sections (Query · Variables · Headers · Auth · Scripts · Settings · Docs) beside the response.
  // The engine owns the request: every change is one `request_edit`; query and variables text is sent
  // after a typing pause (and before Send / Save). Completion and lint follow the schema loaded for the
  // request (`schemas`); lint only marks, Run always sends. When the chosen operation is a subscription,
  // Run reads Subscribe / Stop: the engine opens a graphql-ws session for the tab and its message log
  // takes the place of the response.
  import { untrack } from 'svelte';
  import { EditorView } from '@codemirror/view';
  import { autocompletion } from '@codemirror/autocomplete';
  import type {
    Auth,
    Auth_Deserialize,
    Body_Deserialize,
    GraphqlWsProtocol,
    GraphqlWsSpec_Deserialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
    VariableContext,
  } from '../../bindings';
  import { createEditor } from '../../cm';
  import { graphqlExtensions, graphqlHighlightStyle, operationsOf, setSchema, type OperationType } from '../../cm/graphql';
  import { updateVariableContext, variableExtensions } from '../../cm/variables';
  import { executeCommand } from '../../commands';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { schemas } from '../../stores/graphql-schema';
  import { layout } from '../../stores/layout';
  import { notify } from '../../stores/notify';
  import { responses } from '../../stores/responses';
  import { clearLog, sessions, setSubscription } from '../../stores/session';
  import { tabs } from '../../stores/tabs';
  import { vars } from '../../stores/vars';
  import { findParent, workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import { kindLook } from '../../ui/method';
  import PopUp from '../../ui/PopUp.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import TextField from '../../ui/TextField.svelte';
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
  import GraphqlDocs, { type DocsFocus } from './GraphqlDocs.svelte';
  import MessageLog from './MessageLog.svelte';
  import type { ProtocolEditorProps } from './index';

  let { id, tabId, initial = null, response }: ProtocolEditorProps = $props();

  type Section = 'query' | 'variables' | 'headers' | 'auth' | 'scripts' | 'settings' | 'docs';
  type GraphqlBody = Extract<Body_Deserialize, { type: 'graphql' }>;

  const REQUEST_KINDS: readonly RequestKind[] = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];
  /** Typing settles this long before the text is sent to the draft. */
  const EDIT_DELAY_MS = 300;
  /** From this window width the docs sit in an aside beside the editor; below, behind the Docs tab. */
  const DOCS_ASIDE_MIN_WIDTH = 1285;

  let request = $state<Request_Serialize | null>(null);
  /** Bumped when the whole draft is replaced from outside (reloaded from disk), so the editors reload. */
  let revision = $state(0);
  let section = $state<Section>('query');
  /** Query and variables text as typed; the code editors own it while they live. */
  let query = $state('');
  let variables = $state('');
  let operations = $state<{ name: string; type: OperationType }[]>([]);
  let typedUrl = $state<string | null>(null);
  let urlEl = $state<HTMLInputElement>();
  let queryHost = $state<HTMLElement>();
  let variablesHost = $state<HTMLElement>();
  let queryView = $state<EditorView | null>(null);
  let variablesView: EditorView | null = null;
  /** Folder or collection whose settings are open from the inherited-auth line. */
  let configuring = $state<string | null>(null);
  /** Bumped to redraw the kind pop-up on GraphQL after another kind was picked from it. */
  let kindPicks = $state(0);
  let windowWidth = $state(0);
  const docsAside = $derived(windowWidth >= DOCS_ASIDE_MIN_WIDTH);
  /** The field a chosen completion shows in the docs. */
  let docsFocus = $state<DocsFocus | null>(null);
  let context = $state<VariableContext | null>(null);
  $effect(() => vars.context(id).subscribe((c) => (context = c)));
  $effect(() => {
    const c = context;
    if (variablesView) updateVariableContext(variablesView, c);
  });

  const body = $derived(request?.body?.type === 'graphql' ? request.body : null);
  const operationName = $derived(body?.operation_name ?? null);
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  const authParent = $derived.by(() => {
    const node = findParent($workspace.tree, id);
    return node ? { kind: node.kind === 'Folder' ? ('folder' as const) : ('collection' as const), name: node.name } : null;
  });
  const schema = $derived.by(() => {
    const entry = $schemas[id];
    return entry && 'info' in entry ? entry.info : null;
  });
  const tabItem = $derived($tabs.items.find((tab) => tab.requestId === id));
  const sending = $derived(tabItem !== undefined && $responses[tabItem.id]?.state === 'sending');
  const tab = $derived(tabId ?? tabItem?.id ?? '');
  const session = $derived($sessions[tab]);
  const subscribed = $derived(session?.state === 'live' || session?.state === 'connecting');

  /** Number of variables in the Variables object; none while it is empty or not an object yet. */
  const variableCount = $derived.by(() => {
    try {
      const value: unknown = JSON.parse(variables);
      return value && typeof value === 'object' && !Array.isArray(value) ? Object.keys(value).length : 0;
    } catch {
      return 0;
    }
  });
  const sections = $derived(
    (
      [
        ['query', 'graphql-tab-query'],
        ['variables', 'graphql-tab-variables'],
        ['headers', 'editor-tab-headers'],
        ['auth', 'editor-tab-auth'],
        ['scripts', 'editor-tab-scripts'],
        ['settings', 'editor-tab-settings'],
        ['docs', 'graphql-tab-docs'],
      ] as const
    )
      .filter(([key]) => key !== 'docs' || !docsAside)
      .map(([key, labelKey]) => ({
      key,
      labelKey,
      testid: `graphql-tab-${key}`,
      id: `graphql-tab-${key}-${id}`,
      controls: `graphql-panel-${id}`,
      count: key === 'variables' && variableCount > 0 ? String(variableCount) : undefined,
    })),
  );

  // Short labels (`GQL`), as the method pop-up of an HTTP request shows `GET` (M7A AC-20.g); gRPC and
  // MCP read their `request-kind-*` strings (M7B T16 spec).
  const SHORT_KINDS: readonly RequestKind[] = ['graphql', 'websocket', 'sse'];
  const kindOptions = $derived(
    REQUEST_KINDS.map((k) => ({ value: k, label: SHORT_KINDS.includes(k) ? kindLook(k, '').short : t(`request-kind-${k}`) })),
  );
  const operationOptions = $derived.by(() => {
    const named = [...new Map(operations.filter((o) => o.name).map((o) => [o.name, o])).values()];
    const options = named.map((o) => ({ value: o.name, label: `${o.type} ${o.name}`, disabled: false }));
    // The saved operation is shown even when the document no longer has it.
    if (!named.some((o) => o.name === operationName)) {
      options.unshift({ value: operationName ?? '', label: operationName || t('graphql-operation-label'), disabled: true });
    }
    return options;
  });
  const subscribes = $derived(operations.some((o) => o.type === 'subscription'));
  /** The operation Run runs: the chosen one, or the document's only one. */
  const chosenOf = (ops: typeof operations, name: string | null) =>
    ops.find((o) => o.name === name) ?? (ops.length === 1 ? ops[0] : undefined);
  const chosen = $derived(chosenOf(operations, operationName));
  const subscription = $derived(chosen?.type === 'subscription');
  /** The document's operations; parsing waits for the lazy GraphQL chunk on first use. */
  const parsed = $derived(operationsOf(query));
  // Send awaits the parse, so a Send right after opening subscribes a chosen subscription.
  $effect(() => {
    const requestId = id;
    const name = operationName;
    setSubscription(requestId, parsed.then((ops) => chosenOf(ops, name)?.type === 'subscription'));
    return () => setSubscription(requestId, false);
  });
  /** The message log replaces the response while subscribed, and after it while a subscription is chosen. */
  const showLog = $derived(subscribed || (subscription && session !== undefined && session.state !== 'idle'));
  const closeError = $derived.by(() => {
    const error = session?.error;
    return error ? tCode(error.code, { message: error.message, ...error.detail }) : '';
  });
  const runLabel = $derived(
    sending ? 'editor-cancel' : subscribed ? 'graphql-stop' : subscription ? 'graphql-subscribe' : 'graphql-run',
  );

  const graphqlWs = $derived<GraphqlWsSpec_Deserialize>(request?.graphql_ws ?? {});
  const wsProtocols = $derived<{ value: GraphqlWsProtocol; label: string }[]>([
    { value: 'auto', label: t('graphql-ws-protocol-auto') },
    { value: 'transport_ws', label: t('graphql-ws-protocol-transport-ws') },
    { value: 'legacy', label: t('graphql-ws-protocol-legacy') },
  ]);
  /** Edits the subscription settings; empty fields are left out, and no field left removes the block. */
  function editGraphqlWs(change: { url?: string; protocol?: GraphqlWsProtocol; init_payload?: string }) {
    const next: GraphqlWsSpec_Deserialize = { ...graphqlWs, ...change };
    if (!next.url) delete next.url;
    if (!next.protocol || next.protocol === 'auto') delete next.protocol;
    if (!next.init_payload) delete next.init_payload;
    void edit({ GraphqlWs: Object.keys(next).length ? next : null });
  }
  /** The Variables text on one line, for the foot under the query. */
  const variablesLine = $derived(variables.replace(/\s+/g, ' ').trim());

  // The docs live in the aside once it shows: the Docs tab is gone then.
  $effect(() => {
    if (docsAside && untrack(() => section) === 'docs') section = 'query';
  });

  /** A completion was chosen: the docs open its parent type with the field marked. */
  function showInDocs(field?: string, _type?: string, parentType?: string) {
    if (parentType) docsFocus = { type: parentType.replace(/[[\]!]/g, ''), field };
  }

  $effect(() => {
    let live = true;
    void parsed.then((found) => live && (operations = found));
    return () => {
      live = false;
    };
  });

  function composeUrl(r: Request_Serialize): string {
    const enc = (s: string, key: boolean) =>
      s.replace(key ? /[%&#= ]/g : /[%&# ]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`);
    const params = (r.params ?? []).filter((p) => p.enabled ?? true).map((p) => `${enc(p.key, true)}=${enc(p.value, false)}`);
    return params.length ? `${r.url}?${params.join('&')}` : r.url;
  }
  const shownUrl = $derived(request ? composeUrl(request) : '');

  /** `loaded`: the answer of `request_get`, which only ever sets the dirty mark. `text`: take the query and variables too. */
  function apply(draft: RequestDraft_Serialize, loaded = false, text = false) {
    request = draft.request;
    if (text) {
      const b = draft.request.body?.type === 'graphql' ? draft.request.body : null;
      query = b?.query ?? '';
      variables = b?.variables ?? '';
    }
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    if (urlEl) urlEl.value = composeUrl(draft.request);
    typedUrl = null;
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

  /** The GraphQL body with the current text, keeping fields this editor does not know. */
  function bodyWith(operation: string | null): GraphqlBody {
    return { ...body, type: 'graphql', query, variables, operation_name: operation };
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
      void edit({ Body: bodyWith(operationName) });
    }
    return queue;
  }
  // Send and save first commit the URL and text still waiting for the typing pause.
  $effect(() =>
    holdEdits(() => {
      if (urlEl) onUrlChange(urlEl.value);
      return flush();
    }),
  );

  function onUrlChange(value: string) {
    const url = value.trim();
    if (request && url !== shownUrl) void edit({ Url: url });
  }

  function pickOperation(name: string) {
    if (!request || name === operationName) return;
    pending = false;
    clearTimeout(timer);
    void edit({ Body: bodyWith(name) });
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

  // The query editor: GraphQL support loads with the first one; the schema follows `schemas`.
  $effect(() => {
    const host = queryHost;
    void revision;
    if (!host) return;
    const doc = untrack(() => query);
    let gone = false;
    let view: EditorView | null = null;
    Promise.all([graphqlExtensions(untrack(() => schema) ?? undefined), import('cm6-graphql')])
      .then(([ext, cm]) => {
        if (gone) return;
        const created = createEditor({
          parent: host,
          doc,
          lang: 'text',
          highlight: graphqlHighlightStyle,
          onChange: (text) => {
            query = text;
            typed();
          },
          extensions: [
            ext,
            EditorView.updateListener.of((u) => {
              if (!u.transactions.some((tr) => tr.isUserEvent('input.complete'))) return;
              // The field is read inside the inserted word: at its end the next token is the one found.
              const head = u.state.selection.main.head;
              const inside = u.state.update({ selection: { anchor: Math.max(0, head - 1) } }).state;
              cm.showInDocsCommand({ state: inside } as unknown as EditorView);
            }),
            // A completion is taken as soon as it shows (Enter, Tab or a click), with no settle delay.
            autocompletion({ interactionDelay: 0 }),
          ],
        });
        cm.updateOpts(created, { onShowInDocs: showInDocs });
        view = created;
        queryView = view;
      })
      .catch((e) => notify.error(errorInfo(e)));
    return () => {
      gone = true;
      void flush();
      view?.destroy();
      queryView = null;
    };
  });
  $effect(() => {
    const view = queryView;
    const info = schema;
    if (view) setSchema(view, info).catch((e) => notify.error(errorInfo(e)));
  });

  // The variables editor: JSON with the request's variables highlighted, as in the body editor.
  $effect(() => {
    const host = variablesHost;
    void revision;
    if (!host) return;
    const view = createEditor({
      parent: host,
      doc: untrack(() => variables),
      lang: 'json',
      onChange: (text) => {
        variables = text;
        typed();
      },
      extensions: [variableExtensions(untrack(() => context))],
    });
    variablesView = view;
    return () => {
      void flush();
      view.destroy();
      variablesView = null;
    };
  });
</script>

<svelte:window bind:innerWidth={windowWidth} />

<section class="graphql" data-testid="graphql-editor" aria-label={t('request-kind-graphql')}>
  <div class="url-row">
    <span class="kind m-gql">
      {#key kindPicks}
        <PopUp
          testid="graphql-kind"
          value="graphql"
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
        bind:this={urlEl}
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
    <span class="operation">
      <PopUp
        testid="graphql-operation"
        value={operationName ?? ''}
        options={operationOptions}
        size="lg"
        disabled={!request}
        aria-label={t('graphql-operation-label')}
        onchange={pickOperation}
      />
    </span>
    <Button testid="graphql-run" variant="default" size="lg" disabled={!request} onclick={(e) => press(e, sending || subscribed ? 'cancel' : 'send')}>
      {t(runLabel)}
    </Button>
  </div>

  <div class="main">
    <div class="work">
      {#if response}
        <SplitPane
          orientation={$layout.orientation}
          ratio={$layout.split_ratio ?? 0.5}
          oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
        >
          {#snippet first()}{@render parts()}{/snippet}
          {#snippet second()}
            {#if showLog}{@render subscriptionLog()}{:else}{@render response()}{/if}
          {/snippet}
        </SplitPane>
      {:else}
        {@render parts()}
      {/if}
    </div>
    {#if docsAside && request}
      <aside class="docs-aside">
        <GraphqlDocs {id} focus={docsFocus} />
      </aside>
    {/if}
  </div>
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</section>

{#snippet subscriptionLog()}
  <div class="subscription" data-testid="graphql-subscription">
    {#if closeError}<p class="close-err" role="alert">{closeError}</p>{/if}
    <MessageLog
      variant="graphql"
      tabId={tab}
      rows={session?.rows ?? []}
      closed={session?.closed ?? null}
      clear={() => clearLog(tab)}
    />
  </div>
{/snippet}

{#snippet wsSettings()}
  {@const uid = `graphql-ws-${id}`}
  <div class="pad">
    <Card testid="graphql-ws-group">
      <FormRow label={t('graphql-ws-group')} heading />
      <FormRow label={t('graphql-ws-url')} id="{uid}-url" grow>
        <TextField
          testid="graphql-ws-url"
          mono
          spellcheck="false"
          autocomplete="off"
          aria-labelledby="{uid}-url"
          placeholder={t('graphql-ws-url-placeholder')}
          value={graphqlWs.url ?? ''}
          onchange={(e) => editGraphqlWs({ url: e.currentTarget.value.trim() })}
        />
      </FormRow>
      <FormRow label={t('graphql-ws-protocol')} id="{uid}-protocol">
        <PopUp
          testid="graphql-ws-protocol"
          value={graphqlWs.protocol ?? 'auto'}
          options={wsProtocols}
          title={t('graphql-ws-protocol-hint')}
          aria-labelledby="{uid}-protocol"
          onchange={(protocol) => editGraphqlWs({ protocol })}
        />
      </FormRow>
      <FormRow label={t('graphql-ws-init')} id="{uid}-init" grow>
        <textarea
          class="input mono init"
          data-testid="graphql-ws-init"
          spellcheck="false"
          aria-labelledby="{uid}-init"
          value={graphqlWs.init_payload ?? ''}
          onchange={(e) => editGraphqlWs({ init_payload: e.currentTarget.value })}
        ></textarea>
      </FormRow>
    </Card>
  </div>
{/snippet}

{#snippet parts()}
  {#if request}
    <div class="parts">
      <SectionTabs tabs={sections} bind:active={section} testid="graphql-tabs" label={t('editor-tabs-label')} overflow />
      <div class="panel" role="tabpanel" id="graphql-panel-{id}" data-tab={section} aria-labelledby="graphql-tab-{section}-{id}">
        {#if section === 'query'}
          <div class="code" bind:this={queryHost}></div>
          {#if variablesLine || subscribes}
            <p class="foot">
              {#if variablesLine}
                {@const line = t('graphql-foot-variables', { json: variablesLine })}
                <span class="vars" data-testid="graphql-foot-variables" title={line}>{line}</span>
              {/if}
              {#if subscribes}
                <span class="hint" data-testid="graphql-subscription-hint">{t('graphql-subscription-hint')}</span>
              {/if}
            </p>
          {/if}
        {:else if section === 'variables'}
          <div class="code" bind:this={variablesHost}></div>
        {:else if section === 'headers'}
          <KvTable
            rows={request.headers ?? []}
            label={t('editor-headers')}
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
        {:else if section === 'scripts'}
          {#key revision}<ScriptsPanel
              scripts={request.scripts ?? {}}
              bind:kind={() => rememberedScriptKind(id), (k) => k && rememberScriptKind(id, k)}
              onchange={(scripts) => edit({ Scripts: scripts })}
              assertions={{ rows: request.assertions ?? [], onchange: (rows) => edit({ Assertions: rows }) }}
            />{/key}
        {:else if section === 'settings'}
          {#key revision}<RequestSettings {id} />{/key}
          {@render wsSettings()}
        {:else if !docsAside}
          <GraphqlDocs {id} focus={docsFocus} />
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

<style>
  .graphql {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* The editor and response, with the docs aside beside them on a wide window. */
  .main {
    display: flex;
    flex: 1;
    min-block-size: 0;
  }
  .work {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-inline-size: 0;
    min-block-size: 0;
  }
  .docs-aside {
    display: flex;
    flex: 0 1 calc(var(--s5) * 13);
    min-inline-size: 0;
    min-block-size: 0;
    border-inline-start: var(--hairline) solid var(--sep);
    background: var(--bg-2);
  }
  /* Kind pop-up, URL field, operation pop-up and Run on one line that wraps when the pane is narrow. */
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
    flex: 1 1 calc(var(--s8) * 9);
    min-inline-size: 0;
    padding: 0;
    overflow: visible;
    font-family: var(--mono);
    font-size: var(--fs-url);
  }
  .url {
    align-self: stretch;
    flex: 1;
    min-inline-size: 0;
    padding-inline: var(--s2);
    border: var(--hairline) solid transparent;
    font: inherit;
  }
  .url.drawn {
    color: transparent;
    caret-color: var(--fg);
  }
  .operation {
    display: flex;
    flex: 0 1 auto;
    min-inline-size: 0;
    max-inline-size: calc(var(--s8) * 6);
  }
  .operation > :global(*) {
    flex: 1;
    min-inline-size: 0;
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
  /* The footer under the query, as in the mockup: the variables left, the subscription hint right. */
  .foot {
    display: flex;
    flex: none;
    gap: var(--s3);
    margin: 0;
    padding: var(--s2) var(--s3);
    border-top: var(--hairline) solid var(--sep);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .vars {
    flex: 0 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    flex: none;
    margin-inline-start: auto;
  }
  /* The result pane of a subscription: the coded close error over the message log. */
  .subscription {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .close-err {
    flex: none;
    margin: 0;
    padding: var(--s1) var(--s3);
    color: var(--err);
  }
  .init {
    inline-size: 100%;
    block-size: calc(var(--s1) * 14);
    font-size: var(--fs-mono);
    resize: vertical;
  }
</style>
