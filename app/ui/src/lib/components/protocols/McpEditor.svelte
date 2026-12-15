<script lang="ts">
  // The request pane of an MCP request. The bar: the kind pop-up, the transport (stdio or Streamable HTTP)
  // with its command or URL (cut with `…`, the full text as its title), Connect or Restart and Disconnect, the status pill
  // and the Tools / Resources / Prompts switch with each count. Under it three columns: the entries of the
  // picked kind with a filter (folds into a button below 1285 px), the picked entry's form, its Call and
  // the Result, and the JSON-RPC log with its message count. A tool the server marks destructive asks
  // first. The engine owns the request: every change is one `request_edit`.
  import { untrack } from 'svelte';
  import type {
    McpCall_Deserialize,
    McpCallKind,
    McpCallResult,
    McpEntry,
    McpSpec_Deserialize,
    McpSpec_Serialize,
    McpTransport_Serialize,
    RequestDraft_Serialize,
    RequestEdit_Deserialize,
    RequestKind,
    Request_Serialize,
  } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { call, connect, disconnect, mcpSessions } from '../../stores/mcp';
  import { notify } from '../../stores/notify';
  import { tabs } from '../../stores/tabs';
  import { workspace } from '../../stores/workspace';
  import { sendWithTrust } from '../../trust';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import { jsonParts } from '../docs/docs-view';
  import { holdEdits } from '../editor/pending';
  import KindPicker from './KindPicker.svelte';
  import MessageLog from './MessageLog.svelte';
  import SchemaForm from './SchemaForm.svelte';
  import type { ProtocolEditorProps } from './index';

  let { id, tabId, initial = null }: ProtocolEditorProps = $props();

  type Transport = McpTransport_Serialize['type'];

  const TRANSPORTS = [
    { value: 'stdio', labelKey: 'mcp-transport-stdio' },
    { value: 'http', labelKey: 'mcp-transport-http' },
  ] as const;
  const CAP_KEY: Record<McpCallKind, string> = { tool: 'mcp-cap-tools', resource: 'mcp-cap-resources', prompt: 'mcp-cap-prompts' };
  const FILTER_KEY: Record<McpCallKind, string> = { tool: 'mcp-filter-tools', resource: 'mcp-filter-resources', prompt: 'mcp-filter-prompts' };
  const ACTION_KEY: Record<McpCallKind, string> = { tool: 'mcp-call-tool', resource: 'mcp-read-resource', prompt: 'mcp-get-prompt' };

  let request = $state<Request_Serialize | null>(null);
  let kind = $state<McpCallKind>('tool');
  let query = $state('');
  let picked = $state<string | null>(null);
  let result = $state<McpCallResult | null>(null);
  let confirming = $state(false);
  let listOpen = $state(false);
  let form = $state<SchemaForm>();
  let commandEl = $state<HTMLInputElement>();
  let urlEl = $state<HTMLInputElement>();
  /** The stdio transport last shown, so switching to HTTP and back keeps the command. */
  let lastStdio: McpTransport_Serialize | null = null;

  const tabItem = $derived($tabs.items.find((tab) => tab.requestId === id));
  const tab = $derived(tabId ?? tabItem?.id ?? '');
  const session = $derived($mcpSessions[tab]);
  const phase = $derived(session?.state ?? 'idle');
  const active = $derived(phase === 'connecting' || phase === 'ready');
  const spec = $derived<McpSpec_Serialize>((request?.mcp as McpSpec_Serialize | undefined) ?? { transport: { type: 'stdio', command: '' } });
  const transport = $derived(spec.transport);
  const command = $derived(transport.type === 'stdio' ? String(transport.command ?? '') : '');
  const lists = $derived(session?.lists ?? {});
  const capabilities = $derived(
    (['tool', 'resource', 'prompt'] as const).map((k) => ({ value: k, labelKey: CAP_KEY[k], count: lists[k]?.length })),
  );
  const entries = $derived<McpEntry[]>(lists[kind] ?? []);
  const shown = $derived.by(() => {
    const q = fold(query.trim());
    if (!q) return entries;
    return entries.filter((e) => [e.name, e.title, e.description, e.uri].some((s) => s && fold(s).includes(q)));
  });
  const selected = $derived(entries.find((e) => e.name === picked) ?? null);
  const saved = $derived(spec.call && spec.call.kind === kind && spec.call.name === callName(selected) ? (spec.call.arguments ?? null) : null);
  const rpcCount = $derived((session?.rows ?? []).filter((m) => m.kind === 'rpc').length);
  const resultLines = $derived(result ? result.result_json.split('\n') : []);

  /** Text for matching: no marks (`Tìm tệp` → `tim tep`), lower case. */
  function fold(s: string): string {
    return s.normalize('NFD').replace(/\p{M}/gu, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLocaleLowerCase();
  }

  /** The name a call goes by: a resource's URI, otherwise the entry's name. */
  function callName(e: McpEntry | null): string | null {
    if (!e) return null;
    return kind === 'resource' ? (e.uri ?? e.name) : e.name;
  }

  /** `loaded`: the answer of `request_get`, which only ever sets the dirty mark. */
  function apply(draft: RequestDraft_Serialize, loaded = false) {
    request = draft.request;
    if (draft.dirty || !loaded) tabs.markDirty(id, draft.dirty);
    if (draft.request.mcp?.transport.type === 'stdio') lastStdio = draft.request.mcp.transport;
    if (commandEl && document.activeElement !== commandEl) commandEl.value = command;
    if (urlEl && document.activeElement !== urlEl) urlEl.value = draft.request.url;
  }

  async function load(prefetched?: RequestDraft_Serialize | null): Promise<void> {
    const current = id;
    try {
      const draft = prefetched ?? (await ipc.call('request_get', { id: current }));
      if (current !== id) return;
      apply(draft, true);
      const call = draft.request.mcp?.call;
      if (call) {
        kind = call.kind;
        picked = call.kind === 'resource' ? null : call.name;
      }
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

  /** The MCP block with `change`, keeping the rest as the latest draft holds it (the edit replaces it whole). */
  function editMcp(change: Partial<McpSpec_Serialize>): Promise<void> {
    return edit(() => ({ Mcp: { ...spec, ...change } as McpSpec_Deserialize }));
  }

  function commitCommand() {
    const next = commandEl?.value.trim();
    if (request && transport.type === 'stdio' && next !== undefined && next !== command) void editMcp({ transport: { ...transport, command: next } });
  }
  function commitUrl() {
    const url = urlEl?.value.trim();
    if (request && url !== undefined && url !== request.url) void edit({ Url: url });
  }
  async function pickRequestKind(next: RequestKind) {
    commitCommand();
    commitUrl();
    await queue;
    await workspace.setRequestKind(id, next);
  }
  $effect(() =>
    holdEdits(() => {
      commitCommand();
      commitUrl();
      return queue.then(() => undefined);
    }),
  );

  function pickTransport(next: Transport) {
    if (next === transport.type) return;
    commitCommand();
    void editMcp({ transport: next === 'http' ? { type: 'http' } : (lastStdio ?? { type: 'stdio', command: '' }) });
  }

  function pickKind(next: McpCallKind) {
    kind = next;
    query = '';
    picked = null;
    result = null;
  }

  function pickEntry(e: McpEntry) {
    if (picked !== e.name) result = null;
    picked = e.name;
    listOpen = false;
  }

  async function start() {
    if (!tab || !request) return;
    commitCommand();
    commitUrl();
    await queue;
    try {
      await sendWithTrust(() => connect(tab, id), undefined, { denyCancels: true });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function stop() {
    try {
      await disconnect(tab);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function restart() {
    await stop();
    await start();
  }

  /** Calls the picked entry with the form's arguments; a destructive tool asks first (`confirmed` once it did). */
  async function run(confirmed = false) {
    const name = callName(selected);
    if (!selected || !name || !tab || phase !== 'ready') return;
    const args = kind === 'resource' ? undefined : form?.collect();
    if (args === null) return;
    if (selected.destructive && !confirmed) {
      confirming = true;
      return;
    }
    confirming = false;
    const prepared: McpCall_Deserialize = args === undefined ? { kind, name } : { kind, name, arguments: args };
    try {
      result = await call(tab, prepared);
      void editMcp({ call: prepared as McpSpec_Serialize['call'] });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<section class="mcp" data-testid="mcp-editor" data-request-id={id} aria-label={t('request-kind-mcp')}>
  <div class="bar-row">
    <KindPicker testid="mcp-kind" kind="mcp" disabled={!request} onkind={pickRequestKind} />
    <Segmented options={TRANSPORTS} value={transport.type} size="lg" label={t('mcp-transport')} testid="mcp-transport" onchange={pickTransport} />
    <span class="fld lg target">
      {#if transport.type === 'stdio'}
        <input
          bind:this={commandEl}
          data-testid="mcp-command"
          title={command}
          aria-label={t('mcp-transport-stdio')}
          placeholder={t('mcp-command-placeholder')}
          spellcheck="false"
          autocomplete="off"
          value={command}
          readonly={!request}
          onchange={commitCommand}
        />
      {:else}
        <input
          bind:this={urlEl}
          data-testid="mcp-url"
          title={request?.url ?? ''}
          aria-label={t('app-request-url')}
          placeholder={t('mcp-url-placeholder')}
          spellcheck="false"
          autocomplete="off"
          value={request?.url ?? ''}
          readonly={!request}
          onchange={commitUrl}
        />
      {/if}
    </span>
    {#if active}
      <Button testid="mcp-restart" size="lg" onclick={restart}>{t('mcp-restart')}</Button>
      <Button size="lg" onclick={stop}>{t('mcp-disconnect')}</Button>
    {:else}
      <Button testid="mcp-connect" variant="default" size="lg" disabled={!request || !tab} onclick={start}>{t('mcp-connect')}</Button>
    {/if}
    <span class="status" data-testid="mcp-status" aria-live="polite">
      {#if phase === 'ready'}
        <StatusPill tone="ok">{t('mcp-status-connected', { transport: t(`mcp-transport-${transport.type}`) })}</StatusPill>
      {:else if phase === 'connecting'}
        <StatusPill tone="warn">{t('mcp-status-connecting')}</StatusPill>
      {:else if phase === 'closed'}
        <span class="closed">{t('mcp-status-closed')}</span>
      {/if}
    </span>
    <span class="grow"></span>
    <Segmented options={capabilities} value={kind} label={t('mcp-capabilities')} testid="mcp-capability" onchange={pickKind} />
    <span class="list-toggle">
      <Button size="lg" aria-expanded={listOpen} onclick={() => (listOpen = !listOpen)}>{t(CAP_KEY[kind])}</Button>
    </span>
  </div>

  <div class="cols">
    <div class={['list', listOpen && 'open']}>
      <div class="filter">
        <SearchField bind:value={query} placeholderKey={FILTER_KEY[kind]} icon={false} testid="mcp-filter" />
      </div>
      {#if phase === 'ready'}
        <ul>
          {#each shown as e (e.name)}
            <li>
              <button
                type="button"
                class="entry"
                data-testid="mcp-entry"
                aria-current={e.name === picked ? 'true' : undefined}
                title={e.uri ?? e.name}
                onclick={() => pickEntry(e)}
              >
                <span class="name mono">{e.name}</span>{' '}
                {#if e.description ?? e.uri}<span class="desc">{e.description ?? e.uri}</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <Empty side>{t('mcp-empty-connect')}</Empty>
      {/if}
    </div>

    <div class="pane call">
      {#if selected}
        <header class="bar">
          <h3 class="mono" title={selected.name}>{selected.name}</h3>
          <Button testid="mcp-call" variant="default" disabled={phase !== 'ready'} onclick={() => run()}>{t(ACTION_KEY[kind])}</Button>
        </header>
        <div class="body">
          {#if kind !== 'resource'}
            {#key `${kind}:${selected.name}`}
              <SchemaForm bind:this={form} schema={selected.schema_json ?? null} initial={saved} />
            {/key}
          {/if}
          {#if result}
            <section class={['result', result.is_error && 'error']} data-testid="mcp-result" data-error={result.is_error ? 'true' : undefined}>
              <header class="result-head">
                <h3>{t('mcp-result')}</h3>
                {#if result.is_error}<StatusPill tone="err">{t('mcp-result-error')}</StatusPill>{/if}
              </header>
              <!-- One span per line: the line numbers are drawn by CSS and add no text. -->
              <pre class="code mono">{#each resultLines as line, i (i)}{#if i > 0}{'\n'}{/if}<span class="ln"
                    >{#each jsonParts(line) as part, j (j)}{#if part.cls}<span class={part.cls}>{part.text}</span
                        >{:else}{part.text}{/if}{/each}</span
                  >{/each}</pre>
            </section>
          {/if}
        </div>
      {:else}
        <Empty>{t('mcp-empty-entry')}</Empty>
      {/if}
    </div>

    <section class="pane log" data-testid="mcp-log" aria-label={t('mcp-log')}>
      <header class="bar">
        <h3>{t('mcp-log')}</h3>
        <span class="count" data-testid="mcp-log-count">{t('mcp-log-count', { count: rpcCount })}</span>
      </header>
      {#if tab}
        <MessageLog tabId={tab} variant="jsonrpc" rows={session?.rows ?? []} />
      {/if}
    </section>
  </div>

  {#if confirming && selected}
    <Alert
      titleKey="mcp-confirm-title"
      title={t('mcp-confirm-title', { tool: selected.name })}
      message={t('mcp-confirm-body')}
      testid="mcp-confirm"
      onclose={() => (confirming = false)}
      actions={[
        { labelKey: 'mcp-confirm-run', variant: 'danger', run: () => void run(true) },
        { labelKey: 'app-confirm-cancel', variant: 'normal', cancel: true, run: () => (confirming = false) },
      ]}
    />
  {/if}
</section>

<style>
  .mcp {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  /* Request kind, transport, command or URL, the session buttons, the status and the kinds on one line that wraps. */
  .bar-row {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    align-items: center;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .target {
    flex: 1 1 calc(var(--s8) * 6);
    min-inline-size: 0;
    padding: 0;
    font-family: var(--mono);
    font-size: var(--fs-url);
  }
  /* A long command or URL ends in `…`; its title holds it whole. */
  .target input {
    align-self: stretch;
    flex: 1;
    min-inline-size: 0;
    padding-inline: var(--s2);
    border: var(--hairline) solid transparent;
    font: inherit;
    text-overflow: ellipsis;
  }
  .status {
    display: inline-flex;
    align-items: center;
    font-size: var(--fs-note);
  }
  .closed {
    color: var(--fg-2);
  }
  .grow {
    flex: 1 0 0;
  }
  .list-toggle {
    display: none;
  }
  .cols {
    position: relative;
    display: flex;
    flex: 1;
    min-block-size: 0;
  }
  .list {
    display: flex;
    flex: 0 0 calc(var(--s5) * 12.5);
    flex-direction: column;
    min-inline-size: 0;
    overflow-y: auto;
    border-inline-end: var(--hairline) solid var(--sep);
    background: var(--bg-2);
  }
  /* The artboard's 36 px filter bar, then its list padding. */
  .filter {
    display: grid;
    padding: calc(var(--s1) * 0.75) var(--s3);
  }
  ul {
    margin: 0;
    padding: calc(var(--s1) * 1.5) var(--s2) var(--s2);
    list-style: none;
  }
  .entry {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    inline-size: 100%;
    min-inline-size: 0;
    padding: var(--s1) calc(var(--s1) * 2.5);
    border: 0;
    border-radius: var(--r-row);
    background: none;
    color: var(--fg);
    font: inherit;
    text-align: start;
  }
  .entry .name,
  .entry .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .desc {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  /* The picked entry: the selection tint, its text in the selected colour, and the mark. */
  .entry[aria-current='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
    color: var(--sel-fg);
  }
  .entry[aria-current='true'] .desc {
    color: var(--sel-fg);
  }
  .pane {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-inline-size: 0;
  }
  .call {
    border-inline-end: var(--hairline) solid var(--sep);
  }
  .bar {
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    overflow: hidden;
    font-size: var(--fs-note);
    font-weight: var(--fw-bold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--s3);
    min-block-size: 0;
    padding: var(--s3);
    overflow: auto;
  }
  .body > :global(*) {
    flex: none;
  }
  .result {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .result-head {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
  .code {
    margin: 0;
    padding: var(--s2) var(--s3) var(--s2) 0;
    border-radius: var(--r-md);
    background: var(--bg-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    counter-reset: line;
  }
  /* An error result keeps the server's text as is, marked by a bar in the error colour. */
  .result.error .code {
    box-shadow: inset var(--s05) 0 0 var(--err);
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  /* The kit's line-number column (`.cl .no`). */
  .ln::before {
    display: inline-block;
    inline-size: calc(var(--s1) * 10);
    padding-inline-end: calc(var(--s1) * 3.5);
    box-sizing: border-box;
    color: var(--fg-3);
    text-align: end;
    counter-increment: line;
    content: counter(line);
  }
  .log {
    flex: 0 1 calc(var(--s1) * 110.75);
  }
  .log > :global(:last-child) {
    flex: 1;
    min-block-size: 0;
  }
  /* Below 1285 px the entry list folds into a button that lays it over the panes. */
  @media (max-width: 1284px) {
    .list-toggle {
      display: inline-flex;
    }
    .list {
      display: none;
    }
    .list.open {
      position: absolute;
      inset-block: 0;
      inset-inline-start: 0;
      z-index: 2;
      display: flex;
      inline-size: min(calc(var(--s5) * 12), 80%);
      box-shadow: var(--sh-1);
    }
  }
</style>
