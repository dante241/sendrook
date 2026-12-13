<script lang="ts">
  // The detail card of one request of a run: name and iteration, the wire line, each failed test with
  // why it failed (translated from its reason, else its message), the console lines of its scripts,
  // Open Request (in the main window showing this workspace, else a new one) and Show Sent Request.
  import type { RunItem } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import RunSentSheet from './RunSentSheet.svelte';

  let { item, iteration }: { item: RunItem; iteration: number } = $props();

  let showSent = $state(false);

  const failed = $derived(item.tests.filter((x) => !x.passed));
  const outcome = $derived(
    item.error ? tCode(item.error.code, item.error.args) : [item.status ?? '', item.reason ?? ''].filter(Boolean).join(' '),
  );
  const logs = $derived(item.script_logs.map((l) => l.text).join('\n'));

  async function openRequest() {
    try {
      const shown = await ipc.call('window_reveal_request', { requestId: item.request_id });
      if (!shown) await ipc.call('window_open', { target: { type: 'request', request_id: item.request_id } });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<div class="box detail" data-testid="runner-detail">
  <div class="frow">
    <span class="l">
      <b class="h2">{t('runner-detail-title', { name: item.name, number: iteration + 1 })}</b>
      <small class="mono wire" data-selectable>{item.method} {item.url} → {outcome}</small>
    </span>
    <Button testid="runner-open-request" onclick={openRequest}>{t('runner-open-request')}</Button>
    <Button testid="runner-show-sent" disabled={!item.sent} onclick={() => (showSent = true)}>{t('runner-show-sent')}</Button>
  </div>
  {#each failed as test, i (i)}
    <div class="frow" data-testid="runner-detail-test">
      <span class="st err mid">{test.name}</span>
      <span class="mono why" data-selectable>{test.reason ? tCode(test.reason.code, test.reason.args) : (test.error ?? '')}</span>
    </div>
  {/each}
  {#if logs}
    <div class="frow">
      <span class="mono why logs" data-testid="runner-detail-console" data-selectable>{t('runner-detail-console')} {logs}</span>
    </div>
  {/if}
</div>

{#if showSent && item.sent}
  <RunSentSheet sent={item.sent} requestId={item.request_id} onclose={() => (showSent = false)} />
{/if}

<style>
  .detail {
    margin: calc(var(--s1) * 3.5);
  }
  .wire {
    overflow-wrap: anywhere;
  }
  .why {
    color: var(--fg-2);
    overflow-wrap: anywhere;
  }
  .logs {
    white-space: pre-wrap;
  }
</style>
