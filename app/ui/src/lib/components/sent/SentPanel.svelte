<script lang="ts">
  import type { ResponseView_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDate, formatDuration } from '../../i18n/format';

  // What actually went out for `view`: final request line and headers, the redirect chain, the TLS
  // session of the last hop, and the phase timings as a waterfall.
  let { view }: { view: ResponseView_Serialize } = $props();

  const PHASES = ['dns', 'connect', 'tls', 'ttfb', 'download'] as const;

  const leaf = $derived(view.tls?.peer_certs[0]);

  // Bars are shares of the total; phases summing past `total` scale by their sum so bars never overflow
  // and an all-zero timing draws zero-width bars instead of NaN.
  const bars = $derived.by(() => {
    const timing = view.timing;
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

<div class="sent" data-testid="sent-panel">
  {#if view.sent}
  <section aria-labelledby="sent-request">
    <h3 id="sent-request">{t('sent-request')}</h3>
    <p class="line mono" data-selectable>
      <span class="method">{view.sent.method}</span>
      <span data-testid="sent-url" class="url">{view.sent.url}</span>
      <span class="muted">{view.sent.version}</span>
    </p>
    <table class="pairs mono" data-selectable>
      <tbody>
        {#each view.sent.headers as [name, value], i (i)}
          <tr data-testid="sent-header-row">
            <th scope="row">{name}</th>
            <td>{value}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
  {/if}

  {#if view.redirects.length > 0}
    <section aria-labelledby="sent-redirects">
      <h3 id="sent-redirects">{t('sent-redirects')}</h3>
      <ol class="redirects mono" data-selectable>
        {#each view.redirects as hop, i (i)}
          <li data-testid="redirect-row">
            <span class="status">{hop.status}</span>
            <span class="url">{hop.url}</span>
          </li>
        {/each}
      </ol>
    </section>
  {/if}

  {#if view.tls}
    <section data-testid="tls-section" aria-labelledby="sent-tls">
      <h3 id="sent-tls">{t('sent-tls')}</h3>
      <dl class="pairs" data-selectable>
        <dt>{t('sent-tls-version')}</dt>
        <dd data-testid="tls-version" class="mono">{view.tls.version}</dd>
        <dt>{t('sent-tls-cipher')}</dt>
        <dd data-testid="tls-cipher" class="mono">{view.tls.cipher}</dd>
        {#if leaf}
          <dt>{t('sent-cert-subject')}</dt>
          <dd data-testid="cert-subject" class="mono">{leaf.subject}</dd>
          <dt>{t('sent-cert-issuer')}</dt>
          <dd data-testid="cert-issuer" class="mono">{leaf.issuer}</dd>
          <dt>{t('sent-cert-not-after')}</dt>
          <dd data-testid="cert-not-after">{formatDate(leaf.not_after)}</dd>
        {/if}
      </dl>
    </section>
  {/if}

  {#if view.timing}
  <section aria-labelledby="sent-timing">
    <h3 id="sent-timing">{t('sent-timing')}</h3>
    <ul class="waterfall">
      {#each bars as bar (bar.phase)}
        <li>
          <span class="phase">{t(`sent-phase-${bar.phase}`)}</span>
          <span class="track">
            <span
              class="bar"
              data-testid="waterfall-bar"
              data-phase={bar.phase}
              style="margin-inline-start: {bar.start}%; inline-size: {bar.share}%"
            ></span>
          </span>
          <span class="ms">{ms(bar.us)}</span>
        </li>
      {/each}
      <li class="total">
        <span class="phase">{t('sent-phase-total')}</span>
        <span class="track"></span>
        <span class="ms">{ms(view.timing.total)}</span>
      </li>
    </ul>
  </section>
  {/if}
</div>

<style>
  .sent {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    margin-block-start: var(--space-6);
  }
  h3 {
    margin: 0 0 var(--space-4);
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-muted);
  }
  .mono {
    font-family: var(--editor-font);
  }
  .muted {
    color: var(--color-text-muted);
  }
  .line {
    display: flex;
    gap: var(--space-4);
    align-items: baseline;
    margin: 0 0 var(--space-4);
  }
  .method {
    font-weight: var(--font-weight-semibold);
  }
  .url {
    overflow-wrap: anywhere;
  }
  .pairs {
    border-collapse: collapse;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-6);
    margin: 0;
  }
  table.pairs tbody,
  table.pairs tr {
    display: contents;
  }
  .pairs th,
  .pairs dt {
    font-weight: var(--font-weight-medium);
    text-align: start;
    color: var(--color-text-muted);
  }
  .pairs td,
  .pairs dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .redirects {
    margin: 0;
    padding-inline-start: var(--space-7);
  }
  .redirects li {
    display: flex;
    gap: var(--space-5);
  }
  .status {
    font-variant-numeric: tabular-nums;
    color: var(--color-status-3xx);
  }
  .waterfall {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: max-content 1fr max-content;
    gap: var(--space-3) var(--space-5);
    align-items: center;
  }
  .waterfall li {
    display: contents;
  }
  .track {
    display: flex;
    block-size: var(--space-4);
    background: var(--color-surface-2);
    border-radius: var(--radius-sm);
  }
  .bar {
    background: var(--color-accent);
    border-radius: var(--radius-sm);
  }
  .ms {
    font-variant-numeric: tabular-nums;
    text-align: end;
  }
  .total .phase,
  .total .ms {
    font-weight: var(--font-weight-semibold);
  }
</style>
