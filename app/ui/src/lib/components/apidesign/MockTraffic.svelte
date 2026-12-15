<script lang="ts">
  // The Mock traffic panel under Problems: the last calls the running mock `id` answered, oldest first
  // (method, path and query as received, status, where the reply came from). Only a status of 400 or
  // more is coloured, as an error.
  import type { MockHitSource } from '../../bindings';
  import { t } from '../../i18n';
  import { traffic } from '../../stores/mock';
  import Empty from '../../ui/Empty.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Table from '../../ui/Table.svelte';

  let { id }: { id: string } = $props();

  /** How many hits the mock store keeps per mock. */
  const LAST = 5;

  const SOURCE_KEY: Record<Exclude<MockHitSource['kind'], 'example'>, string> = {
    spec_example: 'apidesign-mock-hit-spec-example',
    generated: 'apidesign-mock-hit-generated',
    injected: 'apidesign-mock-hit-injected',
    no_route: 'apidesign-mock-hit-no-route',
    method_not_allowed: 'apidesign-mock-hit-method',
    no_response: 'apidesign-mock-hit-no-response',
    preflight: 'apidesign-mock-hit-preflight',
  };

  const sourceLabel = (s: MockHitSource) =>
    s.kind === 'example' ? t('apidesign-mock-hit-example', { name: s.name }) : t(SOURCE_KEY[s.kind]);

  const hits = $derived($traffic.get(id) ?? []);
</script>

<section class="mock-traffic" data-testid="mock-traffic" aria-label={t('apidesign-mock-traffic')}>
  <div class="bar">
    <b class="title">{t('apidesign-mock-traffic')}</b>
    <span class="sp"></span>
    <span class="cap" data-testid="mock-traffic-last">{t('apidesign-mock-traffic-last', { count: LAST })}</span>
  </div>
  {#if hits.length === 0}
    <Empty data-testid="mock-traffic-empty">{t('apidesign-mock-traffic-none')}</Empty>
  {:else}
    <div class="list">
      <Table aria-label={t('apidesign-mock-traffic')}>
        <tbody>
          {#each hits as h (h.seq)}
            {@const source = sourceLabel(h.source)}
            <tr data-testid="mock-hit" data-seq={h.seq}>
              <td class="method"><MethodBadge method={h.method} testid="mock-hit-method" /></td>
              <td class="mono" title={h.path} data-testid="mock-hit-path">{h.path}</td>
              <td class="mono status" data-testid="mock-hit-status" data-error={h.status >= 400 || undefined}>{h.status}</td>
              <td class="dim source" title={source} data-testid="mock-hit-source">{source}</td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </div>
  {/if}
</section>

<style>
  .mock-traffic {
    flex: 1;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
    margin-block-start: var(--s3);
  }
  .bar {
    border-block-start: var(--hairline) solid var(--sep);
  }
  .title {
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  .list {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  .list :global(table) {
    inline-size: 100%;
    table-layout: fixed;
  }
  .method {
    inline-size: calc(var(--s1) * 14.5);
  }
  .status {
    inline-size: calc(var(--s1) * 12.5);
    color: var(--fg);
  }
  .status[data-error] {
    color: var(--err);
  }
  .source {
    inline-size: 42%;
  }
</style>
