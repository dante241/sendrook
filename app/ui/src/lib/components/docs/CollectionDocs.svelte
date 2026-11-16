<script lang="ts">
  import type { DocsEntry_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import DescriptionEditor from './DescriptionEditor.svelte';
  import MarkdownView from './MarkdownView.svelte';

  // Read-only docs of one collection: its (editable) description, then every folder and request in tree
  // order, fetched a page at a time. Descriptions are the saved ones; `unsaved` marks requests whose
  // open tab holds an edited description.
  let {
    collectionId,
    unsaved,
    onopenrequest,
    onopenexample,
  }: {
    collectionId: string;
    unsaved: Set<string>;
    onopenrequest: (id: string) => void;
    onopenexample: (id: string) => void;
  } = $props();

  const PAGE = 500;
  /** Deepest indent shown; deeper items line up with it. */
  const MAX_DEPTH = 4;

  let entries = $state<DocsEntry_Serialize[]>([]);
  let next = $state<number | null>(null);
  let loaded = $state(false);
  let loading = $state(false);
  let name = $state('');
  let description = $state('');
  const depths = new Map<string, number>();

  const items = $derived(entries.filter((e) => e.kind !== 'Collection'));
  const empty = $derived(loaded && next === null && items.length === 0 && !description.trim());

  async function load(id: string, cursor: number | null) {
    loading = true;
    try {
      const page = await ipc.call('collection_docs', { id, cursor, count: PAGE });
      if (id !== collectionId) return;
      for (const e of page.entries) {
        if (e.kind === 'Collection') {
          name = e.name;
          description = e.description;
          depths.set(e.id, 0);
        } else {
          depths.set(e.id, (e.parent ? (depths.get(e.parent) ?? 0) : 0) + 1);
        }
      }
      entries = cursor === null ? page.entries : [...entries, ...page.entries];
      next = page.next ?? null;
      loaded = true;
    } catch (e) {
      toasts.error(errorInfo(e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    const id = collectionId;
    depths.clear();
    entries = [];
    next = null;
    loaded = false;
    name = '';
    description = '';
    load(id, null);
  });

  async function saveDescription() {
    await ipc.call('item_set_description', { id: collectionId, value: description });
  }

  const depth = (id: string) => Math.min(depths.get(id) ?? 1, MAX_DEPTH);
</script>

<article class="docs" data-testid="collection-docs" aria-busy={loading}>
  <header>
    <h2>{name || t('docs-collection-title')}</h2>
  </header>
  <DescriptionEditor value={description} onchange={(v) => (description = v)} onsave={saveDescription} />

  {#if empty}
    <p class="empty" data-testid="docs-empty">{t('docs-collection-empty')}</p>
  {/if}

  {#each items as entry (entry.id)}
    {#if entry.kind === 'Request'}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <!-- The whole card opens the request for the mouse; the name button is the keyboard path. -->
      <section
        class="entry request"
        data-testid="docs-entry"
        data-kind="request"
        data-id={entry.id}
        data-depth={depth(entry.id)}
        onclick={() => onopenrequest(entry.id)}
      >
        <h3>
          <span class="method">{entry.method}</span>
          <button type="button" class="name" onclick={(e) => (e.stopPropagation(), onopenrequest(entry.id))}>
            {entry.name}
          </button>
          {#if unsaved.has(entry.id)}
            <span class="unsaved" data-testid="docs-unsaved">{t('docs-unsaved')}</span>
          {/if}
        </h3>
        <code class="url">{entry.url}</code>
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
                  onclick={(e) => (e.stopPropagation(), onopenexample(ex.id))}
                >
                  <span class="status">{ex.status}</span>
                  <span>{ex.name}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else}
      <section class="entry folder" data-testid="docs-entry" data-kind="folder" data-id={entry.id} data-depth={depth(entry.id)}>
        <h3>{entry.name}</h3>
        {#if entry.description.trim()}
          <MarkdownView source={entry.description} />
        {/if}
      </section>
    {/if}
  {/each}

  {#if next !== null}
    <button type="button" class="more" data-testid="docs-more" disabled={loading} onclick={() => load(collectionId, next)}>
      {t('docs-more')}
    </button>
  {/if}
</article>

<style>
  .docs {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-6);
    overflow: auto;
    block-size: 100%;
  }
  h2 {
    margin: 0;
    font-size: var(--font-size-large);
    font-weight: var(--font-weight-semibold);
  }
  .empty {
    margin: 0;
    color: var(--color-text-muted);
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-block-start: var(--space-4);
    border-block-start: var(--border-width) solid var(--color-border);
  }
  .entry[data-depth='2'] {
    padding-inline-start: var(--indent-step);
  }
  .entry[data-depth='3'] {
    padding-inline-start: calc(var(--indent-step) * 2);
  }
  .entry[data-depth='4'] {
    padding-inline-start: calc(var(--indent-step) * 3);
  }
  h3 {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
  }
  .folder h3 {
    color: var(--color-text-muted);
  }
  .method {
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    color: var(--color-method-other);
  }
  .name {
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: var(--color-text);
  }
  .name:hover {
    color: var(--color-link);
  }
  .unsaved {
    font-size: var(--font-size-small);
    font-weight: var(--font-weight-regular);
    color: var(--color-text-muted);
  }
  .url {
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  .examples {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .examples button {
    display: inline-flex;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    font-size: var(--font-size-small);
    color: var(--color-text);
    background: var(--color-surface-2);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-sm);
  }
  .status {
    font-family: var(--font-mono);
    color: var(--color-text-muted);
  }
  .more {
    align-self: flex-start;
  }
</style>
