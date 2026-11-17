<script lang="ts">
  import type { ResponseView_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDate, formatDuration } from '../../i18n/format';
  import { originLabel } from './origin';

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
      <table class="data-table" data-selectable>
        <tbody>
          {#each view.sent.headers as { name, value, origin }, i (i)}
            <tr data-testid="sent-header-row">
              <th scope="row">{name}</th>
              <td>{value}</td>
              <td class="origin"><span class="origin-badge" data-testid="sent-header-origin">{originLabel(origin)}</span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if view.redirects.length > 0}
    <section aria-labelledby="sent-redirects">
      <h3 id="sent-redirects">{t('sent-redirects')}</h3>
      <table class="data-table" data-selectable>
        <tbody>
          {#each view.redirects as hop, i (i)}
            <tr data-testid="redirect-row">
              <th scope="row" class="status">{hop.status}</th>
              <td>{hop.url}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if view.tls}
    <section data-testid="tls-section" aria-labelledby="sent-tls">
      <h3 id="sent-tls">{t('sent-tls')}</h3>
      <table class="data-table" data-selectable>
        <tbody>
          <tr><th scope="row">{t('sent-tls-version')}</th><td data-testid="tls-version">{view.tls.version}</td></tr>
          <tr><th scope="row">{t('sent-tls-cipher')}</th><td data-testid="tls-cipher">{view.tls.cipher}</td></tr>
          {#if leaf}
            <tr><th scope="row">{t('sent-cert-subject')}</th><td data-testid="cert-subject">{leaf.subject}</td></tr>
            <tr><th scope="row">{t('sent-cert-issuer')}</th><td data-testid="cert-issuer">{leaf.issuer}</td></tr>
            <tr>
              <th scope="row">{t('sent-cert-not-after')}</th>
              <td data-testid="cert-not-after" class="date">{formatDate(leaf.not_after)}</td>
            </tr>
          {/if}
        </tbody>
      </table>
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
  /* Headings, the request line and the waterfall share the tables' inline padding so every column lines up. */
  .sent {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    padding-block: var(--space-6);
  }
  h3 {
    margin: 0 0 var(--space-2);
    padding-inline: var(--space-5);
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-muted);
  }
  /* Every table (and the waterfall below) gives its key column the same width, so values start at one x. */
  table {
    table-layout: fixed;
  }
  th {
    inline-size: calc(var(--space-8) * 5);
    white-space: normal;
    overflow-wrap: break-word;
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
    margin: 0;
    padding: var(--space-2) var(--space-5);
    border-block-end: var(--border-width) solid var(--color-border);
    font-size: var(--font-size-chrome);
  }
  .method {
    font-weight: var(--font-weight-semibold);
  }
  .url {
    overflow-wrap: anywhere;
  }
  /* The source label sits at the end of its header row, never wrapping. */
  .origin {
    white-space: nowrap;
    text-align: end;
  }
  .status {
    font-variant-numeric: tabular-nums;
    color: var(--color-status-3xx);
  }
  .date {
    font-family: inherit;
  }
  .waterfall {
    list-style: none;
    margin: 0;
    padding: var(--space-2) var(--space-5);
    display: grid;
    /* Key column + the th/td padding difference, so the track starts where table values do. */
    grid-template-columns: calc(var(--space-8) * 5 + var(--space-5)) 1fr max-content;
    gap: var(--space-3) var(--space-5);
    align-items: center;
    font-size: var(--font-size-chrome);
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
