<script lang="ts">
  import type { DocsEntry_Serialize, DocsExample_Serialize } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { ipc } from '../../ipc';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import Table from '../../ui/Table.svelte';
  import { statusTone } from '../examples/status-tone';
  import DescriptionEditor from './DescriptionEditor.svelte';
  import MarkdownView from './MarkdownView.svelte';
  import { depthOf, docs, docsEditing, docsPage, docsTitle, endpointPath, jsonParts, loadDocs, openDocs, summaryOf } from './docs-view';

  // The content area of the docs view of one collection. The Overview: the collection description
  // (edited through the toolbar switch), the endpoints table of its requests, and the first saved
  // examples of each request with the start of their body. The page of a folder or request picked in
  // the navigation: that entry and everything under it, with method, URL, description and examples.
  // Descriptions are the saved ones; `unsaved` marks requests whose open tab holds an edited one.
  let {
    collectionId,
    unsaved,
    onopenrequest,
    onopenexample,
  }: {
    collectionId: string;
    unsaved: Set<string>;
    onopenrequest: (id: string) => void;
    onopenexample: (id: string, requestId: string) => void;
  } = $props();

  /** Example cards per request on the Overview; the rest are in the navigation. */
  const OVERVIEW_EXAMPLES = 2;
  /** Body lines an example card shows. */
  const PREVIEW_LINES = 6;

  let article = $state<HTMLElement>();

  $effect(() => {
    void openDocs(collectionId);
  });

  const data = $derived($docs);
  const title = $derived(docsTitle(data));
  const page = $derived($docsPage);
  const requests = $derived(data.items.filter((e) => e.kind === 'Request'));
  const withExamples = $derived(requests.filter((e) => e.examples.length > 0));
  const empty = $derived(data.loaded && data.next === null && data.items.length === 0 && !data.description.trim());
  /** The picked entry and the entries under it (they follow it in tree order, deeper). */
  const shown = $derived.by(() => {
    const at = data.items.findIndex((e) => e.id === page);
    if (at < 0) return [];
    const depth = depthOf(data, data.items[at].id);
    const end = data.items.findIndex((e, i) => i > at && depthOf(data, e.id) <= depth);
    return data.items.slice(at, end < 0 ? undefined : end);
  });
  const dateFormat = $derived(new Intl.DateTimeFormat(currentLang(), { month: 'short', day: 'numeric' }));
  /** The footnote around the first example's file name (shown in the code font). */
  const stored = $derived.by(() => {
    const file = withExamples[0]?.examples[0]?.file.split('/').at(-1);
    if (!file) return null;
    const [before, after = ''] = t('docs-examples-stored', { file: '\u0001' }).split('\u0001');
    return { before, file, after };
  });

  // A new page starts at its top.
  $effect(() => {
    void page;
    article?.scrollTo?.({ top: 0 });
  });

  async function saveDescription() {
    await ipc.call('item_set_description', { id: collectionId, value: $docs.description });
  }

  const lines = (ex: DocsExample_Serialize) => ex.preview.split('\n').slice(0, PREVIEW_LINES);
  const saved = (ex: DocsExample_Serialize) =>
    ex.saved_unix_ms === null ? '' : t('docs-example-saved', { date: dateFormat.format(new Date(ex.saved_unix_ms)) });
</script>

