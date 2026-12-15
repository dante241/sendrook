<script lang="ts">
  // A template selected in the Extensions window: its name, kind, path and workspace in the toolbar with
  // Rename… (asks the new name) and Delete (after an alert); under it a read-only preview. A request
  // template shows its method, URL, headers and body; a snippet its description, a Headers card and a
  // Body card (each only when it has some).
  import type { Body, KeyValue, TemplateContent, TemplateInfo } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { deleteTemplate, renameTemplate } from '../../stores/extensions';
  import { notify } from '../../stores/notify';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import PromptDialog from '../../ui/PromptDialog.svelte';

  let { info, workspace }: { info: TemplateInfo; workspace: string } = $props();

  let content = $state<TemplateContent | null>(null);
  let renaming = $state(false);
  let deleting = $state(false);
  /** Number of the latest read sent; an older one answering late is dropped. */
  let reads = 0;

  // The template's content, read again whenever another one is shown.
  $effect(() => {
    const path = info.path;
    const read = ++reads;
    content = null;
    ipc
      .call('template_read', { path })
      .then((c) => read === reads && (content = c))
      .catch((e: unknown) => read === reads && notify.error(errorInfo(e)));
  });

  const headers = $derived<KeyValue[]>(
    content?.kind === 'request' ? (content.request.headers ?? []) : content?.kind === 'snippet' ? (content.snippet.headers ?? []) : [],
  );
  const body = $derived(content?.kind === 'request' ? bodyText(content.request.body) : content?.kind === 'snippet' ? (content.snippet.body ?? null) : null);
  const description = $derived(content?.kind === 'snippet' ? (content.snippet.description ?? null) : null);

  /** The body as text: raw text, a GraphQL query, a file path, or one `name=value` line per field. */
  function bodyText(b: Body | undefined): string | null {
    if (!b) return null;
    switch (b.type) {
      case 'raw':
        return b.text || null;
      case 'graphql':
        return b.query || null;
      case 'binary':
        return b.path || null;
      case 'form_urlencoded':
        return b.fields.map((f) => `${f.key}=${f.value}`).join('\n') || null;
      case 'multipart':
        return b.parts.map((p) => p.name).join('\n') || null;
      default:
        return null;
    }
  }

  function rename(name: string) {
    renaming = false;
    if (name !== info.name) void renameTemplate(info.path, name);
  }

  function confirmDelete() {
    deleting = false;
    void deleteTemplate(info.path);
  }
</script>

<header class="tbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>
    <b data-testid="ext-toolbar-title">{info.name}</b>
    <span data-testid="ext-toolbar-subtitle">{t('extensions-template-subtitle', { kind: info.kind, path: info.path, workspace })}</span>
  </span>
  <span class="sp" data-tauri-drag-region></span>
  <Button testid="ext-template-rename" onclick={() => (renaming = true)}>{t('extensions-template-rename')}</Button>
  <Button testid="ext-template-delete" onclick={() => (deleting = true)}>{t('extensions-template-delete')}</Button>
</header>

<div class="body" data-testid="ext-template-preview">
  {#if info.kind === 'request'}
    <Card>
      <div class="line">
        {#if info.method}<MethodBadge method={info.method} kind={info.request_kind ?? 'http'} inline />{/if}
        <span class="mono url">{info.url ?? ''}</span>
      </div>
    </Card>
  {:else if description}
    <p class="desc">{description}</p>
  {/if}
  {#if headers.length}
    <section class="group">
      <b class="grp-t">{t('extensions-template-headers')}</b>
      <Card>
        {#each headers as h, i (i)}
          <FormRow compact label={h.key}><span class="mono val">{h.value}</span></FormRow>
        {/each}
      </Card>
    </section>
  {/if}
  {#if body}
    <section class="group">
      <b class="grp-t">{t('extensions-template-body')}</b>
      <Card><pre class="mono code">{body}</pre></Card>
    </section>
  {/if}
</div>

<PromptDialog
  open={renaming}
  value={info.name}
  titleKey="extensions-template-rename-title"
  labelKey="extensions-template-name"
  okKey="extensions-template-rename-ok"
  cancelKey="extensions-cancel"
  onsubmit={rename}
  oncancel={() => (renaming = false)}
/>

{#if deleting}
  <Alert
    testid="ext-template-delete-alert"
    titleKey="extensions-template-delete-title"
    title={t('extensions-template-delete-title', { name: info.name })}
    message={t('extensions-template-delete-message')}
    actions={[
      { labelKey: 'extensions-cancel', variant: 'normal', cancel: true, run: () => (deleting = false) },
      { labelKey: 'extensions-template-delete-confirm', variant: 'danger', run: confirmDelete },
    ]}
    onclose={() => (deleting = false)}
  />
{/if}

<style>
  .sp {
    flex: 1;
  }
  .body {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--s4);
    max-inline-size: calc(var(--s5) * 36);
    padding: var(--s3) var(--s6) var(--s6);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: var(--s2);
    padding: var(--s3);
    min-inline-size: 0;
  }
  .url,
  .val {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
  .desc {
    margin: 0;
  }
  .code {
    margin: 0;
    padding: var(--s3);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
