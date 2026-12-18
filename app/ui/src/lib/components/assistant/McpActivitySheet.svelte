<script lang="ts">
  // The MCP server's recent tool calls, newest last: when, which client and tool, in which workspace on
  // which request, how it ended, the HTTP status of a send and how long it took. Rows arriving while the
  // sheet is open are added at the end, which stays in view.
  import { currentLang, t } from '../../i18n';
  import { mcpActivity, type McpActivity } from '../../stores/mcp-server';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';

  let { onclose }: { onclose: () => void } = $props();

  const rows = $derived($mcpActivity);
  const time = $derived(new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' }));

  /** The workspace folder's name; the whole path is its tooltip. */
  const folder = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

  let list = $state<HTMLElement>();

  $effect(() => {
    void rows.length;
    if (list) list.scrollTop = list.scrollHeight;
  });

  const label = (row: McpActivity) => t('assistant-mcp-outcome', { outcome: row.outcome });
</script>

<Sheet titleKey="assistant-mcp-activity-title" width="table" testid="mcp-activity-sheet" {onclose}>
  {#if rows.length === 0}
    <Empty data-testid="mcp-activity-empty">{t('assistant-mcp-activity-empty')}</Empty>
  {:else}
    <div class="list" bind:this={list}>
      <Table aria-label={t('assistant-mcp-activity-title')} hover={false}>
        <thead>
          <tr>
            <th>{t('assistant-mcp-col-time')}</th>
            <th>{t('assistant-mcp-col-client')}</th>
            <th>{t('assistant-mcp-col-tool')}</th>
            <th>{t('assistant-mcp-col-workspace')}</th>
            <th>{t('assistant-mcp-col-request')}</th>
            <th>{t('assistant-mcp-col-outcome')}</th>
            <th class="num">{t('assistant-mcp-col-status')}</th>
            <th class="num">{t('assistant-mcp-col-ms')}</th>
          </tr>
        </thead>
        <tbody>
          {#each rows as row (row.seq)}
            {@const client = row.in_app ? t('assistant-agent-client') : row.client}
            <tr data-testid="mcp-activity-row">
              <td class="mono">{time.format(row.at_ms)}</td>
              <td title={client}>{client}</td>
              <td class="mono" title={row.tool}>{row.tool}</td>
              <td title={row.workspace ?? undefined}>{row.workspace ? folder(row.workspace) : ''}</td>
              <td title={row.request ?? undefined}>{row.request ?? ''}</td>
              <td class={{ bad: row.outcome === 'error' || row.outcome === 'timeout' }} title={row.code ?? undefined}>{label(row)}</td>
              <td class="mono num">{row.status ?? ''}</td>
              <td class="mono num">{row.elapsed_ms}</td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </div>
  {/if}

  {#snippet footer()}
    <Button variant="default" onclick={onclose}>{t('assistant-mcp-activity-done')}</Button>
  {/snippet}
</Sheet>

<style>
  .list {
    max-block-size: calc(var(--s1) * 100);
    overflow: auto;
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  td {
    max-inline-size: calc(var(--s1) * 40);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .num {
    text-align: end;
  }
  .bad {
    color: var(--err);
  }
</style>
