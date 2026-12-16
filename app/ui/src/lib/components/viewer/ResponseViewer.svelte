<script lang="ts">
  import type { CookieInfo_Serialize, ResponseView_Serialize } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { currentLang, t, tCode } from '../../i18n';
  import { formatDuration, formatSize } from '../../i18n/format';
  import { bindingJoiner, bindingParts, effectiveBindings } from '../../shortcuts';
  import { explain } from '../../stores/assistant';
  import { responses } from '../../stores/responses';
  import { settings } from '../../stores/settings';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Kbd from '../../ui/Kbd.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import Table from '../../ui/Table.svelte';
  import Tag from '../../ui/Tag.svelte';
  import SentPanel from '../sent/SentPanel.svelte';
  import TimelinePanel from '../sent/TimelinePanel.svelte';
  import BodyView from './BodyView.svelte';
  import DiffView from './DiffView.svelte';
  import FilterBar from './FilterBar.svelte';
  import TestsPanel, { testsCount } from './TestsPanel.svelte';

  // Response of tab `tabId` (a sent request or an opened example of request `requestId`): one row of
  // section tabs (Body, Headers, Cookies, Sent, Timeline, Tests) ending in the status, time and size, then the
  // section. The pane is a size container, so a narrow pane drops the size from that row.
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

  type Section = 'body' | 'headers' | 'cookies' | 'sent' | 'timeline' | 'tests';

  const response = $derived($responses[tabId]);
  let section = $state<Section>('body');
  /** Whether the SOAP fault's detail is unfolded. */
  let faultDetail = $state(false);
  // Each response starts with the detail folded.
  $effect.pre(() => {
    void response;
    faultDetail = false;
  });
  /** Send shortcut named by the empty state; none when the user removed it. */
  const sendBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('send')?.[0]);
  /** The empty state's hint around the send keys, which show as key caps. */
  const SLOT = '\u0000';
  const sendHint = $derived(sendBinding ? t('app-response-empty-combo', { combo: SLOT }).split(SLOT) : null);

  function sectionsOf(view: ResponseView_Serialize): Section[] {
    return view.sent ? ['body', 'headers', 'cookies', 'sent', 'timeline', 'tests'] : ['body', 'headers', 'cookies', 'tests'];
  }

  /** Only the Tests tab, last in the row, carries a tally (`passed/total`); the others are labels only,
   *  so switching responses never moves them. */
  function count(s: Section, view: ResponseView_Serialize): string | undefined {
    return s === 'tests' ? testsCount(view.tests).label : undefined;
  }

  /** A response worth explaining: an error status, or a test or assertion that failed. */
  function failing(view: ResponseView_Serialize): boolean {
    return view.status >= 400 || (view.tests ?? []).some((r) => !r.passed);
  }

  /** Success and redirects read as done, client errors as a warning, server errors as a failure. */
  function toneOf(status: number): 'ok' | 'warn' | 'err' {
    return status >= 500 ? 'err' : status >= 400 ? 'warn' : 'ok';
  }

  /** A cookie's attributes in words (path, flags, SameSite), for its row tooltip and screen readers. */
  function cookieAttributes(c: CookieInfo_Serialize): string {
    const parts = [
      c.path ? `${t('viewer-cookie-path')} ${c.path}` : null,
      c.http_only ? t('viewer-cookie-http-only') : null,
      c.secure ? t('viewer-cookie-secure') : null,
      c.same_site ? `${t('viewer-cookie-same-site')} ${c.same_site}` : null,
    ];
    return parts.filter(Boolean).join(' · ');
  }

  /** When a cookie expires: its date, how long from now (Max-Age), or with the session. */
  function cookieExpiry(c: CookieInfo_Serialize): string {
    if (c.expires) return c.expires;
    if (c.max_age === null) return t('viewer-cookie-session');
    const rel = new Intl.RelativeTimeFormat(currentLang(), { numeric: 'always' });
    const s = c.max_age;
    if (s >= 86_400) return rel.format(Math.round(s / 86_400), 'day');
    if (s >= 3_600) return rel.format(Math.round(s / 3_600), 'hour');
    if (s >= 60) return rel.format(Math.round(s / 60), 'minute');
    return rel.format(s, 'second');
  }
</script>

