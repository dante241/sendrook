<script lang="ts">
  import type { ResponseView_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDay, formatDuration } from '../../i18n/format';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import FormRow from '../../ui/FormRow.svelte';

  // Where the time of `response` went, as a waterfall of its phases, then the connection details: the
  // TLS session and server certificate of the last hop, and the redirect chain that led to it.
  let { response }: { response: ResponseView_Serialize } = $props();

  const PHASES = ['dns', 'connect', 'tls', 'ttfb', 'download'] as const;

  const leaf = $derived(response.tls?.peer_certs[0]);

  // Bars are shares of the total; phases summing past `total` scale by their sum so bars never overflow
  // and an all-zero timing draws zero-width bars instead of NaN.
  const bars = $derived.by(() => {
    const timing = response.timing;
    if (!timing) return [];
    const span = Math.max(timing.total, PHASES.reduce((acc, p) => acc + timing[p], 0));
    let start = 0;
    return PHASES.map((phase) => {
      const share = span > 0 ? (timing[phase] / span) * 100 : 0;
      const bar = { phase, start, share, us: timing[phase] };
      start += share;
      return bar;
    });
  });

  const ms = (us: number) => formatDuration(us / 1000);
</script>

<div class="timeline" data-testid="timeline-panel">
  {#if response.timing}
    <ul class="waterfall" aria-label={t('sent-timing')}>
      {#each bars as bar (bar.phase)}
        <li>
          <span class="cap">{t(`sent-phase-${bar.phase}`)}</span>
          <span class="track">
            <span
              class="wf-bar"
              data-testid="waterfall-bar"
              data-phase={bar.phase}
              style="margin-inline-start: {bar.start}%; inline-size: {bar.share}%"
            ></span>
          </span>
          <span class="mono ms">{ms(bar.us)}</span>
        </li>
      {/each}
      <li class="total">
        <b>{t('sent-phase-total')}</b>
        <span></span>
        <b class="mono ms">{ms(response.timing.total)}</b>
      </li>
    </ul>
  {/if}

  {#if response.tls || response.redirects.length > 0}
    <Card testid="timeline-details" data-selectable>
      {#if response.tls}
        <FormRow label={t('sent-tls')} testid="tls-section">
          <span class="mono"
            ><span data-testid="tls-version">{response.tls.version}</span> · <span data-testid="tls-cipher">{response.tls.cipher}</span></span
          >
        </FormRow>
        {#if leaf}
          <FormRow label={t('sent-certificate')}>
            <span class="mono" data-testid="cert-subject">{leaf.subject}</span>
          </FormRow>
          <FormRow label={t('sent-issuer-expires')}>
            <span class="mono"
              ><span data-testid="cert-issuer">{leaf.issuer}</span> · <span data-testid="cert-not-after">{formatDay(leaf.not_after)}</span
              ></span
            >
          </FormRow>
        {/if}
      {/if}
      {#if response.redirects.length > 0}
        <FormRow label={t('sent-redirects')}>
          <ol class="hops mono">
            {#each response.redirects as hop, i (i)}
              <li data-testid="redirect-row"><span class="status">{hop.status}</span> {hop.url}</li>
            {/each}
            <li class="final">{response.url}</li>
          </ol>
        </FormRow>
      {/if}
      <FormRow label={t('sent-connection')}>
        <span class="cap" data-testid="connection-version">{response.version}</span>
      </FormRow>
    </Card>
  {/if}

  {#if !response.timing && !response.tls && response.redirects.length === 0}
    <Empty>{t('sent-timeline-empty')}</Empty>
  {/if}
</div>

<style>
  .timeline {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
    padding: calc(var(--s1) * 3.5);
  }
  .waterfall {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: calc(var(--s8) * 3) minmax(0, 1fr) calc(var(--s8) * 1.875);
    gap: calc(var(--s1) * 2.5);
    font-size: var(--fs-mono);
    align-items: center;
  }
  .waterfall li {
    display: contents;
  }
  .track {
    display: flex;
    block-size: var(--s2);
    background: var(--fill-2);
    border-radius: var(--r-xs);
  }
  .wf-bar {
    border-radius: var(--r-xs);
  }
  .wf-bar[data-phase='dns'] {
    background: var(--fg-3);
  }
  .wf-bar[data-phase='connect'] {
    background: var(--m-put);
  }
  .wf-bar[data-phase='tls'] {
    background: var(--m-patch);
  }
  .wf-bar[data-phase='ttfb'] {
    background: var(--accent);
  }
  .wf-bar[data-phase='download'] {
    background: var(--ok);
  }
  .ms {
    font-variant-numeric: tabular-nums;
    text-align: end;
  }
  .total b {
    font-weight: var(--fw-semibold);
  }
  /* The redirect chain reads as one line of hops. */
  .hops {
    display: flex;
    flex-wrap: wrap;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
    font-size: var(--fs-detail);
  }
  .hops li + li::before {
    white-space: pre;
  }
  .hops li + li::before {
    content: ' → ';
    color: var(--fg-2);
  }
  .status {
    color: var(--st-3xx);
    font-variant-numeric: tabular-nums;
  }
</style>
