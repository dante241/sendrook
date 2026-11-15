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

<div class="sent">
  <section aria-labelledby="sent-request">
    <h3 id="sent-request">{t('sent-request')}</h3>
    <p class="line mono">
      <span class="method">{view.sent.method}</span>
      <span data-testid="sent-url" class="url">{view.sent.url}</span>
      <span class="muted">{view.sent.version}</span>
    </p>
    <table class="pairs mono">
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

  {#if view.redirects.length > 0}
    <section aria-labelledby="sent-redirects">
      <h3 id="sent-redirects">{t('sent-redirects')}</h3>
      <ol class="redirects mono">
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
      <dl class="pairs">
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
</div>

<style>
  .sent {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    margin-block-start: 1rem;
  }
  h3 {
    margin: 0 0 0.5rem;
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--text-muted);
  }
  .mono {
    font-family: var(--editor-font);
  }
  .muted {
    color: var(--text-muted);
  }
  .line {
    display: flex;
    gap: 0.5rem;
    align-items: baseline;
    margin: 0 0 0.5rem;
  }
  .method {
    font-weight: 600;
  }
  .url {
    overflow-wrap: anywhere;
  }
  .pairs {
    border-collapse: collapse;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.25rem 1rem;
    margin: 0;
  }
  table.pairs tbody,
  table.pairs tr {
    display: contents;
  }
  .pairs th,
  .pairs dt {
    font-weight: 500;
    text-align: start;
    color: var(--text-muted);
  }
  .pairs td,
  .pairs dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .redirects {
    margin: 0;
    padding-inline-start: 1.5rem;
  }
  .redirects li {
    display: flex;
    gap: 0.75rem;
  }
  .status {
    font-variant-numeric: tabular-nums;
    color: var(--accent);
  }
  .waterfall {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: max-content 1fr max-content;
    gap: 0.375rem 0.75rem;
    align-items: center;
  }
  .waterfall li {
    display: contents;
  }
  .track {
    display: flex;
    block-size: 0.5rem;
    background: var(--surface-2);
    border-radius: var(--radius-sm);
  }
  .bar {
    background: var(--accent);
    border-radius: var(--radius-sm);
  }
  .ms {
    font-variant-numeric: tabular-nums;
    text-align: end;
  }
  .total .phase,
  .total .ms {
    font-weight: 600;
  }
</style>