{#snippet explainButton(snapshotId: string | null)}
  <Button variant="link" testid="resp-explain" onclick={() => explain(requestId, snapshotId)}
    ><Icon name="sparkles" size={12} />{t('viewer-explain')}</Button
  >
{/snippet}

<section class="pane" data-testid="response-viewer" aria-label={t('viewer-pane')}>
  {#if !response}
    <Empty data-testid="resp-empty">
      <span class="glyph"><Icon name="send" size={44} /></span>
      <b>{t('viewer-none-title')}</b>
      <span
        >{#if sendBinding && sendHint}{sendHint[0]}<span class="keys"
            >{#each bindingParts(sendBinding) as key, i (i)}{#if i}{bindingJoiner()}{/if}<Kbd>{key}</Kbd>{/each}</span
          >{sendHint[1]}{:else}{t('app-response-empty')}{/if}</span
      >
    </Empty>
  {:else if response.state === 'sending'}
    <Empty aria-busy="true">{t('app-response-sending')}</Empty>
  {:else if response.state === 'cancelled'}
    <Empty data-testid="resp-cancelled">{t('app-response-cancelled')}</Empty>
  {:else if response.state === 'failed'}
    <Empty tone="error" data-code={response.error.code}>
      {tCode(response.error.code, response.error.detail)}
      {#snippet action()}{@render explainButton(null)}{/snippet}
    </Empty>
  {:else}
    {@const view = response.view}
    {@const sections = sectionsOf(view)}
    {@const shown = sections.includes(section) ? section : 'body'}
    <SectionTabs
      testid="response-tabs"
      label={t('viewer-sections')}
      tabs={sections.map((s) => ({
        key: s,
        labelKey: `viewer-section-${s}`,
        testid: `resp-tab-${s}`,
        count: count(s, view),
        countTone: s === 'tests' && testsCount(view.tests).failed ? ('err' as const) : undefined,
      }))}
      active={shown}
      overflow
      onchange={(key) => (section = key)}
    >
      {#snippet trailing()}
        <span class="rstat">
          {#if failing(view)}{@render explainButton(view.snapshot_id ?? null)}{/if}
          {#if view.source.type === 'example'}
            <Tag testid="example-view-badge">{t('viewer-example-badge')}</Tag>
          {:else if view.source.type === 'history'}
            <Tag testid="history-view-badge">{t('viewer-history-badge')}</Tag>
            {#if view.source.truncated}
              <span title={t('viewer-history-truncated-hint')}
                ><Tag tone="warn" testid="history-truncated">{t('viewer-history-truncated')}</Tag></span
              >
            {/if}
          {/if}
          <StatusPill tone={toneOf(view.status)} testid="status-badge">{view.status} {view.reason}</StatusPill>
          {#if view.timing}
            <span data-testid="resp-time" title={t('viewer-time')}>{formatDuration(view.timing.total / 1000)}</span>
          {/if}
          <span
            class="sz"
            data-testid="resp-size"
            title={view.body.wire_len === null ? t('viewer-size') : t('viewer-size-wire', { size: formatSize(view.size.wire) })}
            >{formatSize(view.size.body)}</span
          >
        </span>
      {/snippet}
    </SectionTabs>

    <!-- A SOAP fault reads as its own card over the body, not as one more warning line. -->
    {@const fault = view.warnings.find((w) => w.code === 'soap.fault')}
    {@const listed = view.warnings.filter((w) => w.code !== 'soap.fault')}
    {#if fault}
      <section class="fault" data-testid="soap-fault" aria-labelledby="{tabId}-fault" role="alert">
        <h3 id="{tabId}-fault">{t('soap-fault-title')}</h3>
        <dl>
          <dt>{t('soap-fault-code')}</dt>
          <dd class="mono" data-testid="soap-fault-code">{fault.args?.code ?? ''}</dd>
          <dt>{t('soap-fault-reason')}</dt>
          <dd data-testid="soap-fault-reason">{fault.args?.reason ?? ''}</dd>
        </dl>
        {#if fault.args?.detail}
          <button
            type="button"
            class="detail-toggle"
            data-testid="soap-fault-detail"
            aria-expanded={faultDetail}
            aria-controls="{tabId}-fault-detail"
            onclick={() => (faultDetail = !faultDetail)}
          >
            <Icon name="chevron-right" size={12} />
            {t('soap-fault-detail')}
          </button>
          {#if faultDetail}
            <pre class="mono detail" id="{tabId}-fault-detail" data-selectable>{fault.args.detail}</pre>
          {/if}
        {/if}
      </section>
    {/if}
    {#if listed.length > 0}
      <section class="warnings" data-testid="response-warnings" aria-labelledby="{tabId}-warnings">
        <h3 id="{tabId}-warnings">{t('viewer-warnings')}</h3>
        <ul>
          {#each listed as w, i (i)}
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

    <div class="panel" role="tabpanel">
      {#if shown === 'body'}
        {@const saveExample = view.source.type === 'live' ? onsaveexample : undefined}
        {#key view}
          {#if view.body.is_text && view.body.len > 0}
            <FilterBar source={{ type: 'snapshot', id: view.snapshot_id }}>
              {#snippet children(filterPanel, filterBar)}
                <DiffView {view} {requestId}>
                  {#snippet children(compare, diffPanel)}
                    {#snippet panels()}{@render filterPanel()}{@render diffPanel()}{/snippet}
                    <BodyView {tabId} {view} filter={filterBar} {compare} {panels} onsaveexample={saveExample} />
                  {/snippet}
                </DiffView>
              {/snippet}
            </FilterBar>
          {:else}
            <BodyView {tabId} {view} onsaveexample={saveExample} />
          {/if}
        {/key}
      {:else if shown === 'headers'}
        {#if view.headers.length}
          <div class="fill" data-selectable>
            <Table>
              <thead><tr><th>{t('viewer-header-name')}</th><th>{t('viewer-header-value')}</th></tr></thead>
              <tbody>
                {#each view.headers as [name, value], i (i)}
                  <tr data-testid="resp-headers-row"><th scope="row">{name}</th><td>{value}</td></tr>
                {/each}
              </tbody>
            </Table>
          </div>
        {:else}
          <Empty>{t('viewer-headers-empty')}</Empty>
        {/if}
      {:else if shown === 'cookies'}
        {#if view.cookies.length}
          <div class="fill cookies" data-selectable>
            <Table>
              <thead>
                <tr>
                  <th>{t('viewer-cookie-name')}</th>
                  <th>{t('viewer-cookie-value')}</th>
                  <th>{t('viewer-cookie-domain')}</th>
                  <th>{t('viewer-cookie-expires')}</th>
                </tr>
              </thead>
              <tbody>
                {#each view.cookies as c, i (i)}
                  {@const attrs = cookieAttributes(c)}
                  <tr data-testid="cookie-row" title={attrs}>
                    <th scope="row" class="mono">{c.name}<span class="visually-hidden">, {attrs}</span></th>
                    <td class="mono value">{c.value}</td>
                    <td class="mono">{c.domain ?? ''}</td>
                    <td class="dim">{cookieExpiry(c)}</td>
                  </tr>
                {/each}
              </tbody>
            </Table>
            <div class="manage">
              <Button variant="link" testid="resp-cookies-manage" onclick={() => void executeCommand('cookies-open')}
                >{t('viewer-cookies-manage')}</Button
              >
            </div>
          </div>
        {:else}
          <Empty>{t('viewer-cookies-empty')}</Empty>
        {/if}
      {:else if shown === 'sent'}
        <div class="fill"><SentPanel {view} /></div>
      {:else if shown === 'timeline'}
        <div class="fill"><TimelinePanel response={view} /></div>
      {:else if shown === 'tests'}
        <TestsPanel tests={view.tests ?? []} warnings={view.warnings} />
      {/if}
    </div>
  {/if}
</section>

<style>
  /* Key caps a space apart, as in running text. */
  .keys {
    display: inline-flex;
    gap: calc(var(--s1) * 0.9);
  }
  /* Non-blocking findings of the send (undefined variables, …): the response is still shown below. */
  .warnings {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    padding: var(--s15) var(--s2);
    border-block-end: var(--hairline) solid var(--sep);
    border-inline-start: calc(var(--hairline) * 2) solid var(--warn);
    background: var(--bg-3);
    font-size: var(--fs-chrome);
  }
  .warnings h3 {
    margin: 0;
    font-size: inherit;
    font-weight: var(--fw-semibold);
  }
  .warnings ul {
    margin: 0;
    padding-inline-start: var(--s3);
  }
  .warnings .field {
    margin-inline-start: var(--s1);
    color: var(--fg-2);
  }
  /* A SOAP fault the server answered with: code, reason and the detail folded under them. */
  .fault {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    padding: var(--s15) var(--s2);
    border-block-end: var(--hairline) solid var(--sep);
    border-inline-start: calc(var(--hairline) * 2) solid var(--err);
    background: var(--bg-3);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
  .fault h3 {
    margin: 0;
    font-size: inherit;
    font-weight: var(--fw-semibold);
  }
  .fault dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s05) var(--s3);
    margin: 0;
  }
  .fault dt {
    color: var(--fg-2);
  }
  .fault dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .detail-toggle {
    display: inline-flex;
    align-self: flex-start;
    gap: var(--s1);
    align-items: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg-2);
    font: inherit;
    transition: color var(--fast) var(--ease);
  }
  .detail-toggle:hover {
    color: var(--fg);
  }
  .detail-toggle :global(svg) {
    transition: transform var(--fast) var(--ease);
  }
  .detail-toggle[aria-expanded='true'] :global(svg) {
    transform: rotate(90deg);
  }
  .detail {
    max-block-size: calc(var(--s5) * 6);
    margin: 0;
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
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
  .manage {
    padding: calc(var(--s1) * 2.5) var(--s3);
  }
</style>
