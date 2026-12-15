<script lang="ts">
  // A theme selected in the Extensions window: its name and kind (modes, file or Built-in) in the
  // toolbar with Remove (theme files only, after an alert), Export… and Use Theme (In Use, off, for the
  // theme in use); under it the catalog's warnings and the gallery of every theme.
  import type { ThemeCatalog, ThemeInfo } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { chooseExtensionFile, exportTheme, removeTheme, useTheme } from '../../stores/extensions';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import ThemeGallery from './ThemeGallery.svelte';

  let { info, catalog }: { info: ThemeInfo; catalog: ThemeCatalog } = $props();

  let removing = $state(false);

  const inUse = $derived(catalog.active.info.id === info.id);
  const modes = $derived(info.light && info.dark ? 'both' : info.dark ? 'dark' : 'light');
  const source = $derived(
    info.source.type === 'file' ? info.source.file : info.source.type === 'plugin' ? info.source.plugin_id : t('extensions-theme-builtin'),
  );

  function confirmRemove() {
    removing = false;
    void removeTheme(info.id);
  }
</script>

<header class="tbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>
    <b data-testid="ext-toolbar-title">{info.name}</b>
    <span data-testid="ext-toolbar-subtitle">{t('extensions-theme-subtitle', { modes: t('extensions-theme-modes', { modes }), source })}</span>
  </span>
  <span class="sp" data-tauri-drag-region></span>
  {#if info.source.type === 'file'}
    <Button testid="ext-remove" onclick={() => (removing = true)}>{t('extensions-remove')}</Button>
  {/if}
  <Button testid="ext-export" onclick={() => exportTheme(info)}>{t('extensions-export')}</Button>
  <Button variant="default" testid="ext-use-theme" disabled={inUse} onclick={() => useTheme(info.id)}>
    {t(inUse ? 'extensions-in-use' : 'extensions-use-theme')}
  </Button>
</header>

<div class="body">
  {#if catalog.warnings.length}
    <ul class="warnings" data-testid="ext-theme-warnings">
      {#each catalog.warnings as w, i (i)}
        <li class="cap"><Icon name="triangle-alert" size={12} />{tCode(w.code, w.args)}</li>
      {/each}
    </ul>
  {/if}
  <ThemeGallery themes={catalog.themes} active={catalog.active.info.id} onuse={useTheme} onimport={chooseExtensionFile} />
</div>

{#if removing}
  <Alert
    testid="ext-remove-alert"
    titleKey="extensions-remove-title"
    title={t('extensions-remove-title', { name: info.name })}
    message={t('extensions-remove-message')}
    actions={[
      { labelKey: 'extensions-cancel', variant: 'normal', cancel: true, run: () => (removing = false) },
      { labelKey: 'extensions-remove-confirm', variant: 'danger', run: confirmRemove },
    ]}
    onclose={() => (removing = false)}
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
    padding: var(--s3) var(--s6) var(--s6);
  }
  .warnings {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .warnings li {
    display: flex;
    align-items: center;
    gap: var(--s15);
  }
</style>
