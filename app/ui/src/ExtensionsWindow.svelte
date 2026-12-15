<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Appearance, ThemeCatalog } from './lib/bindings';
  import ExtSidebar from './lib/components/extensions/ExtSidebar.svelte';
  import PluginDetail from './lib/components/extensions/PluginDetail.svelte';
  import TemplateDetail from './lib/components/extensions/TemplateDetail.svelte';
  import ThemeDetail from './lib/components/extensions/ThemeDetail.svelte';
  import ThemePreviewSheet from './lib/components/extensions/ThemePreviewSheet.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import {
    dismissPluginReplace,
    followExtensions,
    installPlugin,
    loadExtensions,
    pluginReplace,
    resetExtensions,
    selected,
    templateItem,
    templateList,
    themeCatalog,
    themeItem,
    themePreview,
  } from './lib/stores/extensions';
  import { notify } from './lib/stores/notify';
  import { followPlugins, pluginCatalog, pluginItem } from './lib/stores/plugins';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import Alert from './lib/ui/Alert.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';

  // The Extensions window (`?view=extensions[&item=]`): the plugins, the themes and the open workspace's
  // templates in the sidebar, the selected one on the right. It opens on the URL's `item`, else the theme
  // in use; `extensions://select` picks another row while it is open. A plugin that replaces an installed
  // one asks first.
  const look = windowLook(document.documentElement);
  const requested = new URLSearchParams(window.location.search).get('item');

  const plugin = $derived(
    $selected?.startsWith('plugin:') ? $pluginCatalog?.plugins.find((x) => pluginItem(x.installed.id) === $selected) : undefined,
  );
  const theme = $derived(
    $selected?.startsWith('theme:') ? $themeCatalog?.themes.find((x) => themeItem(x.id) === $selected) : undefined,
  );
  const template = $derived(
    $selected?.startsWith('template:') ? $templateList?.items.find((x) => templateItem(x.path) === $selected) : undefined,
  );

  /** app_info → settings_get (theme, language) → platform class → system accent → show the hidden window. */
  async function boot(): Promise<void> {
    try {
      const info = await ipc.call('app_info');
      try {
        await settings.load(info.system_locale);
      } catch (e) {
        notify.error(errorInfo(e));
      }
      if (info.settings_error) notify.error(info.settings_error);
      applyPlatform(document.documentElement, info.platform);
      look.appearance(info.appearance ?? null);
      look.theme(info.color_theme);
    } catch (e) {
      notify.error(errorInfo(e));
    }
    await tick();
    void revealWindow();
  }

  onMount(() => {
    let destroyed = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (destroyed ? stop() : stops.push(stop));
    resetExtensions();
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void ipc.listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active)).then(keep);
    void followExtensions().then(keep);
    void followPlugins().then(keep);
    void loadExtensions(requested);
    void boot();
    return () => {
      destroyed = true;
      for (const stop of stops) stop();
    };
  });

  $effect(() => look.settings($settings));

  $effect(() => {
    document.documentElement.lang = $lang;
  });
</script>

<div class="extensions-window" data-testid="extensions-window">
  <ExtSidebar />
  <main class="content" aria-label={t('extensions-window-title')}>
    {#if plugin && $pluginCatalog}
      <PluginDetail info={plugin} catalog={$pluginCatalog} themes={$themeCatalog} />
    {:else if theme && $themeCatalog}
      <ThemeDetail info={theme} catalog={$themeCatalog} />
    {:else if template && $templateList}
      <TemplateDetail info={template} workspace={$templateList.workspace ?? ''} />
    {:else}
      <header class="tbar" data-tauri-drag-region></header>
    {/if}
  </main>
</div>

{#if $themePreview}
  <ThemePreviewSheet pending={$themePreview} />
{/if}

{#if $pluginReplace}
  {@const p = $pluginReplace}
  <Alert
    testid="ext-plugin-replace-alert"
    titleKey="extensions-plugin-replace-title"
    title={t('extensions-plugin-replace-title', { name: p.preview.manifest.name, old: p.preview.replaces?.version ?? '', new: p.preview.manifest.version })}
    message={t('extensions-plugin-replace-body', { widens: p.preview.replaces?.widens ? 'true' : 'false' })}
    actions={[
      { labelKey: 'extensions-cancel', variant: 'normal', cancel: true, run: dismissPluginReplace },
      { labelKey: 'extensions-plugin-replace', variant: 'default', run: () => installPlugin(p.path, true) },
    ]}
    onclose={dismissPluginReplace}
  />
{/if}

<ErrorCard />

<style>
  .extensions-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  .content {
    position: relative;
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
  }
</style>
