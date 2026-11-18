<script lang="ts">
  import { t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { responses } from '../../stores/responses';
  import { settings } from '../../stores/settings';
  import CountBadge from '../common/CountBadge.svelte';
  import EmptyState from '../common/EmptyState.svelte';
  import SentPanel from '../sent/SentPanel.svelte';
  import BodyView from './BodyView.svelte';
  import DiffView from './DiffView.svelte';
  import FilterBar from './FilterBar.svelte';

  // Response of tab `tabId` (a sent request or an opened example of request `requestId`): status line,
  // then Body / Headers / Cookies / Sent sections. The body toolbar carries the compare control and the
  // filter bar sits below the body; their results open between toolbar and body.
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
    <EmptyState
      data-testid="resp-empty"
      message={sendBinding ? t('app-response-empty-combo', { combo: bindingLabel(sendBinding) }) : t('app-response-empty')}
    />
  {:else if response.state === 'sending'}
    <EmptyState aria-busy="true" message={t('app-response-sending')} />
  {:else if response.state === 'cancelled'}
    <EmptyState data-testid="resp-cancelled" message={t('app-response-cancelled')} />
  {:else if response.state === 'failed'}
    <EmptyState tone="error" data-code={response.error.code} message={tCode(response.error.code, response.error.detail)} />
  {:else}
    {@const view = response.view}
    {@const sections = sectionsOf(view)}
    {@const shown = sections.includes(section) ? section : 'body'}
    <div class="pane-header">
      <span class="pill status" data-testid="status-badge" data-class="{Math.floor(view.status / 100)}xx">
        {view.status}
        {view.reason}
      </span>
      {#if view.source.type === 'example'}
        <span class="pill" data-testid="example-view-badge">{t('viewer-example-badge')}</span>
      {/if}
      {#if view.timing}
        <span class="pill" data-testid="resp-time" title={t('viewer-time')}>{formatDuration(view.timing.total / 1000)}</span>
      {/if}
      <span
        class="pill"
        data-testid="resp-size"
        title={view.body.wire_len === null ? t('viewer-size') : t('viewer-size-wire', { size: formatSize(view.size.wire) })}
        >{formatSize(view.size.body)}</span
      >
      {#if view.source.type === 'live'}
        <button class="subtle save" data-testid="resp-save-example" onclick={onsaveexample}>{t('viewer-save-example')}</button>
      {/if}
    </div>

    {#if view.warnings.length > 0}
      <section class="warnings" data-testid="response-warnings" aria-labelledby="{tabId}-warnings">
        <h3 id="{tabId}-warnings">{t('viewer-warnings')}</h3>
        <ul>
          {#each view.warnings as w, i (i)}
            <li data-testid="response-warning" data-code={w.code}>
              {tCode(w.code, w.args)}
              {#if w.args?.field}<span class="field" data-field={w.args.field}
                  >{t(`viewer-warning-field-${w.args.field.replaceAll('.', '-')}`)}</span
                >{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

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
          {#if view.body.is_text && view.body.len > 0}
            <FilterBar source={{ type: 'snapshot', id: view.snapshot_id }}>
              {#snippet children(filterPanel, filterBar)}
                <DiffView {view} {requestId}>
                  {#snippet children(compare, diffPanel)}
                    {#snippet panels()}{@render filterPanel()}{@render diffPanel()}{/snippet}
                    <BodyView {tabId} {view} tools={compare} {panels} footer={filterBar} />
                  {/snippet}
                </DiffView>
              {/snippet}
            </FilterBar>
          {:else}
            <BodyView {tabId} {view} />
          {/if}
        {/key}
      {:else if shown === 'headers'}
        {#if view.headers.length}
          <div class="data-table-scroll fill" data-selectable>
            <table class="data-table">
              <thead><tr><th>{t('viewer-header-name')}</th><th>{t('viewer-header-value')}</th></tr></thead>
              <tbody>
                {#each view.headers as [name, value], i (i)}
                  <tr data-testid="resp-headers-row"><th scope="row">{name}</th><td>{value}</td></tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <EmptyState message={t('viewer-headers-empty')} />
        {/if}
      {:else if shown === 'cookies'}
        {#if view.cookies.length}
          <div class="data-table-scroll fill" data-selectable>
            <table class="data-table cookies">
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
                    <td class="value">{c.value}</td>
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
          <EmptyState message={t('viewer-cookies-empty')} />
        {/if}
      {:else if view.sent}
        <div class="fill"><SentPanel {view} /></div>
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
  .pane-header {
    flex: none;
  }
  .status[data-class='2xx'] {
    color: var(--color-status-2xx);
  }
  .status[data-class='3xx'] {
    color: var(--color-status-3xx);
  }
  .status[data-class='4xx'] {
    color: var(--color-status-4xx);
  }
  .status[data-class='5xx'] {
    color: var(--color-status-5xx);
  }
  .save {
    margin-inline-start: auto;
  }
  /* Non-blocking findings of the send (undefined variables, …): the response is still shown below. */
  .warnings {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border-block-end: var(--border-width) solid var(--color-border);
    border-inline-start: calc(var(--border-width) * 2) solid var(--color-status-4xx);
    background: var(--color-surface-2);
    font-size: var(--font-size-chrome);
  }
  .warnings h3 {
    margin: 0;
    font-size: inherit;
    font-weight: var(--font-weight-semibold);
  }
  .warnings ul {
    margin: 0;
    padding-inline-start: var(--space-5);
  }
  .warnings .field {
    margin-inline-start: var(--space-2);
    color: var(--color-text-muted);
  }
  .sections {
    display: flex;
    flex: none;
    gap: var(--space-2);
    padding-inline: var(--space-4);
    border-block-end: var(--border-width) solid var(--color-border);
  }
  .sections button {
    flex-shrink: 0;
    margin-block-end: calc(var(--border-width) * -1);
    padding: var(--space-3) var(--space-4);
    border: 0;
    border-block-end: calc(var(--border-width) * 2) solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
    white-space: nowrap;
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
  .fill {
    block-size: 100%;
    overflow: auto;
  }
  /* Short cookie attributes stay on one line (the wrapper scrolls); only the value may wrap. */
  .cookies td:not(.value) {
    white-space: nowrap;
  }
  .cookies .value {
    min-inline-size: calc(var(--space-8) * 5);
  }
  .flag {
    text-align: center;
  }
</style>
