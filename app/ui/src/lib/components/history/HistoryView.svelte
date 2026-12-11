<script lang="ts" module>
  import type { HistorySummary, HistorySummary_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';

  const DAY_MS = 86_400_000;

  const startOfDay = (ms: number) => {
    const d = new Date(ms);
    return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  };

  /** "Today 23:04", "Yesterday 17:12" or the date and time, counted from `now`. */
  function when(at: number, now: number): string {
    const lang = currentLang();
    const time = new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(at);
    const ago = Math.round((startOfDay(now) - startOfDay(at)) / DAY_MS);
    if (ago === 0) return `${t('history-today')} ${time}`;
    if (ago === 1) return `${t('history-yesterday')} ${time}`;
    const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
    const day = new Intl.DateTimeFormat(lang, { day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric' }).format(at);
    return `${day} ${time}`;
  }

  /** Toolbar subtitle of a stored send: when, environment, then status and duration or the error code. */
  export function historySubtitle(entry: HistorySummary, now: number): string {
    const time = when(entry.started_unix_ms, now);
    const env = entry.environment_name ?? t('history-no-environment');
    if (entry.outcome === 'failed') return t('history-subtitle-failed', { time, env, code: entry.error_code ?? '' });
    return t('history-subtitle', {
      time,
      env,
      status: String(entry.status ?? ''),
      reason: entry.reason ?? '',
      ms: Math.round((entry.elapsed_us ?? 0) / 1000),
    });
  }
</script>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { errorInfo } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { tCode } from '../../i18n';
  import { historyMode, historySelected } from '../../stores/history-view';
  import { responses } from '../../stores/responses';
  import { settings } from '../../stores/settings';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import ResponseViewer from '../viewer/ResponseViewer.svelte';
  import HistoryCompare from './HistoryCompare.svelte';
  import HistoryRequest from './HistoryRequest.svelte';

  // The stored send picked in the History list: its request, its stored response (opened as a response
  // view once per pick and closed when another is picked or the view goes) or a comparison with another
  // send. A failed send has no response: its error card shows above the request.

  const entry = $derived($historySelected);
  const failed = $derived(entry?.outcome === 'failed');
  const mode = $derived(failed ? 'request' : $historyMode);
  const perRequest = $derived($settings?.history?.per_request ?? 10);

  /** Response view of the picked send and the entry it belongs to. */
  let shown = $state<{ entry: string; view: string | null } | null>(null);
  let pickedId: string | null = null;

  function release() {
    const view = shown?.view;
    shown = null;
    if (view) void responses.close(view);
  }

  $effect(() => {
    const picked = entry;
    const id = picked && picked.outcome !== 'failed' ? picked.id : null;
    if (id === pickedId) return;
    pickedId = id;
    release();
    if (!id) return;
    void responses.openHistory(id).then(
      (view) => {
        if (pickedId === id) shown = { entry: id, view };
        else if (view) void responses.close(view);
      },
      (e) => pickedId === id && notify.error(errorInfo(e)),
    );
  });

  onDestroy(() => {
    pickedId = null;
    release();
  });
</script>

<div class="hv" data-testid="history-view" tabindex="-1" role="region" aria-label={t('history-view-label')}>
  {#if !entry}
    <Empty>{t('history-view-empty')}</Empty>
  {:else}
    {#if failed && entry.error_code}
      <div class="err">
        <Card testid="history-error" role="alert">
          <p class="help">
            <Icon name="circle-alert" size={14} />
            <span><b>{t('history-error-title')}</b> {tCode(entry.error_code, {})}</span>
            <span class="mono">{entry.error_code}</span>
          </p>
        </Card>
      </div>
    {/if}
    {#if mode === 'request'}
      <HistoryRequest {entry} />
    {:else if mode === 'compare'}
      <HistoryCompare entry={entry as HistorySummary_Serialize} {perRequest} />
    {:else if shown?.entry === entry.id && shown.view}
      {#key shown.view}
        <ResponseViewer tabId={shown.view} requestId={entry.request_id} onsaveexample={() => {}} />
      {/key}
    {/if}
  {/if}
</div>

<style>
  .hv {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    outline: none;
  }
  .err {
    padding: var(--s3) var(--s3) 0;
  }
  .help {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--s1);
    flex-wrap: wrap;
    color: var(--err);
  }
</style>
