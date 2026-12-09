<script lang="ts">
  import type { ResponseView_Serialize } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Table from '../../ui/Table.svelte';
  import { originLabel } from './origin';

  // What actually went out for `view`: the final request line, then every header as written on the
  // wire with where it came from, and the actions that reproduce the request elsewhere.
  let { view }: { view: ResponseView_Serialize } = $props();
</script>

<div class="sent" data-testid="sent-panel">
  {#if view.sent}
    <p class="line mono" data-selectable aria-label={t('sent-request')}>
      <MethodBadge method={view.sent.method} />
      <span data-testid="sent-url" class="url">{view.sent.url}</span>
      <span class="version">{view.sent.version}</span>
    </p>
    <div data-selectable>
      <Table>
        <thead>
          <tr>
            <th>{t('sent-header')}</th>
            <th>{t('sent-value')}</th>
            <th class="origin">{t('sent-origin')}</th>
          </tr>
        </thead>
        <tbody>
          {#each view.sent.headers as { name, value, origin }, i (i)}
            <tr data-testid="sent-header-row">
              <td class="mono">{name}</td>
              <td class="mono value">{value}</td>
              <td class="dim" data-testid="sent-header-origin">{originLabel(origin)}</td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </div>
  {/if}
  <div class="actions">
    <Button testid="sent-copy-curl" onclick={() => executeCommand('copy-curl')}>{t('sent-copy-curl')}</Button>
    <Button testid="sent-snippet" onclick={() => executeCommand('request-code')}>{t('sent-snippet')}</Button>
  </div>
</div>

<style>
  .line {
    display: flex;
    gap: var(--s2);
    align-items: baseline;
    margin: 0;
    padding: var(--s2) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .url,
  .value {
    overflow-wrap: anywhere;
  }
  .version {
    color: var(--fg-2);
  }
  /* The source label is short; it keeps one line at the end of its row. */
  .origin {
    inline-size: calc(var(--s8) * 3.5);
  }
  .actions {
    display: flex;
    gap: var(--s2);
    padding: var(--s3);
  }
</style>
