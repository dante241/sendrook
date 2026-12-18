<script lang="ts">
  // One tool call of an agent round, as a line in the reply bubble: an icon for its state, the translated
  // summary (what it did, or why it did not) and, once the result is in, Details with the result exactly
  // as it went back to the model, as plain text.
  import { t, tCode } from '../../i18n';
  import { stepLine, type AgentStep, type StepState } from '../../stores/assistant';
  import Disclosure from '../../ui/Disclosure.svelte';
  import Icon from '../../ui/Icon.svelte';
  import type { IconName } from '../../ui/icons';

  let { step, steps }: { step: AgentStep; steps: readonly AgentStep[] } = $props();

  const ICON: Record<StepState, IconName> = {
    running: 'activity',
    waiting_allow: 'lock',
    ok: 'check',
    failed: 'circle-alert',
    denied: 'x',
    cancelled: 'minus',
  };

  const summary = $derived.by(() => {
    const line = stepLine(step, steps);
    return 'key' in line ? t(line.key, line.args) : tCode(line.code, line.args);
  });
</script>

<div class="step" data-testid="assistant-agent-step" data-tool={step.tool} data-state={step.state} data-code={step.code ?? ''}>
  <span class="line">
    <span class={['icon', step.state]}><Icon name={ICON[step.state]} size={12} /></span>
    <span class="summary">{summary}</span>
  </span>
  {#if step.detail !== null}
    <Disclosure plain summary={t('assistant-agent-details')}>
      <pre class="detail" data-testid="assistant-agent-step-detail" data-selectable>{step.detail}</pre>
    </Disclosure>
  {/if}
</div>

<style>
  .step {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    min-inline-size: 0;
    font-size: var(--fs-small);
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: var(--s15);
    min-inline-size: 0;
  }
  .icon {
    flex: none;
    display: inline-flex;
    align-self: center;
    color: var(--fg-2);
  }
  .icon.ok {
    color: var(--ok);
  }
  .icon.failed {
    color: var(--err);
  }
  .icon.waiting_allow {
    color: var(--warn);
  }
  .summary {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
  .detail {
    margin: 0;
    padding: var(--s2) calc(var(--s1) * 2.5);
    max-block-size: calc(var(--s1) * 50);
    overflow: auto;
    border-radius: var(--r-md);
    background: var(--fill-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
  }
</style>
