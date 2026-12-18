<script lang="ts">
  import { untrack } from 'svelte';
  import type { AiPreview, AiProvider, AiResult_Serialize, AiSettings_Serialize, ErrorInfo, Id } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import {
    agentMode,
    cancelReview,
    continueAgent,
    conversation,
    exchange,
    explainTarget,
    newConversation,
    review,
    send,
    stop,
    stopStream,
    type ExplainTarget,
  } from '../../stores/assistant';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import Button from '../../ui/Button.svelte';
  import Check from '../../ui/Check.svelte';
  import Disclosure from '../../ui/Disclosure.svelte';
  import Empty from '../../ui/Empty.svelte';
  import FloatPanel from '../../ui/FloatPanel.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import TextField from '../../ui/TextField.svelte';
  import ToggleChip from '../../ui/ToggleChip.svelte';
  import AgentReview from './AgentReview.svelte';
  import AgentStep from './AgentStep.svelte';
  import ArtifactCard from './ArtifactCard.svelte';
  import McpServerCard from './McpServerCard.svelte';

  // The Assistant: the provider pop-up (Off plus the configured kinds), then either a set-up prompt (off,
  // or a kind without its key) or the exchange and the composer. Review and Send asks the engine what would
  // be sent and shows exactly that; only Send sends it. Everything shown (the masked context, headers, the
  // reply and its artifacts) is the engine's: the panel builds, masks and parses nothing. With Agent on, the
  // panel shows the conversation instead: each round's reply with its tool steps and the preview it sent,
  // and the next round waiting for Continue. Closing the panel unmounts it, which stops a reply still
  // streaming; a round waiting for Continue stays.
  let {
    subject,
  }: {
    /** The request the question is about (the focused tab's) and the snapshot of its response; `null`
     *  without one. */
    subject: () => { requestId: Id; snapshotId: Id | null } | null;
  } = $props();

  type Choice = AiProvider | 'off';
  const KINDS = ['anthropic', 'openai', 'ollama'] as const;

  const ai = $derived($settings?.ai);
  const provider = $derived<AiProvider | null>(ai?.provider ?? null);

  function hostOf(url: string): string {
    try {
      return new URL(url).host;
    } catch {
      return url;
    }
  }

  /** Off plus each kind that is set up (a gateway with a base URL, the others with a model) or chosen. */
  const options = $derived.by(() => {
    const out: { value: Choice; label: string }[] = [];
    const base = ai?.gateway?.base_url?.trim() ?? '';
    if (base || provider === 'gateway') out.push({ value: 'gateway', label: t('assistant-provider-gateway', { host: hostOf(base) }) });
    for (const kind of KINDS) {
      if ((ai?.[kind]?.models?.length ?? 0) > 0 || provider === kind) out.push({ value: kind, label: t(`assistant-provider-${kind}`) });
    }
    out.push({ value: 'off', label: t('assistant-provider-off') });
    return out;
  });

  function choose(value: Choice) {
    void settings.update((s) => {
      const { provider: _, ...rest }: AiSettings_Serialize = s.ai ?? {};
      return { ...s, ai: value === 'off' ? rest : { ...rest, provider: value } };
    });
  }

  const nameOf = (p: AiProvider) => t(`assistant-name-${p}`);
  /** Only Ollama runs without an API key. */
  const needsKey = (p: AiProvider) => p !== 'ollama';

  /** Whether the chosen kind's key is saved; `null` while asking. */
  let keySaved = $state<boolean | null>(null);

  async function checkKey(p: AiProvider) {
    try {
      const saved = await ipc.call('ai_key_state', { provider: p });
      if (provider === p) keySaved = saved;
    } catch (e) {
      if (provider === p) keySaved = false;
      notify.error(errorInfo(e));
    }
  }

  $effect(() => {
    const p = provider;
    untrack(() => {
      keySaved = p && needsKey(p) ? null : true;
      if (p && needsKey(p)) void checkKey(p);
    });
  });

  const ready = $derived(provider !== null && keySaved === true);

  async function setUp() {
    try {
      await ipc.call('window_open_settings', { section: 'assistant' });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  let question = $state('');
  let includeBody = $state(false);
  /** The Explain request the question is about; Review then asks with the error included. */
  let explaining = $state<ExplainTarget | null>(null);

  $effect(() => {
    const target = $explainTarget;
    if (!target) return;
    untrack(() => {
      explaining = target;
      question = t('assistant-explain-question');
      explainTarget.set(null);
    });
  });

  const ex = $derived($exchange);
  const agentOn = $derived($agentMode);
  const conv = $derived($conversation);
  const phase = $derived(agentOn ? conv.phase : (ex?.phase ?? null));
  /** Agent cannot be switched while a reply streams or a round waits for Continue. */
  const agentLocked = $derived(conv.phase === 'streaming' || conv.phase === 'awaiting_continue' || ex?.phase === 'streaming');
  /** Every step of the conversation: a send names the request a `get_request` of any round read. */
  const allSteps = $derived(conv.turns.flatMap((turn) => turn.steps));

  function ask() {
    const text = question.trim();
    if (!text || phase === 'preparing' || phase === 'streaming') return;
    const about = explaining ?? subject();
    void review({
      request_id: about?.requestId ?? null,
      snapshot_id: about?.snapshotId ?? null,
      include_body: includeBody,
      include_error: explaining !== null,
      question: text,
      locale: currentLang(),
    });
  }

  function sendIt() {
    question = '';
    explaining = null;
    void send();
  }

  // Each preview opens with its request details and JSON folded; the JSON shows per preview.
  let jsonShown = $state<Record<string, boolean>>({});

  // Closing the panel stops the reply in flight; the text received so far and a waiting round stay.
  $effect(() => () => void stopStream());
</script>

<!-- A key saved in the Settings window meanwhile shows once this window is back in front. -->
<svelte:window
  onfocus={() => {
    if (provider && needsKey(provider)) void checkKey(provider);
  }}
/>

<FloatPanel label={t('assistant-title')} testid="assistant-panel">
  {#snippet header()}
    <b class="panel-name" title={t('assistant-title')}>{t('assistant-title')}</b>
    <span class="sp"></span>
    {#if agentOn}
      <span class="new">
        <Button variant="icon" size="sm" testid="assistant-agent-new" title={t('assistant-agent-new')} onclick={() => void newConversation()}
          ><Icon name="plus" size={12} /><span class="visually-hidden">{t('assistant-agent-new')}</span></Button
        >
      </span>
    {/if}
    <ToggleChip
      testid="assistant-agent"
      pressed={agentOn}
      disabled={agentLocked}
      title={t('assistant-agent-toggle-tooltip')}
      onclick={() => agentMode.update((on) => !on)}>{t('assistant-agent-toggle')}</ToggleChip
    >
    <span class="provider">
      <PopUp
        testid="assistant-provider"
        aria-label={t('assistant-provider-label')}
        value={provider ?? 'off'}
        {options}
        onchange={choose}
      />
    </span>
  {/snippet}

  {#if provider === null}
    <Empty data-testid="assistant-off">
      <b>{t('assistant-off-title')}</b>
      <span>{t('assistant-off-body')}</span>
      {#snippet action()}
        <Button testid="assistant-setup" onclick={() => void setUp()}>{t('assistant-setup')}</Button>
      {/snippet}
    </Empty>
  {:else if keySaved === false}
    <Empty data-testid="assistant-no-key">
      <b>{t('assistant-no-key-title', { provider: nameOf(provider) })}</b>
      {#snippet action()}
        <Button testid="assistant-setup" onclick={() => void setUp()}>{t('assistant-setup')}</Button>
      {/snippet}
    </Empty>
  {:else if ready && agentOn}
    {#each conv.turns as turn, i (turn.streamId)}
      {#if turn.question !== null}
        <div class="bubble user" data-testid="assistant-bubble-user">{turn.question}</div>
      {/if}
      <div
        class="bubble reply"
        data-testid="assistant-bubble-reply"
        aria-live="polite"
        aria-busy={i === conv.turns.length - 1 && conv.phase === 'streaming'}
      >
        {@render replyContent(turn.result, turn.reply, null)}
        {#each turn.steps as step (step.callId)}
          <AgentStep {step} steps={allSteps} />
        {/each}
      </div>
      {@render warnings(turn.result)}
      {@render previewBlock(turn.sentPreview, true)}
    {/each}
    {@render failure(conv.error)}
    {#if conv.pending && conv.phase === 'review'}
      {@render previewBlock(conv.pending, false)}
    {:else if conv.pending && conv.phase === 'awaiting_continue'}
      {@const next = conv.pending}
      <AgentReview preview={next} provider={nameOf(next.provider)} oncontinue={() => void continueAgent()} onstop={() => void stop()}>
        {#snippet details()}
          {@render requestDetails(next)}
        {/snippet}
      </AgentReview>
    {/if}
  {:else if ready && ex}
    {@const sent = ex.streamId !== null}
    {#if sent}
      <div class="bubble user" data-testid="assistant-bubble-user">{ex.ask.question}</div>
      <div class="bubble reply" data-testid="assistant-bubble-reply" aria-live="polite" aria-busy={phase === 'streaming'}>
        {@render replyContent(ex.result, ex.reply, ex.ask.request_id ?? null)}
      </div>
    {/if}
    {@render warnings(ex.result)}
    {@render failure(ex.error)}
    {#if ex.preview}
      {@render previewBlock(ex.preview, sent)}
    {/if}
  {/if}

  {#snippet footer()}
    {#if ready}
      <span class="question">
        <TextField
          multiline
          rows={2}
          testid="assistant-question"
          bind:value={question}
          placeholder={t('assistant-question-placeholder')}
          aria-label={t('assistant-question-label')}
        />
      </span>
      <div class="send-row">
        <Check testid="assistant-include-body" bind:checked={includeBody}>{t('assistant-include-body')}</Check>
        <span class="sp"></span>
        {#if phase === 'review'}
          <Button testid="assistant-cancel" onclick={cancelReview}>{t('assistant-cancel')}</Button>
          <Button variant="default" testid="assistant-send" onclick={sendIt}>{t('assistant-send')}</Button>
        {:else if phase === 'streaming'}
          <Button testid="assistant-stop" onclick={() => void stop()}>{t('assistant-stop')}</Button>
        {:else}
          <Button
            variant="default"
            testid="assistant-review"
            disabled={question.trim() === '' || phase === 'preparing' || phase === 'awaiting_continue'}
            onclick={ask}
            >{t('assistant-review')}</Button
          >
        {/if}
      </div>
    {/if}
  {/snippet}

  {#snippet extra()}
    <div class="assistant-footer" data-testid="assistant-footer"><McpServerCard /></div>
  {/snippet}
</FloatPanel>

{#snippet replyContent(result: AiResult_Serialize | null, reply: string, requestId: Id | null)}
  {#if result && result.segments.length > 0}
    {#each result.segments as segment, i (i)}
      {#if segment.type === 'text'}
        <p class="text">{segment.text}</p>
      {:else if segment.type === 'code'}
        <pre class="code block" data-selectable>{segment.text}</pre>
      {:else}
        <ArtifactCard artifact={segment} {requestId} />
      {/if}
    {/each}
  {:else if result}
    <p class="text">{result.text}</p>
  {:else if reply}
    <p class="text">{reply}</p>
  {/if}
{/snippet}

{#snippet warnings(result: AiResult_Serialize | null)}
  {#each result?.warnings ?? [] as warning, i (i)}
    <p class="warning" role="status" data-testid="assistant-warning" data-code={warning.code}>{tCode(warning.code, warning.args)}</p>
  {/each}
{/snippet}

{#snippet failure(error: ErrorInfo | null)}
  {#if error}
    <p class="error" role="alert" data-testid="assistant-error" data-code={error.code}>
      {tCode(error.code, { message: error.message, ...error.detail })}
    </p>
  {/if}
{/snippet}

<!-- A question's preview opens with its context; a sent round's preview of a conversation stays folded. -->
{#snippet previewBlock(preview: AiPreview, sent: boolean)}
  {#key preview.preview_id}
    <Disclosure
      testid="assistant-preview"
      summary={t(sent ? 'assistant-preview-after' : 'assistant-preview-before', { provider: nameOf(preview.provider) })}
      open={!agentOn || !sent}
    >
      <div>
        <pre class="code context" data-testid="assistant-preview-context" data-selectable>{preview.context_text}</pre>
        <!-- The caption runs inline in a body-text line, so its lines keep the body's spacing. -->
        <div>
          <span
            class="cap"
            data-testid="assistant-preview-caption"
            data-count={preview.masked_count}
            title={t('assistant-preview-masked', { count: preview.masked_count })}>{t('assistant-preview-caption')}</span
          >
        </div>
      </div>
      {@render requestDetails(preview)}
    </Disclosure>
  {/key}
{/snippet}

{#snippet requestDetails(preview: AiPreview)}
  {@const shown = jsonShown[preview.preview_id] ?? false}
  <Disclosure plain testid="assistant-preview-details" summary={t('assistant-preview-details')}>
    <dl class="details">
      <dt>{t('assistant-preview-endpoint')}</dt>
      <dd class="mono" data-testid="assistant-preview-endpoint" data-selectable>{preview.endpoint}</dd>
      <dt>{t('assistant-preview-model')}</dt>
      <dd class="mono" data-testid="assistant-preview-model" data-selectable>{preview.model}</dd>
      <dt>{t('assistant-preview-headers')}</dt>
      <dd>
        <ul class="mono headers" data-testid="assistant-preview-headers" data-selectable>
          {#each preview.headers as [name, value], i (i)}
            <li data-testid="assistant-preview-header">{name}: {value}</li>
          {/each}
        </ul>
      </dd>
    </dl>
    <span class="json-toggle">
      <Button
        variant="link"
        testid="assistant-preview-json-toggle"
        aria-expanded={shown}
        onclick={() => (jsonShown[preview.preview_id] = !shown)}>{t('assistant-preview-show-json')}</Button
      >
    </span>
    {#if shown}
      <pre class="code context" data-testid="assistant-preview-json" data-selectable>{preview.body_text}</pre>
    {/if}
  </Disclosure>
{/snippet}

<style>
  /* The title gives way first when the header is tight; its tooltip keeps the whole name. */
  .panel-name {
    flex: 0 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* New conversation (an icon button, its label in the tooltip) and the Agent toggle keep their size. */
  .new,
  .panel-name ~ :global(.chip) {
    flex: none;
  }
  .new {
    display: flex;
  }
  .assistant-footer {
    flex: none;
    padding: 0 var(--s3) var(--s3);
  }
  /* The pop-up fills this box: at least the artboard's width, shrinking its label when the header is tight. */
  .provider {
    min-inline-size: calc(var(--s1) * 37.5);
    flex: 0 1 auto;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  .question {
    display: flex;
    flex-direction: column;
  }
  .question :global(textarea) {
    min-block-size: calc(var(--s8) * 2);
    line-height: var(--lh-chat);
  }
  .text {
    margin: 0;
    white-space: pre-wrap;
  }
  .block,
  .context {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
  }
  .block {
    padding: var(--s2) calc(var(--s1) * 2.5);
    border-radius: var(--r-md);
    background: var(--fill-2);
  }
  .error {
    margin: 0;
    color: var(--err);
  }
  .warning {
    margin: 0;
    color: var(--warn);
  }
  .details {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s05) var(--s2);
    margin: 0;
    font-size: var(--fs-small);
  }
  .details dt {
    color: var(--fg-2);
  }
  .details dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .headers {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .json-toggle {
    align-self: flex-start;
  }
  .send-row {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
</style>
