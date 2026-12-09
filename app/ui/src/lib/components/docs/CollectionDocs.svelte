<script lang="ts">
  import { save } from '@tauri-apps/plugin-dialog';
  import type { DocsEntry_Serialize, ExportFormat } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import { statusTone } from '../examples/status-tone';
  import DescriptionEditor from './DescriptionEditor.svelte';
  import MarkdownView from './MarkdownView.svelte';

  // The docs screen of one collection: a navigation column (Overview, then every folder, request and
  // example in tree order), a toolbar with the Edit / Preview switch of the collection description and
  // Export, and the docs themselves fetched a page at a time. Descriptions are the saved ones; `unsaved`
  // marks requests whose open tab holds an edited description.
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
  /** Export target: the engine's `ExportFormat` value for Postman v2.1. */
  const FORMAT: ExportFormat = 'postman';
  /** Deepest indent shown; deeper items line up with it. */
  const MAX_DEPTH = 4;

  let entries = $state<DocsEntry_Serialize[]>([]);
  let next = $state<number | null>(null);
  let loaded = $state(false);
  let loading = $state(false);
  let name = $state('');
  let description = $state('');
  let editing = $state(false);
  /** Entry picked in the navigation column; null is the Overview. */
  let current = $state<string | null>(null);
  let article: HTMLElement;
  const depths = new Map<string, number>();

  const items = $derived(entries.filter((e) => e.kind !== 'Collection'));
  const empty = $derived(loaded && next === null && items.length === 0 && !description.trim());
  const title = $derived(name || t('docs-collection-title'));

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
      notify.error(errorInfo(e));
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
    editing = false;
    current = null;
    load(id, null);
  });

  async function saveDescription() {
    await ipc.call('item_set_description', { id: collectionId, value: description });
  }

  /** File name stem of the export: the collection name in lower case, runs of other characters as `-`. */
  function fileStem(text: string): string {
    return text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-+|-+$/g, '') || 'collection';
  }

  /** Asks where to save, then the engine writes the collection as a Postman v2.1 file. */
  async function exportCollection() {
    try {
      const path = await save({ defaultPath: `${fileStem(title)}.postman_collection.json` });
      if (!path) return;
      const saved = await ipc.call('collection_export', { id: collectionId, format: FORMAT, path });
      notify.status('export-postman-done', { warnings: saved.warnings.length });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Shows `id` (null: the Overview) at the top of the docs. */
  function show(id: string | null) {
    current = id;
    if (id === null) article.scrollTo?.({ top: 0 });
    else article.querySelector(`[data-testid="docs-entry"][data-id="${CSS.escape(id)}"]`)?.scrollIntoView?.({ block: 'start' });
  }

  const depth = (id: string) => Math.min(depths.get(id) ?? 1, MAX_DEPTH);
</script>

<div class="docs-view" data-testid="docs-view" role="region" aria-label={title}>
  <nav class="docs-nav" data-testid="docs-nav" aria-label={t('docs-nav-label')}>
    <div class="sec" title={title}>{title}</div>
    <button type="button" class="row" class:on={current === null} aria-current={current === null} onclick={() => show(null)}>
      <Icon name="layers" />
      <span class="label">{t('docs-overview')}</span>
    </button>
    {#each items as entry (entry.id)}
      <button
        type="button"
        class="row"
        class:on={current === entry.id}
        aria-current={current === entry.id}
        data-testid="docs-nav-item"
        data-id={entry.id}
        data-depth={depth(entry.id)}
        onclick={() => show(entry.id)}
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
          data-depth={Math.min(depth(entry.id) + 1, MAX_DEPTH)}
          onclick={() => onopenexample(ex.id)}
        >
          <Icon name="bookmark" size={12} />
          <span class="label">{ex.status} {ex.name}</span>
        </button>
      {/each}
    {/each}
  </nav>

  <section class="main">
    <header class="tbar">
      <span class="title"><b>{title}</b><span>{t('docs-subtitle')}</span></span>
      <span class="sp"></span>
      <Segmented
        testid="docs-mode"
        label={t('docs-description-mode')}
        options={[
          { value: 'edit', labelKey: 'docs-description-edit', testid: 'docs-mode-edit' },
          { value: 'preview', labelKey: 'docs-description-preview', testid: 'docs-mode-preview' },
        ]}
        bind:value={() => (editing ? 'edit' : 'preview'), (mode) => (editing = mode === 'edit')}
      />
      <span class="vsep"></span>
      <button type="button" class="tb lbl" data-testid="docs-export" onclick={exportCollection}>
        <Icon name="share" />
        {t('docs-export')}
      </button>
    </header>

    <article class="docs" data-testid="collection-docs" aria-busy={loading} bind:this={article}>
      <h1 data-selectable>{title}</h1>
      <DescriptionEditor value={description} modes={false} bind:editing onchange={(v) => (description = v)} onsave={saveDescription} />

      {#if empty}
        <Empty data-testid="docs-empty">{t('docs-collection-empty')}</Empty>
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
                      onclick={(e) => (e.stopPropagation(), onopenexample(ex.id))}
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
          <section class="entry folder" data-testid="docs-entry" data-kind="folder" data-id={entry.id} data-depth={depth(entry.id)}>
            <h3><Icon name="folder" />{entry.name}</h3>
            {#if entry.description.trim()}
              <MarkdownView source={entry.description} />
            {/if}
          </section>
        {/if}
      {/each}

      {#if next !== null}
        <button type="button" class="btn more" data-testid="docs-more" disabled={loading} onclick={() => load(collectionId, next)}>
          {t('docs-more')}
        </button>
      {/if}
    </article>
  </section>
</div>

<style>
  .docs-view {
    display: flex;
    block-size: 100%;
    min-block-size: 0;
  }
  .docs-nav {
    flex: none;
    inline-size: var(--w-sidebar);
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    padding: 0 var(--s2) var(--s2);
    overflow: auto;
    background: var(--bg-2);
    border-inline-end: var(--hairline) solid var(--sep);
  }
  .docs-nav .sec {
    padding-inline-start: var(--s2);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .docs-nav .row {
    flex: none;
  }
  .docs-nav .label {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .docs-nav .row[data-depth='1'] {
    padding-inline-start: var(--s5);
  }
  .docs-nav .row[data-depth='2'] {
    padding-inline-start: calc(var(--s5) + var(--indent));
  }
  .docs-nav .row[data-depth='3'] {
    padding-inline-start: calc(var(--s5) + var(--indent) * 2);
  }
  .docs-nav .row[data-depth='4'] {
    padding-inline-start: calc(var(--s5) + var(--indent) * 3);
  }
  .docs-nav .example {
    color: var(--fg-2);
  }
  .main {
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .docs {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    max-inline-size: calc(var(--s8) * 27);
    padding: var(--s6) var(--s8);
    overflow: auto;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
    padding-block-start: var(--s3);
    border-block-start: var(--hairline) solid var(--sep);
  }
  .entry[data-depth='2'] {
    padding-inline-start: var(--indent);
  }
  .entry[data-depth='3'] {
    padding-inline-start: calc(var(--indent) * 2);
  }
  .entry[data-depth='4'] {
    padding-inline-start: calc(var(--indent) * 3);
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
