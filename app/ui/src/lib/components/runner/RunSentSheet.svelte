<script lang="ts">
  // The request a run actually sent, as kept in its report: the final request line and every header as
  // written on the wire with where it came from. Secrets are already masked (`***`); a run keeps no body.
  import type { SentRequest } from '../../bindings';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';
  import { originLabel } from '../sent/origin';
  import { requestKindOf, workspace } from '../../stores/workspace';

  let { sent, requestId, onclose }: { sent: SentRequest; requestId: string; onclose: () => void } = $props();
</script>

<Sheet titleKey="runner-sent-title" width="table" flush testid="runner-sent-sheet" {onclose}>
  <p class="line mono" data-selectable>
    <MethodBadge method={sent.method} kind={requestKindOf($workspace.tree, requestId)} inline />
    <span class="url">{sent.url}</span>
    <span class="dim">{sent.version}</span>
  </p>
  <div data-selectable>
    <Table>
      <thead>
        <tr>
          <th>{t('sent-header')}</th>
          <th>{t('sent-value')}</th>
          <th>{t('sent-origin')}</th>
        </tr>
      </thead>
      <tbody>
        {#each sent.headers as { name, value, origin }, i (i)}
          <tr>
            <td class="mono">{name}</td>
            <td class="mono url">{value}</td>
            <td class="dim">{originLabel(origin)}</td>
          </tr>
        {/each}
      </tbody>
    </Table>
  </div>
  <p class="cap body-note">{t('runner-sent-no-body')}</p>
  {#snippet footer()}
    <Button variant="default" narrow onclick={onclose}>{t('runner-sent-close')}</Button>
  {/snippet}
</Sheet>

<style>
  .line {
    margin: 0;
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-block-end: var(--hairline) solid var(--sep-soft);
  }
  .url {
    overflow-wrap: anywhere;
  }
  .dim {
    color: var(--fg-2);
  }
  .body-note {
    margin: 0;
    padding: var(--s2) var(--s3);
  }
</style>
