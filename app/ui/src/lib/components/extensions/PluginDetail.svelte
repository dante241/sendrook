<script lang="ts">
  // A plugin selected in the Extensions window: its name and "Plugin · WASM · version · file" in the
  // toolbar with Remove (after an alert) and the enable Switch; under it the catalog's warnings, the
  // description as the manifest writes it, the permission card, the Provides / Limits / Source card and
  // the gallery of every theme. Turning a new plugin on goes through Approve and Enable.
  import type { PluginCatalog, PluginInfo, ThemeCatalog } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { chooseThemeFile, useTheme } from '../../stores/extensions';
  import { removePlugin, setPluginEnabled } from '../../stores/plugins';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Switch from '../../ui/Switch.svelte';
  import PluginInfoCard from './PluginInfoCard.svelte';
  import PluginPermissions from './PluginPermissions.svelte';
  import ThemeGallery from './ThemeGallery.svelte';

  let { info, catalog, themes }: { info: PluginInfo; catalog: PluginCatalog; themes: ThemeCatalog | null } = $props();

  let removing = $state(false);
  let permissions: PluginPermissions | undefined = $state();

  const on = $derived(info.installed.status === 'enabled');

  /** The Switch only reflects the catalog: a new plugin is turned on by approving it. */
  function toggle(e: MouseEvent) {
    e.preventDefault();
    if (info.installed.status === 'new') permissions?.focusApprove();
    else void setPluginEnabled(info.installed.id, !on);
  }

  function confirmRemove() {
    removing = false;
    void removePlugin(info.installed.id);
  }
</script>

<header class="tbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>
    <b data-testid="ext-toolbar-title">{info.manifest.name}</b>
    <span data-testid="ext-toolbar-subtitle">{t('extensions-plugin-subtitle', { version: info.manifest.version, file: info.file })}</span>
  </span>
  <span class="sp" data-tauri-drag-region></span>
  <Button testid="ext-plugin-remove" onclick={() => (removing = true)}>{t('extensions-plugin-remove')}</Button>
  <Switch checked={on} aria-checked={on} label={info.manifest.name} testid="ext-plugin-switch" onclick={toggle} />
</header>

<div class="body">
  {#if catalog.warnings.length}
    <ul class="warnings" data-testid="ext-plugin-warnings">
      {#each catalog.warnings as w, i (i)}
        <li class="cap"><Icon name="triangle-alert" size={12} />{tCode(w.code, w.args)}</li>
      {/each}
    </ul>
  {/if}
  <div class="cards">
    {#if info.manifest.description}
      <p class="desc" data-testid="ext-plugin-description">{info.manifest.description}</p>
    {/if}
    <PluginPermissions {info} bind:this={permissions} />
    <PluginInfoCard {info} limits={catalog.limits} />
  </div>
  {#if themes}
    <ThemeGallery themes={themes.themes} active={themes.active.info.id} onuse={useTheme} onimport={chooseThemeFile} />
  {/if}
</div>

{#if removing}
  <Alert
    testid="ext-plugin-remove-alert"
    titleKey="extensions-plugin-remove-title"
    title={t('extensions-plugin-remove-title', { name: info.manifest.name })}
    message={t('extensions-plugin-remove-body')}
    actions={[
      { labelKey: 'extensions-cancel', variant: 'normal', cancel: true, run: () => (removing = false) },
      { labelKey: 'extensions-plugin-remove', variant: 'danger', run: confirmRemove },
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
    padding: var(--s5) var(--s6);
  }
  /* The cards keep a readable line length on a wide window (the artboard's 760 px column less its padding);
     the gallery under them takes the width. */
  .cards {
    display: flex;
    flex-direction: column;
    gap: var(--s4);
    max-inline-size: calc(var(--s1) * 178);
  }
  .desc {
    margin: 0;
    line-height: var(--lh-code);
    overflow-wrap: anywhere;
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
