<script lang="ts">
  // The API Design toolbar: the open spec's file name, a line under it with its lint summary (OpenAPI
  // version, paths, warnings and errors; "not an OpenAPI document" for any version but 3.0 / 3.1), the
  // Editor / Docs Preview switch and Sync Collection…, marked while a linked collection is stale.
  import { t } from '../../i18n';
  import { current, lint, specs, view, type ApiDesignView } from '../../stores/apidesign';
  import Button from '../../ui/Button.svelte';
  import Segmented from '../../ui/Segmented.svelte';

  let { onsync }: { onsync: () => void } = $props();

  const VIEWS = [
    { value: 'editor', labelKey: 'apidesign-view-editor' },
    { value: 'docs', labelKey: 'apidesign-view-docs' },
  ] as const satisfies readonly { value: ApiDesignView; labelKey: string }[];

  const title = $derived($current ? ($current.path.split('/').at(-1) ?? $current.path) : t('apidesign-window-title'));

  const subtitle = $derived.by(() => {
    const l = $lint;
    if (!$current || !l) return '';
    const version = l.version?.match(/^3\.[01](?=\.|$)/)?.[0];
    if (!version) return t('apidesign-subtitle-invalid');
    return t('apidesign-subtitle', { version, paths: l.paths, warnings: l.warnings, errors: l.errors });
  });

  const stale = $derived(
    $specs.find((s) => s.path === $current?.path)?.collections.some((c) => c.stale) ?? false,
  );
</script>

<header class="tbar" data-testid="apidesign-toolbar" data-tauri-drag-region>
  <span class="title" title={title}>
    <b data-testid="apidesign-title">{title}</b>
    {#if subtitle}<span data-testid="apidesign-subtitle">{subtitle}</span>{/if}
  </span>
  <span class="sp"></span>
  <Segmented options={VIEWS} bind:value={$view} label={t('apidesign-view')} testid="apidesign-view" />
  <span class="vsep" aria-hidden="true"></span>
  <Button testid="spec-sync-open" disabled={!$current} onclick={onsync}>
    {t('apidesign-sync')}
    {#if stale}
      <span class="badge" data-testid="spec-sync-badge" role="img" aria-label={t('apidesign-sync-stale')} title={t('apidesign-sync-stale')}></span>
    {/if}
  </Button>
</header>

<style>
  .title > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex: none;
    inline-size: var(--s2);
    block-size: var(--s2);
    border-radius: var(--r-pill);
    background: var(--warn);
  }
</style>
