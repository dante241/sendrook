<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { responses } from '../../stores/responses';
  import { settings } from '../../stores/settings';
  import CountBadge from '../common/CountBadge.svelte';
  import SentPanel from '../sent/SentPanel.svelte';
  import BodyView from './BodyView.svelte';
  import DiffView from './DiffView.svelte';
  import FilterBar from './FilterBar.svelte';

  // Response of tab `tabId` (a sent request or an opened example of request `requestId`): status line,
  // then Body / Headers / Cookies / Sent sections. The body section carries the filter and compare tools.
  let {
    tabId,
    requestId,
    onsaveexample,
  }: {
    tabId: string;
    requestId: string;
    /** Save this response as an example of the request (the parent opens the dialog). */
    onsaveexample: () => void;
  } = $props();

  type Section = 'body' | 'headers' | 'cookies' | 'sent';

  const response = $derived($responses[tabId]);
  let section = $state<Section>('body');
  /** Send shortcut named by the empty state; none when the user removed it. */
  const sendBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('send')?.[0]);

  function sectionsOf(view: { sent: unknown }): Section[] {
    return view.sent ? ['body', 'headers', 'cookies', 'sent'] : ['body', 'headers', 'cookies'];
  }

  function count(s: Section, view: { headers: unknown[]; cookies: unknown[] }): number | null {
    return s === 'headers' ? view.headers.length : s === 'cookies' ? view.cookies.length : null;
  }
</script>

<div class="viewer" data-testid="response-viewer">
  {#if !response}
    <p class="note" data-testid="resp-empty">
      {sendBinding ? t('app-response-empty-combo', { combo: bindingLabel(sendBinding) }) : t('app-response-empty')}
    </p>
  {:else if response.state === 'sending'}
    <p class="note" aria-busy="true">{t('app-response-sending')}</p>
  {:else if response.state === 'cancelled'}
    <p class="note" data-testid="resp-cancelled">{t('app-response-cancelled')}</p>
  {:else if response.state === 'failed'}
    <p class="note error" data-code={response.error.code}>{tCode(response.error.code, response.error.detail)}</p>
  {:else}
    {@const view = response.view}
    {@const sections = sectionsOf(view)}
    {@const shown = sections.includes(section) ? section : 'body'}
    <div class="status">
      <span class="badge" data-testid="status-badge" data-class="{Math.floor(view.status / 100)}xx">
        {view.status}
        {view.reason}
      </span>
      {#if view.source.type === 'example'}
        <span class="example" data-testid="example-view-badge">{t('viewer-example-badge')}</span>
      {/if}
      {#if view.timing}
        <span class="metric" data-testid="resp-time" title={t('viewer-time')}>{formatDuration(view.timing.total / 1000)}</span>
      {/if}
      <span
        class="metric"
        data-testid="resp-size"
        title={view.body.wire_len === null ? t('viewer-size') : t('viewer-size-wire', { size: formatSize(view.size.wire) })}
        >{formatSize(view.size.body)}</span
      >
      {#if view.source.type === 'live'}
        <span class="spacer"></span>
        <button data-testid="resp-save-example" onclick={onsaveexample}>{t('viewer-save-example')}</button>
      {/if}
    </div>

    <div class="sections" role="tablist" aria-label={t('viewer-sections')}>
      {#each sections as s (s)}
        {@const n = count(s, view)}
        <button role="tab" aria-selected={shown === s} onclick={() => (section = s)}>
          {t(`viewer-section-${s}`)}<CountBadge count={n ?? 0} />
        </button>
      {/each}
    </div>

    <div class="panel" role="tabpanel">
      {#if shown === 'body'}
        {#key view}
          <div class="body-section">
            {#if view.body.is_text && view.body.len > 0}
              <FilterBar source={{ type: 'snapshot', id: view.snapshot_id }} />
              <DiffView {view} {requestId} />
            {/if}
            <div class="body-pane"><BodyView {tabId} {view} /></div>
          </div>
        {/key}
      {:else if shown === 'headers'}
        {#if view.headers.length}
          <div class="scroll" data-selectable>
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
      {:else if shown === 'cookies'}
        {#if view.cookies.length}
          <div class="scroll" data-selectable>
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
      {:else if view.sent}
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
    margin: var(--space-8) auto;
    max-inline-size: calc(var(--space-8) * 10);
    text-align: center;
    color: var(--color-text-muted);
  }
  .error {
    color: var(--color-danger);
  }
  .status {
    display: flex;
    align-items: center;
    gap: var(--space-6);
    padding: var(--space-4) var(--space-5) var(--space-2);
    font-variant-numeric: tabular-nums;
  }
  .badge {
    padding: var(--space-1) var(--space-4);
    border-radius: var(--radius-sm);
    background: color-mix(in oklch, currentColor 14%, transparent);
    color: var(--color-text-muted);
    font-weight: var(--font-weight-semibold);
  }
  .badge[data-class='2xx'] {
    color: var(--color-status-2xx);
  }
  .badge[data-class='3xx'] {
    color: var(--color-status-3xx);
  }
  .badge[data-class='4xx'] {
    color: var(--color-status-4xx);
  }
  .badge[data-class='5xx'] {
    color: var(--color-status-5xx);
  }
  .metric {
    color: var(--color-text-muted);
  }
  .example {
    padding: var(--space-1) var(--space-4);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-sm);
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
  }
  .spacer {
    flex: 1;
  }
  .sections {
    display: flex;
    gap: var(--space-2);
    padding-inline: var(--space-4);
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .sections button {
    margin-block-end: calc(var(--border-width) * -1);
    padding: var(--space-3) var(--space-4);
    border: 0;
    border-block-end: calc(var(--border-width) * 2) solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--color-text-muted);
  }
  .sections button:hover {
    color: var(--color-text);
  }
  .sections button[aria-selected='true'] {
    border-block-end-color: var(--color-accent);
    color: var(--color-text);
  }
  .panel {
    flex: 1;
    min-block-size: 0;
  }
  .body-section {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    min-block-size: 0;
  }
  .body-pane {
    flex: 1 1 0;
    min-block-size: 0;
  }
  .scroll {
    block-size: 100%;
    overflow: auto;
  }
  .sent {
    padding: 0 var(--space-5) var(--space-5);
    box-sizing: border-box;
  }
  table {
    inline-size: 100%;
    border-collapse: collapse;
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
  }
  th,
  td {
    padding: var(--space-2) var(--space-5);
    border-block-end: var(--border-width) solid var(--color-border);
    text-align: start;
    vertical-align: top;
    overflow-wrap: anywhere;
  }
  thead th {
    position: sticky;
    inset-block-start: 0;
    background: var(--color-bg);
    color: var(--color-text-muted);
    font-family: var(--font-ui);
    font-weight: var(--font-weight-medium);
  }
  tbody th {
    font-weight: var(--font-weight-medium);
    white-space: nowrap;
  }
  .flag {
    text-align: center;
  }
</style>
