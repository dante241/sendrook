<script lang="ts">
  // The sidebar's Mock servers: the workspace's saved mocks in `mock_server_list` order, each with a
  // running dot, its name as saved and its port while it runs (else "stopped"). A click opens the
  // spec a mock serves; the row's context menu starts or stops it and deletes it. Mocks are made by
  // the switch of the mock bar, so the heading has no add button and the list hides while empty.
  import { t } from '../../i18n';
  import { openContextMenu } from '../../native-menu';
  import { openSpec } from '../../stores/apidesign';
  import { deleteMock, mocks, startMock, stopMock, type MockRow } from '../../stores/mock';

  function rowMenu(e: MouseEvent, row: MockRow) {
    const id = row.saved.id;
    void openContextMenu(e, [
      row.info
        ? { id: 'mock-stop', label: t('apidesign-mock-stop'), action: () => stopMock(id) }
        : { id: 'mock-start', label: t('apidesign-mock-start'), action: () => startMock(id) },
      { id: 'mock-delete', label: t('apidesign-mock-delete'), action: () => deleteMock(id) },
    ]);
  }

  function open(row: MockRow) {
    if (row.saved.source.type === 'spec') void openSpec(row.saved.source.path);
  }
</script>

{#if $mocks.length > 0}
  <nav class="mocks" aria-label={t('apidesign-mock-servers')} data-testid="mock-servers">
    <div class="sec">{t('apidesign-mock-servers')}</div>
    {#each $mocks as row (row.saved.id)}
      {@const running = row.info !== null}
      <button
        type="button"
        class="row"
        title={row.saved.source.type === 'spec' ? row.saved.source.path : undefined}
        data-testid="mock-server-row"
        data-id={row.saved.id}
        data-running={running}
        onclick={() => open(row)}
        oncontextmenu={(e) => rowMenu(e, row)}
      >
        <span class={['dotc', running ? 'env-green' : 'env-gray']} aria-hidden="true" data-testid="mock-server-dot"></span>
        <span class="txt">{row.saved.name}</span>
        <span class="dim" data-testid="mock-server-state">
          {row.info ? t('apidesign-mock-port', { port: String(row.info.port) }) : t('apidesign-mock-stopped')}
        </span>
      </button>
    {/each}
  </nav>
{/if}

<style>
  .mocks {
    padding: 0 calc(var(--s1) * 2.5) var(--s2);
  }
  .row {
    border: 0;
    background: transparent;
    font: inherit;
    text-align: start;
  }
  .txt {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dim {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
</style>
