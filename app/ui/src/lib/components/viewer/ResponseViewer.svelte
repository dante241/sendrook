<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { responses } from '../../stores/responses';
  import SentPanel from '../sent/SentPanel.svelte';
  import BodyView from './BodyView.svelte';

  // Response of tab `tabId`: status line, then Body / Headers / Cookies / Sent sections.
  let { tabId }: { tabId: string } = $props();

  type Section = 'body' | 'headers' | 'cookies' | 'sent';
  const SECTIONS: Section[] = ['body', 'headers', 'cookies', 'sent'];

  const response = $derived($responses[tabId]);
  let section = $state<Section>('body');

  function count(s: Section, view: { headers: unknown[]; cookies: unknown[] }): number | null {
    return s === 'headers' ? view.headers.length : s === 'cookies' ? view.cookies.length : null;
  }
</script>

<div class="viewer">
  {#if !response}
    <p class="note" data-testid="resp-empty">{t('app-response-empty')}</p>
  {:else if response.state === 'sending'}
    <p class="note" aria-busy="true">{t('app-response-sending')}</p>
  {:else if response.state === 'cancelled'}
    <p class="note" data-testid="resp-cancelled">{t('app-response-cancelled')}</p>
  {:else if response.state === 'failed'}
    <p class="note error" data-code={response.error.code}>{tCode(response.error.code, response.error.detail)}</p>
  {:else}
    {@const view = response.view}
    <div class="status">
      <span class="badge" data-testid="status-badge" data-class="{Math.floor(view.status / 100)}xx">
        {view.status}
        {view.reason}
      </span>
      <span class="metric" data-testid="resp-time" title={t('viewer-time')}>{formatDuration(view.timing.total / 1000)}</span>
      <span
        class="metric"
        data-testid="resp-size"
        title={view.body.wire_len === null ? t('viewer-size') : t('viewer-size-wire', { size: formatSize(view.size.wire) })}
        >{formatSize(view.size.body)}</span
      >
    </div>

    <div class="sections" role="tablist" aria-label={t('viewer-sections')}>
      {#each SECTIONS as s (s)}
        {@const n = count(s, view)}
        <button role="tab" aria-selected={section === s} onclick={() => (section = s)}>
          {t(`viewer-section-${s}`)}{#if n}<span class="count">{n}</span>{/if}
        </button>
      {/each}
    </div>

    <div class="panel" role="tabpanel">
      {#if section === 'body'}
        {#key view}<BodyView {tabId} {view} />{/key}
      {:else if section === 'headers'}
        {#if view.headers.length}
          <div class="scroll">
            <table>
              <thead><tr><th>{t('viewer-header-name')}</th><th>{t('viewer-header-value')}</th></tr></thead>
              <tbody>
                {#each view.headers as [name, value], i (i)}
                  <tr data-testid="resp-headers-row"><th scope="row">{name}</th><td>{value}</td></tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <p class="note">{t('viewer-headers-empty')}</p>
        {/if}
      {:else if section === 'cookies'}
        {#if view.cookies.length}
          <div class="scroll">
            <table>
              <thead>
                <tr>
                  <th>{t('viewer-cookie-name')}</th>
                  <th>{t('viewer-cookie-value')}</th>
                  <th>{t('viewer-cookie-domain')}</th>
                  <th>{t('viewer-cookie-path')}</th>
                  <th>{t('viewer-cookie-expires')}</th>
                  <th>{t('viewer-cookie-http-only')}</th>
                  <th>{t('viewer-cookie-secure')}</th>
                  <th>{t('viewer-cookie-same-site')}</th>
                </tr>
              </thead>
              <tbody>
                {#each view.cookies as c, i (i)}
                  <tr data-testid="cookie-row">
                    <th scope="row">{c.name}</th>
                    <td>{c.value}</td>
                    <td>{c.domain ?? ''}</td>
                    <td>{c.path ?? ''}</td>
                    <td>{c.expires ?? (c.max_age === null ? '' : t('viewer-cookie-max-age', { seconds: c.max_age }))}</td>
                    <td class="flag">{c.http_only ? '✓' : ''}</td>
                    <td class="flag">{c.secure ? '✓' : ''}</td>
                    <td>{c.same_site ?? ''}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <p class="note">{t('viewer-cookies-empty')}</p>
        {/if}
      {:else}
        <div class="scroll sent"><SentPanel {view} /></div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .note {
    margin: 2rem auto;
    max-inline-size: 40ch;
    text-align: center;
    color: var(--text-muted);
  }
  .error {
    color: var(--danger);
  }
  .status {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0.75rem 0.25rem;
    font-variant-numeric: tabular-nums;
  }
  .badge {
    --status: var(--text-muted);
    padding: 0.0625rem 0.5rem;
    border-radius: var(--radius-sm);
    background: color-mix(in oklch, var(--status) 16%, transparent);
    color: color-mix(in oklch, var(--status), var(--text) 25%);
    font-weight: 600;
  }
  .badge[data-class='2xx'] {
    --status: oklch(0.6 0.14 150);
  }
  .badge[data-class='3xx'] {
    --status: oklch(0.6 0.13 245);
  }
  .badge[data-class='4xx'] {
    --status: oklch(0.65 0.14 70);
  }
  .badge[data-class='5xx'] {
    --status: var(--danger);
  }
  .metric {
    color: var(--text-muted);
  }
  .sections {
    display: flex;
    gap: 0.25rem;
    padding-inline: 0.5rem;
    border-block-end: 1px solid var(--border);
  }
  .sections button {
    margin-block-end: -1px;
    padding: 0.375rem 0.5rem;
    border: 0;
    border-block-end: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--text-muted);
  }
  .sections button[aria-selected='true'] {
    border-block-end-color: var(--accent);
    color: var(--text);
  }
  .count {
    margin-inline-start: 0.375rem;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .panel {
    flex: 1;
    min-block-size: 0;
  }
  .scroll {
    block-size: 100%;
    overflow: auto;
  }
  .sent {
    padding: 0 0.75rem 0.75rem;
    box-sizing: border-box;
  }
  table {
    inline-size: 100%;
    border-collapse: collapse;
    font-family: var(--editor-font);
    font-size: 0.8125rem;
  }
  th,
  td {
    padding: 0.25rem 0.75rem;
    border-block-end: 1px solid var(--border);
    text-align: start;
    vertical-align: top;
    overflow-wrap: anywhere;
  }
  thead th {
    position: sticky;
    inset-block-start: 0;
    background: var(--bg);
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-weight: 500;
  }
  tbody th {
    font-weight: 500;
    white-space: nowrap;
  }
  .flag {
    text-align: center;
  }
</style>
