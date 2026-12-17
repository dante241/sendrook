<script lang="ts">
  import { untrack } from 'svelte';
  import type {
    AiAuthScheme,
    AiEndpoint_Serialize,
    AiGateway_Serialize,
    AiProvider,
    AiSettings_Serialize,
    Diagnostic_Serialize,
  } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import type { UserSettings } from '../../stores/settings';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Table from '../../ui/Table.svelte';
  import Tag from '../../ui/Tag.svelte';
  import TextField from '../../ui/TextField.svelte';
  import McpServerSettings from './McpServerSettings.svelte';

  // Settings › Assistant: the provider kind and only that kind's fields, its model list, Test Connection and
  // the stream idle timeout. Every settings change goes to `onchange`; the API key goes to the keychain
  // through `secret_set` and never into settings. `ai_models` and `ai_test_connection` run only when their
  // button is pressed. The header-name check here only warns early; the engine checks again. The MCP server
  // card closes the section and saves its own settings.
  let { settings, onchange }: { settings: UserSettings; onchange: (ai: AiSettings_Serialize) => void } = $props();

  const uid = $props.id();
  type Kind = AiProvider | 'off';
  const KINDS: Kind[] = ['off', 'gateway', 'anthropic', 'openai', 'ollama'];
  const SCHEMES: AiAuthScheme[] = ['bearer', 'x_api_key'];
  /** The base URL each kind uses when its field is empty (the gateway has none: its URL is required). */
  const DEFAULT_BASE: Record<AiProvider, string> = {
    gateway: '',
    anthropic: 'https://api.anthropic.com',
    openai: 'https://api.openai.com',
    ollama: 'http://127.0.0.1:11434',
  };
  const DEFAULT_IDLE = 60;
  const IDLE_MIN = 1;
  const IDLE_MAX = 3600;
  /** Header names a custom header may not take: credentials and the headers the wire sets itself. */
  const RESERVED_HEADERS = new Set([
    'authorization',
    'proxy-authorization',
    'cookie',
    'set-cookie',
    'x-api-key',
    'api-key',
    'x-amz-security-token',
    'anthropic-version',
    'content-type',
    'accept',
    'host',
    'content-length',
  ]);
  const TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;

  const ai = $derived<AiSettings_Serialize>(settings.ai ?? {});
  const provider = $derived<AiProvider | null>(ai.provider ?? null);
  const gateway = $derived<AiGateway_Serialize>({ base_url: '', auth_scheme: 'bearer', ...ai.gateway });
  const base = $derived(provider === null ? '' : provider === 'gateway' ? gateway.base_url : (ai[provider]?.base_url ?? ''));
  const models = $derived<string[]>(
    provider === null ? [] : provider === 'gateway' ? (gateway.models ?? []) : (ai[provider]?.models ?? []),
  );
  const idle = $derived(ai.stream_idle_timeout_sec ?? DEFAULT_IDLE);

  /** The fields edited here (the bindings' types also carry an index signature for unknown keys). */
  type AiPatch = {
    gateway?: AiGateway_Serialize;
    anthropic?: AiEndpoint_Serialize;
    openai?: AiEndpoint_Serialize;
    ollama?: AiEndpoint_Serialize;
    stream_idle_timeout_sec?: number;
  };
  type GatewayPatch = { base_url?: string; auth_scheme?: AiAuthScheme; custom_headers?: Record<string, string>; models?: string[] };

  function update(patch: AiPatch) {
    onchange({ ...ai, ...patch });
  }

  function setProvider(kind: Kind) {
    const { provider: _, ...rest } = ai;
    onchange(kind === 'off' ? rest : { ...rest, provider: kind });
  }

  function setGateway(patch: GatewayPatch) {
    update({ gateway: { ...gateway, ...patch } });
  }

  /** Writes a field of the chosen kind; an empty base URL of the other kinds means the kind's default. */
  function setKind(p: AiProvider, patch: { base_url?: string; models?: string[] }) {
    if (p === 'gateway') return setGateway(patch);
    const next: AiEndpoint_Serialize = { ...ai[p], ...patch };
    if (!next.base_url) delete next.base_url;
    update({ [p]: next });
  }

  // ---------------------------------------------------------------- API key

  /** What the keychain holds for the chosen kind; `no_workspace` = it cannot be saved without one. */
  let keyState = $state<'unknown' | 'saved' | 'missing' | 'no_workspace'>('unknown');
  let keyDraft = $state('');
  let keyAsk = 0;

  $effect(() => {
    const p = provider;
    untrack(() => void loadKeyState(p));
  });

  async function loadKeyState(p: AiProvider | null) {
    const ask = ++keyAsk;
    keyState = 'unknown';
    if (p === null || p === 'ollama') return;
    try {
      const saved = await ipc.call('ai_key_state', { provider: p });
      if (ask === keyAsk) keyState = saved ? 'saved' : 'missing';
    } catch (e) {
      if (ask !== keyAsk) return;
      const err = errorInfo(e);
      keyState = err.code === 'engine.no_workspace' ? 'no_workspace' : 'missing';
      if (keyState === 'missing') notify.error(err);
    }
  }

  async function writeKey(p: AiProvider, value: string) {
    try {
      await ipc.call('secret_set', { scope: { type: 'ai', provider: p }, key: 'api_key', value });
      if (p === provider) keyState = value === '' ? 'missing' : 'saved';
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Stores the typed key and clears the field; the value never reaches settings. */
  function saveKey() {
    const value = keyDraft;
    keyDraft = '';
    if (provider && value) void writeKey(provider, value);
  }

  // ---------------------------------------------------------------- custom headers

  /** The header table as edited; rows with an empty or refused name are not saved. */
  let headers = $state<{ name: string; value: string }[]>([]);

  function headerError(name: string): string | null {
    const n = name.trim();
    if (n === '' || (TOKEN.test(n) && !RESERVED_HEADERS.has(n.toLowerCase()))) return null;
    return tCode('ai.header_invalid', { name: n });
  }

  function headerMap(rows: { name: string; value: string }[]): Record<string, string> {
    const out: Record<string, string> = {};
    for (const r of rows) if (r.name.trim() !== '' && headerError(r.name) === null) out[r.name.trim()] = r.value;
    return out;
  }

  const sameHeaders = (a: Record<string, string>, b: Record<string, string>) => JSON.stringify(a) === JSON.stringify(b);

  // Takes the saved headers when they differ from what the table would save (another window changed them).
  $effect(() => {
    const saved = gateway.custom_headers ?? {};
    untrack(() => {
      if (!sameHeaders(headerMap(headers), saved)) headers = Object.entries(saved).map(([name, value]) => ({ name, value }));
    });
  });

  function saveHeaders() {
    const next = headerMap(headers);
    if (!sameHeaders(next, gateway.custom_headers ?? {})) setGateway({ custom_headers: next });
  }

  function removeHeader(index: number) {
    headers = headers.filter((_, i) => i !== index);
    saveHeaders();
  }

  // ---------------------------------------------------------------- models

  let newModel = $state('');
  /** The last `ai_models` answer for `provider`; reset when the kind changes. */
  let listed = $state<{ provider: AiProvider; discovered: string[]; warnings: Diagnostic_Serialize[] } | null>(null);
  let listing = $state(false);
  const suggestions = $derived(listed && listed.provider === provider ? listed.discovered.filter((m) => !models.includes(m)) : []);
  const warnings = $derived(listed && listed.provider === provider ? listed.warnings : []);

  function addModel(name: string) {
    const m = name.trim();
    if (provider && m !== '' && !models.includes(m)) setKind(provider, { models: [...models, m] });
  }

  function moveUp(index: number) {
    if (!provider || index === 0) return;
    const next = [...models];
    [next[index - 1], next[index]] = [next[index], next[index - 1]];
    setKind(provider, { models: next });
  }

  function removeModel(index: number) {
    if (provider) setKind(provider, { models: models.filter((_, i) => i !== index) });
  }

  async function fetchModels() {
    const p = provider;
    if (!p) return;
    listing = true;
    try {
      const answer = await ipc.call('ai_models', { provider: p });
      listed = { provider: p, discovered: answer.discovered, warnings: answer.warnings };
    } catch (e) {
      notify.error(errorInfo(e));
    } finally {
      listing = false;
    }
  }

  // ---------------------------------------------------------------- test connection

  let testing = $state(false);
  let tested = $state<{ provider: AiProvider; ok: boolean; text: string } | null>(null);

  async function testConnection() {
    const p = provider;
    if (!p) return;
    testing = true;
    try {
      const answer = await ipc.call('ai_test_connection', { provider: p });
      tested = { provider: p, ok: true, text: t('settings-assistant-test-ok', { model: answer.model }) };
    } catch (e) {
      const err = errorInfo(e);
      tested = { provider: p, ok: false, text: tCode(err.code, { message: err.message, ...err.detail }) };
    } finally {
      testing = false;
    }
  }

  // ---------------------------------------------------------------- idle timeout

  /** The refused idle value's sentence, shown under the field; nothing is saved. */
  let idleError = $state<string | null>(null);

  function setIdle(raw: string) {
    const value = raw.trim();
    const secs = Number(value);
    if (value === '' || !Number.isInteger(secs) || secs < IDLE_MIN || secs > IDLE_MAX) {
      idleError = tCode('ai.timeout_invalid', { secs: value });
      return;
    }
    idleError = null;
    if (secs !== idle) update({ stream_idle_timeout_sec: secs });
  }
</script>

<section class="assistant" data-testid="settings-assistant">
  <p class="cap privacy" data-testid="settings-assistant-privacy">{t('settings-assistant-privacy')}</p>

  <Card>
    <FormRow label={t('settings-assistant-provider')} id="{uid}-provider">
      <PopUp
        testid="settings-assistant-provider"
        value={provider ?? 'off'}
        options={KINDS.map((kind) => ({ value: kind, label: t(`settings-assistant-kind-${kind}`) }))}
        aria-labelledby="{uid}-provider"
        onchange={setProvider}
      />
    </FormRow>
  </Card>

  {#if provider}
    {@const missing = provider === 'gateway' && base.trim() === ''}
    {@const needsKey = provider !== 'ollama'}
    <div class="kind" data-testid="settings-assistant-kind" data-kind={provider}>
      <Card>
        <FormRow
          label={t('settings-assistant-base-url')}
          hint={provider === 'anthropic' || provider === 'openai' ? t('settings-assistant-base-url-hint') : undefined}
          id="{uid}-base"
          grow
        >
          <span class="stack">
            <TextField
              testid="settings-assistant-base"
              mono
              type="url"
              spellcheck="false"
              value={base}
              placeholder={DEFAULT_BASE[provider]}
              invalid={missing}
              aria-labelledby="{uid}-base"
              aria-errormessage={missing ? `${uid}-base-error` : undefined}
              onchange={(e) => setKind(provider, { base_url: e.currentTarget.value.trim() })}
            />
            {#if missing}
              <span class="help err" id="{uid}-base-error" data-testid="settings-assistant-base-error">
                {tCode('ai.endpoint_missing', { provider: t('settings-assistant-kind-gateway') })}
              </span>
            {/if}
          </span>
        </FormRow>
        {#if needsKey}
          <FormRow label={t('settings-assistant-key')} id="{uid}-key" grow>
            <span class="stack">
              <span class="line">
                <TextField
                  testid="settings-assistant-key"
                  type="password"
                  autocomplete="off"
                  spellcheck="false"
                  bind:value={keyDraft}
                  disabled={keyState === 'no_workspace'}
                  aria-labelledby="{uid}-key"
                  aria-describedby={keyState === 'no_workspace' ? `${uid}-key-hint` : undefined}
                  onchange={saveKey}
                />
                {#if keyState === 'saved'}
                  <Tag tone="ok" testid="settings-assistant-key-saved">{t('settings-assistant-key-saved')}</Tag>
                  <Button testid="settings-assistant-key-remove" onclick={() => void writeKey(provider, '')}>
                    {t('settings-assistant-key-remove')}
                  </Button>
                {/if}
              </span>
              {#if keyState === 'no_workspace'}
                <span class="help" id="{uid}-key-hint" data-testid="settings-assistant-key-hint">
                  {t('settings-assistant-key-needs-workspace')}
                </span>
              {/if}
            </span>
          </FormRow>
        {/if}
        {#if provider === 'gateway'}
          <FormRow label={t('settings-assistant-scheme')} id="{uid}-scheme">
            <PopUp
              testid="settings-assistant-scheme"
              value={gateway.auth_scheme}
              options={SCHEMES.map((scheme) => ({ value: scheme, label: t(`settings-assistant-scheme-${scheme.replaceAll('_', '-')}`) }))}
              aria-labelledby="{uid}-scheme"
              onchange={(auth_scheme) => setGateway({ auth_scheme })}
            />
          </FormRow>
        {/if}
      </Card>

      {#if provider === 'gateway'}
        <Card>
          <FormRow label={t('settings-assistant-headers')} hint={t('settings-assistant-headers-hint')} heading />
          <Table testid="settings-assistant-headers" aria-label={t('settings-assistant-headers')}>
            <thead>
              <tr>
                <th>{t('settings-assistant-header-name')}</th>
                <th>{t('settings-assistant-header-value')}</th>
                <th class="act"></th>
              </tr>
            </thead>
            <tbody>
              {#each headers as row, i (i)}
                {@const error = headerError(row.name)}
                <tr data-testid="settings-assistant-header">
                  <td>
                    <span class="stack">
                      <TextField
                        testid="settings-assistant-header-name"
                        mono
                        spellcheck="false"
                        bind:value={row.name}
                        invalid={error !== null}
                        aria-label={t('settings-assistant-header-name')}
                        aria-errormessage={error ? `${uid}-header-${i}` : undefined}
                        onchange={saveHeaders}
                      />
                      {#if error}
                        <span class="help err" id="{uid}-header-{i}" data-testid="settings-assistant-header-error">{error}</span>
                      {/if}
                    </span>
                  </td>
                  <td>
                    <TextField
                      testid="settings-assistant-header-value"
                      mono
                      spellcheck="false"
                      bind:value={row.value}
                      aria-label={t('settings-assistant-header-value')}
                      onchange={saveHeaders}
                    />
                  </td>
                  <td class="act">
                    <Button
                      variant="icon"
                      testid="settings-assistant-header-remove"
                      title={t('settings-assistant-header-remove')}
                      onclick={() => removeHeader(i)}
                    >
                      <Icon name="trash-2" size={14} />
                    </Button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </Table>
          <div class="bar bot">
            <Button size="sm" testid="settings-assistant-header-add" onclick={() => (headers = [...headers, { name: '', value: '' }])}>
              {t('settings-assistant-header-add')}
            </Button>
          </div>
        </Card>
      {/if}

      <Card>
        <FormRow label={t('settings-assistant-models')} hint={t('settings-assistant-models-hint')} heading>
          <Button testid="settings-assistant-models-refresh" disabled={listing} onclick={fetchModels}>
            {t('settings-assistant-models-refresh')}
          </Button>
        </FormRow>
        <ol class="models" data-testid="settings-assistant-models">
          {#each models as model, i (i)}
            <li class="model" data-testid="settings-assistant-model">
              <span class="mono name" title={model}>{model}</span>
              {#if i === 0}<Tag tone="accent" testid="settings-assistant-models-default">{t('settings-assistant-models-default')}</Tag>{/if}
              <span class="sp"></span>
              <Button
                variant="icon"
                testid="settings-assistant-model-up"
                title={t('settings-assistant-models-up')}
                disabled={i === 0}
                onclick={() => moveUp(i)}
              >
                <Icon name="chevron-up" size={14} />
              </Button>
              <Button variant="icon" testid="settings-assistant-model-remove" title={t('settings-assistant-models-remove')} onclick={() => removeModel(i)}>
                <Icon name="trash-2" size={14} />
              </Button>
            </li>
          {/each}
        </ol>
        <div class="adder">
          <TextField
            testid="settings-assistant-model-input"
            mono
            spellcheck="false"
            bind:value={newModel}
            placeholder={t('settings-assistant-model-placeholder')}
            aria-label={t('settings-assistant-model-placeholder')}
            onkeydown={(e) => {
              if (e.key !== 'Enter') return;
              addModel(newModel);
              newModel = '';
            }}
          />
          <Button
            testid="settings-assistant-model-add"
            onclick={() => {
              addModel(newModel);
              newModel = '';
            }}
          >
            {t('settings-assistant-models-add')}
          </Button>
        </div>
        {#if suggestions.length > 0}
          <div class="suggestions">
            {#each suggestions as model (model)}
              <Button size="sm" testid="settings-assistant-models-suggestion" onclick={() => addModel(model)}>
                <Icon name="plus" size={12} /><span class="mono">{model}</span>
              </Button>
            {/each}
          </div>
        {/if}
        {#each warnings as warning, i (i)}
          <p class="help warn" role="status" data-testid="settings-assistant-models-warning">
            <Icon name="triangle-alert" size={14} />{tCode(warning.code, warning.args)}
          </p>
        {/each}
      </Card>

      <Card>
        <FormRow label={t('settings-assistant-test')}>
          {#if tested && tested.provider === provider}
            <span class={['help', !tested.ok && 'err', 'result']} role="status" data-testid="settings-assistant-test-result">
              <Icon name={tested.ok ? 'check' : 'circle-alert'} size={14} />{tested.text}
            </span>
          {/if}
          <Button testid="settings-assistant-test" disabled={testing} onclick={testConnection}>{t('settings-assistant-test')}</Button>
        </FormRow>
      </Card>
    </div>
  {/if}

  <Card>
    <FormRow label={t('settings-assistant-idle')} id="{uid}-idle">
      <span class="stack end">
        <span class="line">
          <TextField
            testid="settings-assistant-idle"
            mono
            type="number"
            min={IDLE_MIN}
            max={IDLE_MAX}
            step="1"
            value={String(idle)}
            invalid={idleError !== null}
            aria-labelledby="{uid}-idle"
            aria-errormessage={idleError ? `${uid}-idle-error` : undefined}
            onchange={(e) => setIdle(e.currentTarget.value)}
          />
          <span class="cap">{t('settings-assistant-idle-unit')}</span>
        </span>
        {#if idleError}
          <span class="help err" id="{uid}-idle-error" data-testid="settings-assistant-idle-error">{idleError}</span>
        {/if}
      </span>
    </FormRow>
  </Card>

  <McpServerSettings />
</section>

<style>
  .assistant,
  .kind {
    display: flex;
    flex-direction: column;
    gap: var(--s4);
  }
  .privacy {
    margin: 0 var(--s1);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .stack.end {
    align-items: flex-end;
  }
  .line {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
  }
  .line > :global(:first-child) {
    flex: 1;
    min-inline-size: 0;
  }
  .act {
    inline-size: calc(var(--s1) * 8);
    text-align: end;
  }
  .models {
    list-style: none;
    margin: 0;
    padding: 0 var(--s3);
  }
  .model {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-block-size: var(--h-lg);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .name {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sp {
    flex: 1;
  }
  .adder,
  .suggestions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
    padding: var(--s2) var(--s3);
  }
  .adder > :global(:first-child) {
    flex: 1 1 calc(var(--s1) * 40);
    min-inline-size: 0;
  }
  .help {
    margin: 0;
  }
  .help.warn {
    display: flex;
    gap: var(--s1);
    align-items: center;
    padding: 0 var(--s3) var(--s2);
    color: var(--warn);
  }
  .result {
    display: inline-flex;
    gap: var(--s1);
    align-items: center;
    min-inline-size: 0;
  }
</style>
