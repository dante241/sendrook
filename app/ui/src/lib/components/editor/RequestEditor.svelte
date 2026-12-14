<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte';
  import type {
    Auth,
    Auth_Deserialize,
    AutoHeader_Serialize,
    KeyValue_Deserialize,
    KeyValue_Serialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
    TemplateIssue,
    VariableContext,
  } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { HEADER_NAMES, headerHint, headerValues, matching } from '../../data/headers';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { responses } from '../../stores/responses';
  import { settings } from '../../stores/settings';
  import { tabs } from '../../stores/tabs';
  import { notify } from '../../stores/notify';
  import { findParent, workspace } from '../../stores/workspace';
  import AuthEditor from '../auth/AuthEditor.svelte';
  import InheritedAuth from '../auth/InheritedAuth.svelte';
  import BodyEditor from '../body/BodyEditor.svelte';
  import ItemConfigDialog from '../config/ItemConfigDialog.svelte';
  import DescriptionEditor from '../docs/DescriptionEditor.svelte';
  import ExampleList from '../examples/ExampleList.svelte';
  import KvTable from '../kv/KvTable.svelte';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Kbd from '../../ui/Kbd.svelte';
  import { METHODS, methodLook } from '../../ui/method';
  import PopUp from '../../ui/PopUp.svelte';
  import Table from '../../ui/Table.svelte';
  import TextField from '../../ui/TextField.svelte';
  import RequestSettings from '../request-settings/RequestSettings.svelte';
  import LeakFix from '../template/LeakFix.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import { LEAK_CODE } from '../../cm/variables';
  import { vars } from '../../stores/vars';
  import InheritedHeaders from './InheritedHeaders.svelte';
  import { holdEdits } from './pending';
  import RequestTabs from './RequestTabs.svelte';
  import SplitPane from '../layout/SplitPane.svelte';
  import { layout } from '../../stores/layout';
  import ScriptsPanel from '../scripts/ScriptsPanel.svelte';
  import {
    defaultTab,
    rememberScriptKind,
    rememberTab,
    rememberedScriptKind,
    rememberedTab,
    type RequestTab,
  } from './request-tabs';

  // Editor of request `id`. The engine owns the request: every change is one `request_edit` and the
  // returned draft (URL split into params and path params, curl parsed, …) is what is shown. Save
  // runs the `save` command (enabled once the tab has unsaved edits); Send runs `send`, and while
  // the request's tab is sending it reads Cancel and runs `cancel`. The button takes focus first so
  // the commands act on this pane. Opening a saved example from the Examples section is handed to
  // `onopenexample`. With a `response`, the request line spans the request sections and that
  // response in the request/response split (the window's orientation and ratio), as in the mockup.
  // `initial`: the draft already loaded for `id`, shown at once instead of asking the engine again.
  let {
    id,
    initial = null,
    onopenexample,
    response,
  }: {
    id: string;
    initial?: RequestDraft_Serialize | null;
    onopenexample?: (exampleId: string) => void;
    response?: Snippet;
  } = $props();

  /** Value of the method pop-up option that opens the field for any other method. */
  const CUSTOM = '__custom__';
  /** The disabled line between the methods and the request kinds, and the prefix of a kind's value. */
  const RULE = '__rule__';
  const KIND = 'kind:';
  const REQUEST_KINDS: readonly RequestKind[] = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];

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
  /** Plain-text secrets in header values, each warned about under the table with its quick fix. */
  const headerLeaks = $derived(
    (context?.issues ?? []).filter((i) => i.diagnostic.code === LEAK_CODE && i.field.type === 'header' && i.start < i.end),
  );
  /** The header leak whose quick fix is open (`leakId`). */
  let fixingLeak = $state<string | null>(null);
  const leakId = (i: TemplateIssue) => `${i.field.type === 'header' ? i.field.index : ''}:${i.start}`;
  let inherited = $state<{ reload: () => Promise<void> }>();
  /** Edits run one after another so drafts come back in the order they were made. */
  let queue: Promise<unknown> = Promise.resolve();

  const params = $derived(request?.params ?? []);
  const pathParams = $derived(request?.path_params ?? []);
  const headers = $derived(request?.headers ?? []);
  /** The request's auth; absent = inherit (the model's default). */
  const auth = $derived<Auth>(request?.auth ?? { type: 'inherit' });
  /** The folder or collection the Inherit switch of the auth tab refers to. */
  const authParent = $derived.by(() => {
    const node = findParent($workspace.tree, id);
    return node ? { kind: node.kind === 'Folder' ? ('folder' as const) : ('collection' as const), name: node.name } : null;
  });
  /** Folder or collection whose settings are open from the inherited-auth line. */
  let configuring = $state<string | null>(null);
  // The request's own headers decide which inherited ones are replaced or turned off: re-read them on change.
  const headersKey = $derived(JSON.stringify(headers));
  $effect(() => {
    void headersKey;
    untrack(() => void inherited?.reload());
  });
  const shownUrl = $derived(request ? composeUrl(request.url, params) : '');
  /** Label of the first binding of `command`; none when the user removed it. */
  function keys(command: 'send' | 'cancel' | 'save'): string | null {
    const b = effectiveBindings($settings?.shortcuts ?? {}).get(command)?.[0];
    return b ? bindingLabel(b) : null;
  }
  /** The open tab of this request (one per request) and what it shows. */
  const tabItem = $derived($tabs.items.find((t) => t.requestId === id));
  const dirty = $derived(tabItem?.dirty ?? false);
  const sending = $derived(tabItem !== undefined && $responses[tabItem.id]?.state === 'sending');
  const sendKeys = $derived(keys(sending ? 'cancel' : 'send'));
  const saveKeys = $derived(keys('save'));

  /** Runs `command` for this pane: the pressed button takes focus first (clicks do not focus
   *  buttons in WebKit), so the focused pane is this one. */
  function press(e: MouseEvent, command: 'save' | 'send' | 'cancel') {
    (e.currentTarget as HTMLElement).focus();
    void executeCommand(command);
  }

  const method = $derived(request?.method ?? '');
  const standard = $derived((METHODS as readonly string[]).includes(method));
  /** The pop-up shows Custom… while its field is opened for a standard method. */
  let customOpen = $state(false);
  /** Text of the custom method field; kept when the pop-up goes back to a standard method. */
  let customText = $state('');
  /** Last method sent as an edit, so Enter and the change event of one entry edit once. */
  let sentMethod = '';
  const methodOptions = $derived([
    // Each method in its colour, as on its badge.
    ...METHODS.map((m) => ({ value: m, label: m, class: methodLook(m).cls })),
    // A method outside the standard list is shown as a temporary option of its own.
    ...(method && !standard ? [{ value: method, label: method }] : []),
    { value: CUSTOM, label: t('editor-method-custom') },
    // After a rule, the request kinds: choosing one switches this request to that kind.
    { value: RULE, label: '', disabled: true },
    ...REQUEST_KINDS.map((k) => ({ value: `${KIND}${k}`, label: t(`request-kind-${k}`) })),
  ]);
  /** Bumped to redraw the pop-up on the method after a kind was picked from it. */
  let methodPicks = $state(0);
  const methodChoice = $derived(customOpen ? CUSTOM : method);
  /** The method's colour class, as on its badge. */
  const methodClass = $derived(methodLook(method).cls);
  const showCustom = $derived(customOpen || (method !== '' && !standard));
  let root = $state<HTMLElement>();

  /** Sub-tab shown for `id`: fixed when its draft first loads (remembered, else the default rule), so
   *  later edits such as clearing the body never move it; changed only by the user. */
  let selection = $state<{ id: string; tab: RequestTab } | null>(null);
  const tab = $derived<RequestTab>(selection?.id === id ? selection.tab : (rememberedTab(id) ?? 'params'));
  /** Body, Scripts and Docs carry a content dot when the request has a body / a script / a description. */
  const filled = $derived({
    body: (request?.body?.type ?? 'none') !== 'none',
    scripts: Boolean(request?.scripts?.pre_request || request?.scripts?.post_response),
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
    tabs.setMethod(id, draft.request.method);
    if (!(METHODS as readonly string[]).includes(draft.request.method)) customText = draft.request.method;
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
      notify.error(errorInfo(e));
    }
  }

  /** Shows the engine's draft (`prefetched`, else fetched now); resolves false when there is none. A request
   *  gone from the workspace (deleted on disk, its deletion taken) just closes its tab. A prefetched draft is
   *  shown at once, in the same update, so no empty editor is painted. */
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
      notify.error(errorInfo(e));
    });
    queue = next;
    return next;
  }

  function edit(change: RequestEdit_Deserialize): Promise<void> {
    return run(async () => apply(await ipc.call('request_edit', { id, edit: change })));
  }

  /** What a pasted cURL left as the body, in the words of the status message. */
  function bodyKind(r: Request_Serialize): string {
    const b = r.body;
    if (!b || b.type === 'none') return 'none';
    if (b.type === 'raw') return b.lang === 'json' ? 'json' : 'text';
    return b.type === 'form_urlencoded' ? 'form' : b.type;
  }

  /** Rows as the engine takes them back (every row says whether it is on). */
  const rowsIn = (rows: KeyValue_Serialize[] | undefined): KeyValue_Deserialize[] => (rows ?? []).map((r) => ({ ...r, enabled: r.enabled ?? true }));

  /**
   * Turns request `target` back into `before` (what it was before a pasted cURL replaced it): its
   * saved version when `revert`, else every field of the draft it had.
   */
  function restore(target: string, before: Request_Serialize, revert: boolean) {
    return run(async () => {
      let draft: RequestDraft_Serialize | null = null;
      if (revert) {
        draft = await ipc.call('request_discard', { id: target });
      } else {
        const changes = [
          { Method: before.method },
          { Url: before.url },
          { Params: rowsIn(before.params) },
          { PathParams: rowsIn(before.path_params) },
          { Headers: rowsIn(before.headers) },
          { DisabledAutoHeaders: before.disabled_auto_headers ?? [] },
          { Body: before.body ?? { type: 'none' } },
          { Auth: before.auth ?? { type: 'inherit' } },
          { Settings: before.settings ?? {} },
          { Description: before.description ?? '' },
        ] as RequestEdit_Deserialize[];
        for (const change of changes) draft = await ipc.call('request_edit', { id: target, edit: change });
      }
      // Another request may be on show by now: it reads this one again when it comes back.
      if (draft && target === id) {
        apply(draft);
        revision++;
      }
    });
  }

  function importCurl(text: string) {
    return run(async () => {
      const before = request;
      // A request only this session holds (reopened from history) has no saved version to go back to:
      // discarding would drop it, so its fields are put back like those of an edited draft.
      const revert = !dirty && !$tabs.items.some((t) => t.requestId === id && t.draft);
      const target = id;
      const [draft, warnings] = await ipc.call('request_import_curl', { id, text });
      apply(draft);
      revision++;
      const r = draft.request;
      notify.status(
        'notify-curl-imported',
        { method: r.method, headers: (r.headers ?? []).length, body: bodyKind(r) },
        { warnings, icon: 'check', tone: 'ok', undo: before ? () => restore(target, before, revert) : undefined },
      );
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

  function setMethod(next: string) {
    sentMethod = next;
    void edit({ Method: next }).then(() => (sentMethod = ''));
  }

  async function pickMethod(value: string) {
    if (value.startsWith(KIND)) {
      methodPicks++;
      await workspace.setRequestKind(id, value.slice(KIND.length) as RequestKind);
      return;
    }
    if (value === CUSTOM) {
      customOpen = true;
      await tick();
      root?.querySelector<HTMLInputElement>('[data-testid="method-custom"]')?.focus();
      return;
    }
    customOpen = false;
    if (request && value !== method) setMethod(value);
  }

  function commitCustom() {
    const next = customText.trim().toUpperCase();
    if (!request || !next) {
      customText = standard ? customText.trim() : method;
      return;
    }
    customText = next;
    customOpen = false;
    if (next !== method && next !== sentMethod) setMethod(next);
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

<div class="editor" data-testid="request-editor" bind:this={root}>
  <div class="url-row" data-testid="url-bar">
    <span class={['method', methodClass]}>
      {#key methodPicks}
        <PopUp
          testid="method-select"
          value={methodChoice}
          options={methodOptions}
          size="lg"
          disabled={!request}
          aria-label={t('editor-method')}
          onchange={(value) => void pickMethod(value)}
        />
      {/key}
    </span>
    {#if showCustom}
      <span class="custom">
        <TextField
          testid="method-custom"
          bind:value={customText}
          mono
          size="lg"
          aria-label={t('editor-method-custom-label')}
          placeholder={t('editor-method-custom-placeholder')}
          spellcheck="false"
          autocomplete="off"
          onchange={commitCustom}
          onkeydown={(e) => e.key === 'Enter' && commitCustom()}
        />
      </span>
    {/if}
    <span class="fld lg url-field">
      <input
        class="url"
        class:drawn={!!context}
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
      {#if context}<TemplateOverlay value={typedUrl ?? shownUrl} {context} field={{ type: 'url' }} draw />{/if}
    </span>
    <Button testid="save-button" size="lg" disabled={!request || !dirty} onclick={(e) => press(e, 'save')}>
      {t('editor-save')}{#if saveKeys}<Kbd>{saveKeys}</Kbd>{/if}
    </Button>
    <Button
      testid="send-button"
      variant="default"
      size="lg"
      disabled={!request}
      onclick={(e) => press(e, sending ? 'cancel' : 'send')}
    >
      {t(sending ? 'editor-cancel' : 'editor-send')}{#if sendKeys}<Kbd>{sendKeys}</Kbd>{/if}
    </Button>
  </div>

  {#if response}
    <SplitPane
      orientation={$layout.orientation}
      ratio={$layout.split_ratio ?? 0.5}
      oncommit={(ratio) => layout.setSizes({ split_ratio: ratio })}
    >
      {#snippet first()}{@render sections()}{/snippet}
      {#snippet second()}{@render response()}{/snippet}
    </SplitPane>
  {:else}
    {@render sections()}
  {/if}
  {#if configuring}
    <ItemConfigDialog id={configuring} onclose={() => (configuring = null)} />
  {/if}
</div>

{#snippet sections()}
  {#if request}
    <RequestTabs selected={tab} {filled} tabId={(key) => `req-tab-${key}-${id}`} panelId="req-panel-{id}" onselect={select} />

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
          addLabel={t('editor-params-add')}
          {context}
          templateField="param"
          onchange={(rows) => edit({ Params: rows })}
        />
        <section class="path" aria-labelledby="path-{id}">
          <h3 class="sec" id="path-{id}">{t('editor-path-params')}</h3>
          {#if pathParams.length > 0}
          <Table aria-labelledby="path-{id}">
            <thead>
              <tr>
                <th>{t('editor-kv-key')}</th>
                <th>{t('editor-kv-value')}</th>
                <th>{t('editor-kv-description')}</th>
              </tr>
            </thead>
            <tbody>
              {#each pathParams as p, index (p.key)}
                <tr data-testid="path-param-row" data-name={p.key} data-empty={!p.value || undefined}>
                  <td class="name">:{p.key}</td>
                  <td>
                    <input
                      value={p.value}
                      placeholder={t('editor-path-value')}
                      aria-label={t('editor-path-value-label', { name: p.key })}
                      spellcheck="false"
                      autocomplete="off"
                      onchange={(e) => setPathParam(index, 'value', e.currentTarget.value)}
                    />
                  </td>
                  <td>
                    <input
                      value={p.description ?? ''}
                      placeholder={t('editor-kv-description')}
                      aria-label={t('editor-kv-description')}
                      spellcheck="false"
                      autocomplete="off"
                      onchange={(e) => setPathParam(index, 'description', e.currentTarget.value)}
                    />
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
          {:else}
          {@const [before, after] = t('editor-path-params-none', { token: '\u0000' }).split('\u0000')}
          <p class="cap" data-testid="path-params-empty">{before}<span class="mono">{t('editor-path-params-example')}</span>{after}</p>
          {/if}
        </section>
      {:else if tab === 'auth'}
        <AuthEditor {auth} {context} parent={authParent} tokenOwner={id} onchange={(next) => edit({ Auth: next as Auth_Deserialize })} />
        {#if auth.type === 'inherit'}
          <InheritedAuth requestId={id} onopen={(owner) => (configuring = owner)} />
        {/if}
      {:else if tab === 'headers'}
        <KvTable
          rows={headers}
          label={t('editor-headers')}
          keyLabel={t('editor-header')}
          addLabel={t('editor-headers-add')}
          suggest={suggestHeader}
          suggestHint={(field, label) => (field === 'key' ? headerHint(label) : undefined)}
          {context}
          templateField="header"
          from={t('editor-from-request')}
          onchange={(rows) => edit({ Headers: rows })}
        >
          {#snippet beforeRows(describe)}
            <InheritedHeaders bind:this={inherited} requestId={id} {describe} onedit={(draft) => run(async () => apply(draft))} />
          {/snippet}
          {#snippet extraRows(describe)}
            {#if auto.length > 0}
              <tbody class="auto" id="auto-{id}" aria-label={t('editor-auto-headers')}>
                <tr class="auto-toggle-row">
                  <td colspan={describe ? 5 : 4}>
                    <button
                      type="button"
                      class="auto-toggle"
                      data-testid="auto-headers-toggle"
                      aria-expanded={autoOpen}
                      aria-controls="auto-{id}"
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
                      <td class="mono name" title={h.name}>{h.name}</td>
                      <td class="mono value" title={h.value ?? t('editor-auto-computed')}>
                        {h.value ?? t('editor-auto-computed')}{#if h.overridden}<span class="tag-note">{t('editor-auto-overridden-tag')}</span>{/if}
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
        {#each headerLeaks as issue (leakId(issue))}
          {@const key = issue.field.type === 'header' ? (request.headers?.[issue.field.index]?.key ?? '') : ''}
          <div class="leak-strip" data-testid="header-leak">
            <span class="leak-line">
              <Icon name="triangle-alert" size={15} />
              <span class="leak-text">{t('editor-header-leak', { name: key })}</span>
              {#if fixingLeak !== leakId(issue)}
                <Button testid="header-leak-move" onclick={() => (fixingLeak = leakId(issue))}>{t('editor-header-leak-move')}</Button>
              {/if}
            </span>
            {#if fixingLeak === leakId(issue) && context}
              <LeakFix requestId={context.request_id} {issue} onapplied={() => (fixingLeak = null)} />
            {/if}
          </div>
        {/each}
      {:else if tab === 'body'}
        {#key revision}<BodyEditor {id} onchange={(body) => request && (request = { ...request, body })} />{/key}
      {:else if tab === 'scripts'}
        {#key revision}<ScriptsPanel
            scripts={request.scripts ?? {}}
            bind:kind={() => rememberedScriptKind(id), (k) => k && rememberScriptKind(id, k)}
            onchange={(scripts) => edit({ Scripts: scripts })}
            assertions={{ rows: request.assertions ?? [], onchange: (rows) => edit({ Assertions: rows }) }}
          />{/key}
      {:else if tab === 'settings'}
        {#key revision}<RequestSettings {id} />{/key}
      {:else if tab === 'docs'}
        <DescriptionEditor value={request.description ?? ''} onchange={(v) => edit({ Description: v })} />
      {:else}
        <ExampleList requestId={id} onopen={(example) => onopenexample?.(example)} />
      {/if}
    </div>
  {/if}
{/snippet}

<style>
  /* A plain-text secret in a header, warned about under the table; its quick fix opens in place. */
  .leak-strip {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 2.5);
    margin: var(--s3);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-radius: var(--r-md);
    background: var(--warn-soft);
  }
  .leak-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
  }
  .leak-line > :global(svg) {
    flex: none;
    color: var(--warn);
  }
  .leak-text {
    flex: 1;
    min-inline-size: calc(var(--s8) * 6.25);
  }
  .editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Method pop-up, URL field, Save and Send on one line that wraps when the pane is narrow. */
  .url-row {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    align-items: center;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  /* One width for every method, so the URL field never moves when the method changes. */
  .method {
    display: flex;
    flex: none;
    inline-size: calc(var(--s1) * 23);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    font-weight: var(--fw-semibold);
  }
  /* The pop-up shows the method in its colour, in a rounded rectangle like the URL field. */
  .method > :global(*) {
    flex: 1;
    color: inherit;
    border-radius: var(--r-inset);
  }
  .custom {
    display: flex;
    flex: 0 1 calc(var(--s8) * 4);
    min-inline-size: 0;
  }
  .custom :global(input) {
    inline-size: 100%;
  }
  /* The field box hosts the URL input and its template overlay: the input fills the box with the
     inline padding (and transparent border) the overlay draws its tokens at. The leak quick fix
     opens below the field, so the box does not clip. */
  .url-field {
    position: relative;
    flex: 1 1 calc(var(--s8) * 11);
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
  /* The template overlay draws the URL; the input keeps its caret and selection. */
  .url.drawn {
    color: transparent;
    caret-color: var(--fg);
  }
  /* Send keeps one width whatever its label (Send, Cancel, a translation). */
  .url-row > :global([data-testid='send-button']) {
    min-inline-size: calc(var(--s1) * 24);
  }
  .panel {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
  }
  /* Params and Headers tables run from edge to edge of the pane, right under its tabs. */
  .panel[data-tab='params'],
  .panel[data-tab='headers'] {
    padding-block-end: var(--s6);
  }
  .panel[data-tab='docs'] {
    gap: var(--s4);
    padding: var(--s3) var(--s3) var(--s6);
  }
  .panel[data-tab='auth'] {
    gap: var(--s3);
    padding: calc(var(--s1) * 3.5);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  h3 {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  /* Path variables: their own group under the params, a line above, the same header as the key-value tables. */
  .path {
    gap: 0;
    margin-block-start: var(--s2);
    border-block-start: var(--hairline) solid var(--sep);
  }
  .path h3.sec {
    padding: calc(var(--s1) * 3) var(--s3) var(--s1);
    font-size: var(--fs-small);
  }
  .path th {
    font-weight: var(--fw-semibold);
    border-block-end-color: var(--sep-strong);
  }
  .path .cap {
    margin: 0;
    padding-inline: var(--s3);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .path .cap .mono {
    padding: 0 var(--s1);
    border-radius: var(--r-xs);
    background: var(--fill-2);
    color: var(--fg);
  }
  .tag-note {
    margin-inline-start: var(--s2);
    font-family: var(--font);
  }
  .name {
    font-family: var(--mono);
    color: var(--link);
  }
  td input {
    inline-size: 100%;
    min-inline-size: 0;
    padding: 0;
    border: none;
    background: transparent;
    font-family: var(--mono);
    font-size: inherit;
  }
  tr[data-empty] td:nth-child(2) input::placeholder {
    color: var(--err);
  }
  /* The automatic headers fold under one row of the headers table. */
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
  .auto-row .name {
    font-family: var(--mono);
    color: var(--fg-2);
  }
  .auto-row .name,
  .auto-row .value {
    overflow: hidden;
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
</style>
