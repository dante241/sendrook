<script lang="ts">
  import type { DocOperation_Serialize, SpecDoc_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { current, reveal, view } from '../../stores/apidesign';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import Table from '../../ui/Table.svelte';
  import Tag from '../../ui/Tag.svelte';
  import MarkdownView from '../docs/MarkdownView.svelte';

  // The Docs Preview of the open spec (`current` of the shared store), as the engine's `spec_doc`
  // reads its text: title, version, description and servers, then the operations by tag with their
  // parameters, request body and responses. The text is read when the preview opens and again 300 ms
  // after it last changed; a text the engine cannot read shows the unavailable state. "Show in
  // Editor" switches back to the editor with the cursor on the operation's line.
  const DEBOUNCE_MS = 300;

  let doc = $state<SpecDoc_Serialize | null>(null);
  let failed = $state(false);
  let loading = $state(false);
  let latest = 0;
  let first = true;

  async function load(text: string): Promise<void> {
    const ticket = ++latest;
    loading = true;
    try {
      const out = await ipc.call('spec_doc', { text });
      if (ticket === latest) (doc = out), (failed = false);
    } catch {
      if (ticket === latest) failed = true;
    } finally {
      if (ticket === latest) loading = false;
    }
  }

  $effect(() => {
    const text = $current?.text;
    if (text === undefined) return;
    if (first) {
      first = false;
      void load(text);
      return;
    }
    const timer = setTimeout(() => void load(text), DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  function show(op: DocOperation_Serialize): void {
    view.set('editor');
    reveal(op.line, 1);
  }
</script>

<article class="spec-docs" data-testid="spec-docs" aria-label={t('apidesign-view-docs')} aria-busy={loading}>
  {#if failed}
    <Empty tone="error" data-testid="spec-doc-empty">{t('apidesign-docs-unavailable')}</Empty>
  {:else if doc}
    <header class="intro">
      <h1 data-testid="spec-doc-title" data-selectable>
        <span>{doc.title}</span>
        {#if doc.version}
          <span class="version" title={t('apidesign-docs-version', { version: doc.version })}><Tag>{doc.version}</Tag></span>
        {/if}
      </h1>
      {#if doc.description.trim()}
        <MarkdownView source={doc.description} />
      {/if}
      {#if doc.servers.length}
        <section class="servers" aria-label={t('apidesign-docs-servers')}>
          <h2 class="h2">{t('apidesign-docs-servers')}</h2>
          <ul>
            {#each doc.servers as server, i (i)}
              <li data-testid="spec-doc-server">
                <code class="mono" data-selectable>{server.url}</code>
                {#if server.description}<span class="cap">{server.description}</span>{/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    </header>

    {#each doc.tags as tag, i (i)}
      <section class="tag-group" data-testid="spec-doc-tag" data-name={tag.name}>
        <h2 class="group-name">{tag.name || t('apidesign-docs-untagged')}</h2>
        {#if tag.description.trim()}
          <MarkdownView source={tag.description} />
        {/if}
        {#each tag.operations as op (op.key)}
          <section class="op" data-testid="spec-doc-op" data-key={op.key}>
            <div class="op-head">
              <MethodBadge method={op.method} />
              <code class="path mono" data-selectable title={op.path}>{op.path}</code>
              <span class="summary" class:deprecated={op.deprecated}>{op.summary}</span>
              {#if op.deprecated}<Tag tone="warn">{t('apidesign-docs-deprecated')}</Tag>{/if}
              <span class="sp"></span>
              <Button
                size="sm"
                testid="spec-doc-show"
                aria-label={t('apidesign-docs-show-label', { method: op.method, path: op.path })}
                onclick={() => show(op)}
              >
                {t('apidesign-docs-show')}
              </Button>
            </div>
            {#if op.description.trim()}
              <MarkdownView source={op.description} />
            {/if}
            {#if op.params.length}
              <h3 class="cap label">{t('apidesign-docs-parameters')}</h3>
              <div class="frame">
                <Table testid="spec-doc-param" aria-label={t('apidesign-docs-parameters')}>
                  <thead>
                    <tr>
                      <th>{t('apidesign-docs-param-name')}</th>
                      <th>{t('apidesign-docs-param-in')}</th>
                      <th>{t('apidesign-docs-param-type')}</th>
                      <th>{t('apidesign-docs-param-required')}</th>
                      <th>{t('apidesign-docs-param-description')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each op.params as param, j (j)}
                      <tr data-name={param.name} data-required={param.required}>
                        <td class="mono">{param.name}</td>
                        <td>{param.location}</td>
                        <td class="mono">{param.schema}</td>
                        <td>{t(param.required ? 'apidesign-docs-param-required-yes' : 'apidesign-docs-param-required-no')}</td>
                        <td>{param.description}</td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              </div>
            {/if}
            {#if op.body}
              <h3 class="cap label">{t('apidesign-docs-request-body')}</h3>
              <div class="box example">
                <span class="cap">{op.body.media}</span>
                {#if op.body.example}<pre class="code">{op.body.example}</pre>{/if}
              </div>
            {/if}
            {#if op.responses.length}
              <h3 class="cap label">{t('apidesign-docs-responses')}</h3>
              <div class="frame">
                <Table testid="spec-doc-response" aria-label={t('apidesign-docs-responses')}>
                  <thead>
                    <tr>
                      <th>{t('apidesign-docs-response-status')}</th>
                      <th>{t('apidesign-docs-response-description')}</th>
                      <th>{t('apidesign-docs-response-media')}</th>
                      <th>{t('apidesign-docs-response-example')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each op.responses as response, j (j)}
                      <tr data-status={response.status}>
                        <td class="mono">{response.status}</td>
                        <td>{response.description}</td>
                        <td class="mono">{response.media}</td>
                        <td>{#if response.example}<pre class="code">{response.example}</pre>{/if}</td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              </div>
            {/if}
          </section>
        {/each}
      </section>
    {:else}
      <Empty>{t('apidesign-docs-none')}</Empty>
    {/each}
  {/if}
</article>

<style>
  .spec-docs {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 7);
    min-block-size: 0;
    padding: calc(var(--s1) * 7) calc(var(--s1) * 10);
    overflow: auto;
  }
  .intro,
  .tag-group {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    max-inline-size: calc(var(--s1) * 215);
  }
  .intro :global(.markdown p) {
    line-height: var(--lh-prose);
  }
  h1 {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    margin: 0;
    font-size: var(--fs-title1);
    font-weight: var(--fw-bold);
    text-wrap: balance;
  }
  .version {
    display: inline-flex;
    font-size: var(--fs-small);
    font-weight: var(--fw-regular);
  }
  .servers ul {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    margin: var(--s15) 0 0;
    padding: 0;
    list-style: none;
  }
  .servers li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--s2);
    overflow-wrap: anywhere;
  }
  .group-name {
    margin: 0;
    padding-block-end: var(--s15);
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .op {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    padding-block: var(--s2) var(--s3);
  }
  .op + .op {
    padding-block-start: var(--s4);
    border-block-start: var(--hairline) solid var(--sep-soft);
  }
  .op-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    min-inline-size: 0;
  }
  .path {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }
  .summary {
    color: var(--fg-2);
  }
  .summary.deprecated {
    text-decoration: line-through;
  }
  .label {
    margin: var(--s1) 0 0;
    font-weight: var(--fw-semibold);
  }
  .frame {
    border-radius: var(--r-sm);
    overflow: auto;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .example {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    padding: var(--s2) var(--s3);
  }
  pre {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