{#snippet entryPage(entry: DocsEntry_Serialize)}
  {#if entry.kind === 'Request'}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <!-- The whole card opens the request for the mouse; the name button is the keyboard path. -->
    <section
      class="entry request"
      data-testid="docs-entry"
      data-kind="request"
      data-id={entry.id}
      data-depth={depthOf(data, entry.id)}
      onclick={() => onopenrequest(entry.id)}
    >
      <h3>
        <MethodBadge method={entry.method ?? ''} />
        <button
          type="button"
          class="name"
          aria-label={t('docs-open-request', { name: entry.name })}
          onclick={(e) => (e.stopPropagation(), onopenrequest(entry.id))}
        >
          {entry.name}
        </button>
        {#if unsaved.has(entry.id)}
          <span class="unsaved" data-testid="docs-unsaved">{t('docs-unsaved')}</span>
        {/if}
      </h3>
      <code class="url" data-selectable>{entry.url}</code>
      {#if entry.description.trim()}
        <MarkdownView source={entry.description} />
      {/if}
      {#if entry.examples.length}
        <ul class="examples" aria-label={t('docs-examples-title')}>
          {#each entry.examples as ex (ex.id)}
            <li>
              <button
                type="button"
                data-testid="docs-example"
                data-id={ex.id}
                onclick={(e) => (e.stopPropagation(), onopenexample(ex.id, ex.request_id))}
              >
                <StatusPill tone={statusTone(ex.status)}>{ex.status}</StatusPill>
                <span>{ex.name}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {:else}
    <section class="entry folder" data-testid="docs-entry" data-kind="folder" data-id={entry.id} data-depth={depthOf(data, entry.id)}>
      <h3><Icon name="folder" />{entry.name}</h3>
      {#if entry.description.trim()}
        <MarkdownView source={entry.description} />
      {/if}
    </section>
  {/if}
{/snippet}

<article class="docs" data-testid="collection-docs" aria-label={title} aria-busy={data.loading} bind:this={article}>
  {#if page === null}
    <h1 data-selectable>{title}</h1>
    <div class="overview">
      <DescriptionEditor
        value={data.description}
        modes={false}
        bind:editing={() => $docsEditing, (v) => docsEditing.set(v)}
        onchange={(v) => docs.update((d) => ({ ...d, description: v }))}
        onsave={saveDescription}
      />
    </div>

    {#if empty}
      <Empty data-testid="docs-empty">{t('docs-collection-empty')}</Empty>
    {/if}

    {#if requests.length}
      <h2 class="h2 head">{t('docs-endpoints')}</h2>
      <div class="frame">
        <Table testid="docs-endpoints" aria-label={t('docs-endpoints')}>
          <thead>
            <tr><th class="method">{t('docs-col-method')}</th><th>{t('docs-col-path')}</th><th>{t('docs-col-summary')}</th></tr>
          </thead>
          <tbody>
            {#each requests as entry (entry.id)}
              <tr data-id={entry.id}>
                <td><MethodBadge method={entry.method ?? ''} /></td>
                <td class="mono" title={entry.url ?? ''}>{endpointPath(entry.url ?? '')}</td>
                <td>{summaryOf(entry.description)}</td>
              </tr>
            {/each}
          </tbody>
        </Table>
      </div>
    {/if}

    {#each withExamples as entry (entry.id)}
      <h2 class="h2 head">{t('docs-request-examples', { name: entry.name })}</h2>
      <div class="cards">
        {#each entry.examples.slice(0, OVERVIEW_EXAMPLES) as ex (ex.id)}
          <button type="button" class="box card" data-testid="docs-overview-example" data-id={ex.id} onclick={() => onopenexample(ex.id, ex.request_id)}>
            <span class="bar">
              <span class={['st', statusTone(ex.status)]}>{ex.status} {ex.reason}</span>
              <span class="sp"></span>
              <span class="cap">{saved(ex)}</span>
            </span>
            <span class="code">
              {#each lines(ex) as line, i (i)}
                <span class="cl"><span class="no">{i + 1}</span><span>{#each jsonParts(line) as part, j (j)}{#if part.cls}<span class={part.cls}>{part.text}</span>{:else}{part.text}{/if}{/each}</span></span>
              {/each}
            </span>
          </button>
        {/each}
      </div>
    {/each}
    {#if stored}
      <p class="cap">{stored.before}<span class="mono">{stored.file}</span>{stored.after}</p>
    {/if}

    {#if data.next !== null}
      <button type="button" class="btn more" data-testid="docs-more" disabled={data.loading} onclick={() => loadDocs(collectionId, data.next)}>
        {t('docs-more')}
      </button>
    {/if}
  {:else}
    {#each shown as entry (entry.id)}
      {@render entryPage(entry)}
    {/each}
  {/if}
</article>

<style>
  .docs {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
    min-block-size: 0;
    max-inline-size: calc(var(--s1) * 215);
    padding: calc(var(--s1) * 7) calc(var(--s1) * 10);
    overflow: auto;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-title1);
    font-weight: var(--fw-bold);
  }
  .overview :global(.markdown p) {
    line-height: var(--lh-prose);
  }
  .overview :global(.markdown > :last-child) {
    margin-block-end: 0;
  }
  .head {
    margin-block-start: var(--s2);
  }
  .frame {
    border-radius: var(--r-sm);
    overflow: hidden;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .method {
    inline-size: calc(var(--s1) * 15);
  }
  .cards {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s3);
  }
  .card {
    flex: 1 1 calc(var(--s1) * 75);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
    border: none;
    font: inherit;
    color: inherit;
    text-align: start;
  }
  .card .bar {
    block-size: calc(var(--s1) * 7.5);
  }
  .card .code {
    display: block;
    padding: var(--s2) 0;
  }
  .cap {
    margin: 0;
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
    padding-block-start: var(--s3);
    border-block-start: var(--hairline) solid var(--sep);
  }
  .entry:first-child {
    padding-block-start: 0;
    border-block-start: none;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .folder h3 {
    color: var(--fg-2);
  }
  .name {
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: var(--fg);
  }
  .name:hover {
    color: var(--link);
  }
  .unsaved {
    font-size: var(--fs-small);
    font-weight: var(--fw-regular);
    color: var(--fg-2);
  }
  .url {
    font-family: var(--mono);
    font-size: var(--fs-mono);
    color: var(--fg-2);
    overflow-wrap: anywhere;
  }
  .examples {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .examples button {
    display: inline-flex;
    align-items: center;
    gap: var(--s15);
    padding: var(--s1) var(--s2);
    font-size: var(--fs-small);
    color: var(--fg);
    background: var(--bg-2);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    transition: background var(--fast) var(--ease);
  }
  .examples button:hover {
    background: var(--fill-1);
  }
  .more {
    align-self: flex-start;
  }
</style>
