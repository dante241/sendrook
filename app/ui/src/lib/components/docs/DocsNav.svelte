<script lang="ts">
  import { t } from '../../i18n';
  import Icon from '../../ui/Icon.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import { MAX_DEPTH, depthOf, docs, docsPage, docsTitle } from './docs-view';

  // The window sidebar of the docs view: the collection, its Overview, then every folder, request and
  // saved example in tree order. A folder or request shows its page; an example opens in its request.
  let { onopenexample }: { onopenexample: (id: string, requestId: string) => void } = $props();

  const title = $derived(docsTitle($docs));
  const current = $derived($docsPage);
</script>

<nav class="docs-nav edge-scroll" data-testid="docs-nav" aria-label={t('docs-nav-label')}>
  <div class="sec" title={title}><span class="label">{title}</span></div>
  <button type="button" class={['row', current === null && 'on']} aria-current={current === null} onclick={() => docsPage.set(null)}>
    <Icon name="file-text" />
    <span class="label">{t('docs-overview')}</span>
  </button>
  {#each $docs.items as entry (entry.id)}
    {@const depth = depthOf($docs, entry.id)}
    <button
      type="button"
      class={['row', current === entry.id && 'on']}
      aria-current={current === entry.id}
      data-testid="docs-nav-item"
      data-id={entry.id}
      data-depth={depth}
      onclick={() => docsPage.set(entry.id)}
    >
      {#if entry.kind === 'Request'}
        <MethodBadge method={entry.method ?? ''} />
      {:else}
        <Icon name="folder" />
      {/if}
      <span class="label">{entry.name}</span>
      {#if entry.examples.length}
        <span class="dim">{t('docs-nav-examples', { count: entry.examples.length })}</span>
      {/if}
    </button>
    {#each entry.examples as ex (ex.id)}
      <button
        type="button"
        class="row example"
        data-testid="docs-nav-example"
        data-id={ex.id}
        data-depth={Math.min(depth + 1, MAX_DEPTH)}
        onclick={() => onopenexample(ex.id, ex.request_id)}
      >
        <Icon name="bookmark" size={12} />
        <span class="label">{ex.status} {ex.name}</span>
      </button>
    {/each}
  {/each}
</nav>

<style>
  .docs-nav {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    overflow-y: scroll;
    padding: 0 0 0 calc(var(--s1) * 2.5);
  }
  .sec {
    min-inline-size: 0;
  }
  .row {
    flex: none;
  }
  .label {
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .row[data-depth='1'] {
    padding-inline-start: var(--s6);
  }
  .row[data-depth='2'] {
    padding-inline-start: calc(var(--s1) * 10);
  }
  .row[data-depth='3'] {
    padding-inline-start: calc(var(--s1) * 10 + var(--indent));
  }
  .row[data-depth='4'] {
    padding-inline-start: calc(var(--s1) * 10 + var(--indent) * 2);
  }
  .example {
    color: var(--fg-2);
  }
</style>
