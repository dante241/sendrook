<script lang="ts">
  // The request pane of a WebSocket, Server-Sent Events, MQTT or Socket.IO request. The request line: the
  // kind pop-up (every request kind, as at the start of every editor's line), the switch between the four
  // realtime kinds, the status pill (a polite live region), the URL (cut with `…`, the full URL as its title), Connect ⇄
  // Disconnect and the summary of the open connection. Under it the folded Headers / Auth / Settings
  // strip and the message log of the tab's session, with the composer (WebSocket, MQTT and Socket.IO) under
  // the log's rows and the Connection card in its aside; Socket.IO adds the listener chips to the log
  // and its own composer and card fields; MQTT its composer, the Subscriptions above the card and its
  // card fields. The engine owns the request: every change is one `request_edit`.
  import { untrack } from 'svelte';
  import type {
    Auth,
    Auth_Deserialize,
    InheritedAuth_Serialize,
    MqttSpec,
    MqttSpec_Deserialize,
    RealtimeSpec,
    RealtimeSpec_Deserialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
    SavedEmit,
    SavedMessage,
    SavedPublish,
    SocketioSpec,
    SocketioSpec_Deserialize,
    VariableContext,
  } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { errorInfo, ipc, listenWindow } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { clearLog, connect, disconnect, sessions } from '../../stores/session';
  import { tabs } from '../../stores/tabs';
  import { vars } from '../../stores/vars';
  import { findParent, requestKindOf, workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import InheritedAuth from '../auth/InheritedAuth.svelte';
  import { authTypeLabel } from '../auth/auth-fields';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import { holdEdits } from '../editor/pending';
  import KvTable from '../kv/KvTable.svelte';
  import RequestSettings from '../request-settings/RequestSettings.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import Composer from './Composer.svelte';
  import KindPicker from './KindPicker.svelte';
  import ConnectionCard from './ConnectionCard.svelte';
  import MessageLog from './MessageLog.svelte';
  import MqttSubscriptions from './MqttSubscriptions.svelte';
  import type { ProtocolEditorProps } from './index';

  let { id, tabId, initial = null }: ProtocolEditorProps = $props();

  type Kind = 'websocket' | 'sse' | 'mqtt' | 'socketio';
  type Section = 'headers' | 'auth' | 'settings';

  const KINDS = [
    { value: 'websocket', labelKey: 'realtime-kind-websocket' },
    { value: 'sse', labelKey: 'realtime-kind-sse' },
    { value: 'mqtt', labelKey: 'realtime-kind-mqtt' },
    { value: 'socketio', labelKey: 'realtime-kind-socketio' },
  ] as const;
  const STATUS = {
    live: { key: 'realtime-status-live', tone: 'ok' },
    connecting: { key: 'realtime-status-connecting', tone: 'warn' },
    closed: { key: 'realtime-status-closed', tone: 'err' },
  } as const;

  let request = $state<Request_Serialize | null>(null);
  /** Bumped when the whole draft is replaced from outside (reloaded from disk), so the panels reload. */
  let revision = $state(0);
  let urlEl = $state<HTMLInputElement>();
  let typedUrl = $state<string | null>(null);
  let configOpen = $state(false);
  let section = $state<Section>('headers');
  let connectError = $state('');
  /** Folder or collection whose settings are open from the inherited-auth line. */
  let configuring = $state<string | null>(null);
  let inherited = $state<InheritedAuth_Serialize | null>(null);
  let now = $state(Date.now());
  /** The messages the log's filter shows, while one narrows it: the summary counts those. */
  let matched = $state<number | null>(null);
  let context = $state<VariableContext | null>(null);
  $effect(() => vars.context(id).subscribe((c) => (context = c)));

  const tabItem = $derived($tabs.items.find((tab) => tab.requestId === id));
  const tab = $derived(tabId ?? tabItem?.id ?? '');
  const session = $derived($sessions[tab]);
  const phase = $derived(session?.state ?? 'idle');
  const active = $derived(phase === 'live' || phase === 'connecting');
  const kind = $derived.by<Kind>(() => {
    const k = requestKindOf($workspace.tree, id);
    return k === 'sse' || k === 'socketio' || k === 'mqtt' ? k : 'websocket';
  });
  const realtime = $derived<RealtimeSpec>(request?.realtime ?? {});
  const socketio = $derived<SocketioSpec>(request?.socketio ?? {});
  const mqtt = $derived<MqttSpec>(request?.mqtt ?? {});
  /** The namespace and session id the engine reported on the last Socket.IO `open` row; `/` before it. */
  const sioOpen = $derived.by(() => {
    const rows = session?.rows ?? [];
    for (let i = rows.length - 1; i >= 0; i--) {
      const m = rows[i];
      if (m.dir === 'info' && m.kind === 'open' && m.event != null) return { namespace: m.event, sid: m.preview };
    }
    return { namespace: '/', sid: '' };
  });
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  const authParent = $derived.by(() => {
    const node = findParent($workspace.tree, id);
    return node ? { kind: node.kind === 'Folder' ? ('folder' as const) : ('collection' as const), name: node.name } : null;
  });
  const authSource = $derived.by(() => {
    if (auth.type !== 'inherit') return sourceLine(auth.type, 'request');
    const owner = inherited?.owner;
    return inherited && owner ? sourceLine(inherited.auth.type, owner.kind === 'folder' ? 'folder' : 'collection') : null;
  });
  const sections = $derived(
    (
      [
        ['headers', 'editor-tab-headers'],
        ['auth', 'editor-tab-auth'],
        ['settings', 'editor-tab-settings'],
      ] as const
    ).map(([key, labelKey]) => ({
      key,
      labelKey,
      testid: `realtime-tab-${key}`,
      id: `realtime-tab-${key}-${id}`,
      controls: `realtime-panel-${id}`,
    })),
  );

  function sourceLine(type: string, owner: 'request' | 'folder' | 'collection'): string {
    return t('realtime-connection-auth-source', { type: authTypeLabel(type), owner: t(`realtime-connection-auth-owner-${owner}`) });
  }

  /** Minutes, rounded (`4 min`), or seconds under a minute, in the language's short unit. */
  function elapsed(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const [value, unit] = total < 60 ? [total, 'second'] : [Math.round(total / 60), 'minute'];
    return new Intl.NumberFormat(currentLang(), { style: 'unit', unit, unitDisplay: 'short' }).format(value);
  }

  // The summary's duration counts while the connection is open.
  $effect(() => {
    if (phase !== 'live') return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  // Where an inherited auth comes from, for the Connection card; it follows workspace changes.
  $effect(() => {
    if (auth.type !== 'inherit') return;
    const current = id;
    const reload = () =>
      ipc
        .call('request_inherited_auth', { id: current })
        .then((next) => current === id && (inherited = next))
        .catch((e) => notify.error(errorInfo(e)));
    void reload();
    const unlisten = listenWindow('workspace://changed', () => void reload());
    return () => void unlisten.then((stop) => stop());
  });

  function composeUrl(r: Request_Serialize): string {
    const enc = (s: string, key: boolean) =>
      s.replace(key ? /[%&#= ]/g : /[%&# ]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`);
    const params = (r.params ?? []).filter((p) => p.enabled ?? true).map((p) => `${enc(p.key, true)}=${enc(p.value, false)}`);
    return params.length ? `${r.url}?${params.join('&')}` : r.url;
  }
  const shownUrl = $derived(request ? composeUrl(request) : '');

  /** `loaded`: the answer of `request_get`, which only ever sets the dirty mark. */
  function apply(draft: RequestDraft_Serialize, loaded = false) {
    request = draft.request;
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    if (urlEl) urlEl.value = composeUrl(draft.request);
    typedUrl = null;
  }

  async function load(prefetched?: RequestDraft_Serialize | null): Promise<boolean> {
    const current = id;
    try {
      const draft = prefetched ?? (await ipc.call('request_get', { id: current }));
      if (current === id) apply(draft, true);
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
    const isConflicted = $workspace.conflicts[id] !== undefined;
    if (conflicted && !isConflicted) untrack(() => void load().then((loaded) => loaded && revision++));
    conflicted = isConflicted;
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

  /** The `realtime` settings with `change`, keeping the rest (the edit replaces them whole). */
  function editRealtime(change: Partial<RealtimeSpec>) {
    void edit({ Realtime: { ...realtime, ...change } as RealtimeSpec_Deserialize });
  }

  /** The `socketio` settings with `change`, keeping the rest (the edit replaces them whole). */
  function editSocketio(change: Partial<SocketioSpec>) {
    void edit({ Socketio: { ...socketio, ...change } as SocketioSpec_Deserialize });
  }

  /** The `mqtt` settings with `change`, keeping the rest (the edit replaces them whole). */
  function editMqtt(change: Partial<MqttSpec>) {
    void edit({ Mqtt: { ...mqtt, ...change } as MqttSpec_Deserialize });
  }

  function onUrlChange(value: string) {
    const url = value.trim();
    if (request && url !== shownUrl) void edit({ Url: url });
  }
  // Send and save first commit a URL still being typed.
  $effect(() =>
    holdEdits(() => {
      if (urlEl) onUrlChange(urlEl.value);
      return queue;
    }),
  );

  /** The kind just picked from the pop-up or the protocol control: both show it until the engine has
   *  switched the request (the pane then swaps editors). */
  let switching = $state<RequestKind | null>(null);
  const shownKind = $derived(switching ?? kind);
  async function pickKind(next: RequestKind) {
    switching = next;
    try {
      if (urlEl) onUrlChange(urlEl.value);
      await queue;
      await workspace.setRequestKind(id, next);
    } finally {
      if (switching === next) switching = null;
    }
  }

  async function toggleConnection() {
    if (!tab) return;
    if (active) {
      try {
        await disconnect(tab);
      } catch (e) {
        notify.error(errorInfo(e));
      }
      return;
    }
    connectError = '';
    if (urlEl) onUrlChange(urlEl.value);
    await queue;
    try {
      await connect(tab, id);
    } catch (e) {
      const info = errorInfo(e);
      connectError = tCode(info.code, { message: info.message, ...info.detail });
      notify.error(info);
    }
  }
</script>

<section class="realtime" data-testid="realtime-editor" data-request-id={id} aria-label={t(`request-kind-${kind}`)}>
  <div class="url-row">
    <KindPicker testid="realtime-request-kind" kind={shownKind} disabled={!request} onkind={pickKind} />
    <Segmented
      options={KINDS}
      value={shownKind}
      label={t('ctx-request-kind')}
      testid="realtime-kind"
      onchange={(next) => void pickKind(next)}
    />
    <span class="status" data-testid="realtime-status" aria-live="polite">
      {#if phase !== 'idle'}
        <StatusPill tone={STATUS[phase].tone}>{t(STATUS[phase].key)}</StatusPill>
      {/if}
    </span>
    <span class="fld lg url-field">
      <input
        class="url"
        class:drawn={!!context}
        bind:this={urlEl}
        data-testid="realtime-url"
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
    <Button testid="realtime-connect" variant={active ? 'normal' : 'default'} size="lg" disabled={!request || !tab} onclick={toggleConnection}>
      {t(active ? 'realtime-disconnect' : 'realtime-connect')}
    </Button>
    {#if phase === 'live' && session?.openedAt != null}
      <span class="summary" data-testid="realtime-summary">
        {t('realtime-summary', { duration: elapsed(now - session.openedAt), count: matched ?? session.count })}
      </span>
    {/if}
  </div>
  {#if connectError}<p class="conn-err">{connectError}</p>{/if}

  {#if request}
    <div class="config">
      <div class="toggle">
        <Button
          variant="plain"
          size="sm"
          testid="realtime-config-toggle"
          aria-expanded={configOpen}
          aria-controls="realtime-panel-{id}"
          onclick={() => (configOpen = !configOpen)}>{t('realtime-config-toggle')}</Button
        >
      </div>
      {#if configOpen}
        <SectionTabs tabs={sections} bind:active={section} testid="realtime-tabs" label={t('editor-tabs-label')} />
        <div class="panel" role="tabpanel" id="realtime-panel-{id}" aria-labelledby="realtime-tab-{section}-{id}">
          {#if section === 'headers'}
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
          {:else}
            {#key revision}<RequestSettings {id} />{/key}
          {/if}
        </div>
      {/if}
    </div>
  {/if}

  {#if tab}
    <div class="log">
      <MessageLog
        tabId={tab}
        rows={session?.rows ?? []}
        closed={session?.closed ?? null}
        clear={() => clearLog(tab)}
        foot={request && kind !== 'sse' ? composer : undefined}
        side={request ? connection : undefined}
        listeners={kind === 'socketio' ? (socketio.listeners ?? []) : null}
        onlisten={(name) => editSocketio({ listeners: [...(socketio.listeners ?? []), name] })}
        bind:matched
      />
    </div>
  {/if}
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</section>

{#snippet composer()}
  {#if kind === 'socketio'}
    <Composer
      kind="socketio"
      tabId={tab}
      saved={socketio.messages ?? []}
      live={phase === 'live'}
      onsave={(messages: SavedEmit[]) => editSocketio({ messages })}
    />
  {:else if kind === 'mqtt'}
    <Composer
      kind="mqtt"
      tabId={tab}
      saved={mqtt.messages ?? []}
      live={phase === 'live'}
      onsave={(messages: SavedPublish[]) => editMqtt({ messages })}
    />
  {:else}
    <Composer
      kind="websocket"
      tabId={tab}
      saved={realtime.messages ?? []}
      live={phase === 'live'}
      onsave={(messages: SavedMessage[]) => editRealtime({ messages })}
    />
  {/if}
{/snippet}

{#snippet connection()}
  {#if kind === 'socketio'}
    <!-- Reconnect is on unless set off; on is written as no setting. -->
    <ConnectionCard
      subprotocol={null}
      {authSource}
      pingIntervalS={null}
      reconnect={socketio.reconnect ?? true}
      pings={false}
      onping={() => {}}
      onreconnect={(on) => editSocketio({ reconnect: on ? undefined : false })}
      sio={{
        path: socketio.path ?? '',
        namespace: sioOpen.namespace,
        sid: sioOpen.sid,
        auth: socketio.auth ?? '',
        onpath: (path) => editSocketio({ path }),
        onauth: (auth) => editSocketio({ auth }),
      }}
    />
  {:else if kind === 'mqtt'}
    <MqttSubscriptions
      tabId={tab}
      subscriptions={mqtt.subscriptions ?? []}
      live={phase === 'live'}
      onchange={(subscriptions) => editMqtt({ subscriptions })}
    />
    <!-- Reconnect is on unless set off; on is written as no setting. The keep-alive is MQTT's ping. -->
    <ConnectionCard
      subprotocol={session?.subprotocol ?? null}
      {authSource}
      pingIntervalS={null}
      reconnect={mqtt.reconnect ?? true}
      pings={false}
      onping={() => {}}
      onreconnect={(on) => editMqtt({ reconnect: on ? undefined : false })}
      mqtt={{ spec: mqtt, onchange: editMqtt }}
    />
  {:else}
    <ConnectionCard
      subprotocol={session?.subprotocol ?? null}
      {authSource}
      pingIntervalS={realtime.ping_interval_s ?? null}
      reconnect={realtime.reconnect ?? kind === 'sse'}
      pings={kind === 'websocket'}
      onping={(seconds) => editRealtime({ ping_interval_s: seconds })}
      onreconnect={(on) => editRealtime({ reconnect: on })}
    />
  {/if}
{/snippet}

<style>
  .realtime {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Kind pop-up, kind switch, pill, URL, Connect and summary on one line that wraps when the pane is narrow. */
  .url-row {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    align-items: center;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  .status {
    display: inline-flex;
    flex: none;
    font-size: var(--fs-note);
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
  .summary {
    flex: none;
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .conn-err {
    flex: none;
    margin: 0;
    padding: var(--s1) var(--s3);
    color: var(--err);
  }
  .config {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    max-block-size: 50%;
    padding-inline: var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  .toggle {
    display: flex;
  }
  .panel {
    overflow-y: auto;
    min-block-size: 0;
  }
  .pad {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    padding: calc(var(--s1) * 3.5);
  }
  .log {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
  }
</style>
