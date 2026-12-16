<script lang="ts">
  // The Extensions window's sidebar: one list of the Plugins (badged new or off; no section without
  // one), the Themes (a dot in each theme's colour) and the Templates of the workspace (badged request or
  // snippet), with Install from File… at the foot. ↑ / ↓ move the selection through every section.
  // Without a workspace Templates says how to get one; the warnings of reading the templates show under them.
  import { tick } from 'svelte';
  import type { ThemeInfo } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import {
    chooseExtensionFile,
    moveSelection,
    selectExtension,
    selected,
    templateItem,
    templateList,
    themeCatalog,
    themeItem,
  } from '../../stores/extensions';
  import { pluginCatalog, pluginItem } from '../../stores/plugins';
  import { DEFAULT_COLOR_THEME } from '../../styles/window-look';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import IconTile from '../../ui/IconTile.svelte';

  /** The built-in Default's dot is half light, half dark in every mode, as the artboard draws it. */
  const DEFAULT_DOT = 'linear-gradient(90deg, #ffffff 50%, #222222 50%)';

  const uid = $props.id();
  let list: HTMLElement;

  const plugins = $derived($pluginCatalog?.plugins ?? []);
  const themes = $derived($themeCatalog?.themes ?? []);
  const templates = $derived($templateList);

  const dot = (info: ThemeInfo) => (info.id === DEFAULT_COLOR_THEME ? DEFAULT_DOT : (info.swatch.main ?? info.swatch.side ?? undefined));

  async function keydown(e: KeyboardEvent) {
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    moveSelection(step);
    await tick();
    list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  function install(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    void chooseExtensionFile({ x: box.left, y: box.bottom });
  }
</script>

{#snippet row(item: string, label: string)}
  {@const on = $selected === item}
  <div
    class={['row', on && 'on']}
    role="option"
    aria-selected={on ? 'true' : 'false'}
    tabindex={on ? 0 : -1}
    title={label}
    data-testid="ext-row"
    data-item={item}
    onclick={() => selectExtension(item)}
    onkeydown={(e) => e.key === 'Enter' && selectExtension(item)}
  >
    {@render lead(item)}
  </div>
{/snippet}

{#snippet lead(item: string)}
  {#if item.startsWith('plugin:')}
    {@const info = plugins.find((x) => pluginItem(x.installed.id) === item)}
    {#if info}
      <IconTile name="puzzle" />
      <span class="name">{info.manifest.name}</span>
      {#if info.installed.status !== 'enabled'}
        <small class="dim" data-testid="ext-badge">{t(info.installed.status === 'new' ? 'extensions-badge-new' : 'extensions-badge-off')}</small>
      {/if}
    {/if}
  {:else if item.startsWith('theme:')}
    {@const info = themes.find((x) => themeItem(x.id) === item)}
    {#if info}
      <span class="dot" aria-hidden="true" style:--theme-dot={dot(info)}></span>
      <span class="name">{info.name}</span>
    {/if}
  {:else}
    {@const info = templates?.items.find((x) => templateItem(x.path) === item)}
    {#if info}
      <IconTile name="panels-top-left" />
      <span class="name">{info.name}</span>
      <small class="dim" data-testid="ext-badge">{t(`extensions-badge-${info.kind}`)}</small>
    {/if}
  {/if}
{/snippet}

<aside class="side" aria-label={t('extensions-window-title')} data-testid="ext-sidebar">
  <div class="side-top" data-tauri-drag-region></div>
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="lists edge-scroll" role="listbox" aria-label={t('extensions-window-title')} bind:this={list} onkeydown={keydown}>
    {#if plugins.length}
      <div role="group" aria-labelledby="{uid}-plugins" data-testid="ext-section-plugins">
        <div class="sec" id="{uid}-plugins">{t('extensions-section-plugins')}</div>
        {#each plugins as info (info.installed.id)}
          {@render row(pluginItem(info.installed.id), info.manifest.name)}
        {/each}
      </div>
    {/if}
    <div role="group" aria-labelledby="{uid}-themes" data-testid="ext-section-themes">
      <div class="sec" id="{uid}-themes">{t('extensions-section-themes')}</div>
      {#each themes as info (info.id)}
        {@render row(themeItem(info.id), info.name)}
      {/each}
    </div>
    <div role="group" aria-labelledby="{uid}-templates" data-testid="ext-section-templates">
      <div class="sec" id="{uid}-templates">{t('extensions-section-templates')}</div>
      {#if templates && templates.workspace === null}
        <Empty side data-testid="ext-templates-empty">{t('extensions-templates-empty')}</Empty>
      {:else if templates}
        {#each templates.items as info (info.path)}
          {@render row(templateItem(info.path), info.name)}
        {:else}
          <Empty side>{t('extensions-templates-none')}</Empty>
        {/each}
      {/if}
      {#if templates?.warnings.length}
        <ul class="warnings" data-testid="ext-template-warnings">
          {#each templates.warnings as w, i (i)}
            <li class="cap">{tCode(w.code, w.args)}</li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
  <div class="foot">
    <Button size="sm" testid="ext-install" onclick={install}><span class="install">{t('extensions-install')}</span></Button>
  </div>
</aside>

<style>
  .side {
    flex: 0 0 calc(var(--w-sidebar) + var(--hairline));
    min-inline-size: 0;
  }
  .lists {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    padding: 0 calc(var(--s1) * 2.5) var(--s2);
  }
  /* The selection reads by its ring (3:1), not by the tint alone. */
  .row.on {
    box-shadow: var(--sh-sel-mark);
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    flex: none;
    inline-size: var(--s2);
    block-size: var(--s2);
    margin-inline: var(--s05);
    border-radius: var(--r-pill);
    background: var(--theme-dot, var(--fg-2));
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .warnings {
    margin: 0;
    padding: var(--s1) calc(var(--s1) * 2.5);
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    overflow-wrap: anywhere;
  }
  .foot {
    flex: none;
    display: flex;
    align-items: center;
    block-size: calc(var(--s1) * 7.5);
    padding: 0 calc(var(--s1) * 2.5);
    border-block-start: var(--hairline) solid var(--sep);
  }
  /* The artboard's foot button: small height, an 11 px label and the regular button's 16 px side padding
     (the small button's 12 px plus this label's 4 px). */
  .install {
    font-size: var(--fs-small);
    padding-inline: var(--s1);
  }
</style>
