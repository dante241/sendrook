<script lang="ts">
  // Every theme as a swatch with its name under it, one radio per theme checked on the theme in use:
  // clicking one (or moving to it with the arrow keys) uses it. Import Theme… is the last tile.
  import { tick } from 'svelte';
  import type { ThemeInfo } from '../../bindings';
  import { t } from '../../i18n';
  import Icon from '../../ui/Icon.svelte';
  import ThemeSwatch from './ThemeSwatch.svelte';

  let {
    themes,
    active,
    onuse,
    onimport,
  }: {
    themes: readonly ThemeInfo[];
    /** Id of the theme in use. */
    active: string;
    onuse: (id: string) => void;
    onimport: () => void;
  } = $props();

  const uid = $props.id();
  let group: HTMLElement;

  async function keydown(e: KeyboardEvent, at: number) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const next = themes[(at + step + themes.length) % themes.length];
    onuse(next.id);
    await tick();
    group.querySelector<HTMLElement>(`[data-id="${CSS.escape(next.id)}"]`)?.focus();
  }
</script>

<section class="gallery-sec" aria-labelledby="{uid}-title">
  <h2 class="grp-t" id="{uid}-title">{t('extensions-gallery')}</h2>
  <div class="gallery" role="radiogroup" aria-labelledby="{uid}-title" data-testid="ext-gallery" bind:this={group}>
    {#each themes as theme, i (theme.id)}
      {@const on = theme.id === active}
      <button
        type="button"
        class={['tile-btn', on && 'on']}
        role="radio"
        aria-checked={on ? 'true' : 'false'}
        tabindex={on ? 0 : -1}
        data-testid="ext-swatch"
        data-id={theme.id}
        title={theme.name}
        onclick={() => onuse(theme.id)}
        onkeydown={(e) => keydown(e, i)}
      >
        <span class="frame"><ThemeSwatch swatch={theme.swatch} /></span>
        <span class="name">{theme.name}</span>
      </button>
    {/each}
    <button type="button" class="tile-btn" data-testid="ext-import-theme" onclick={onimport}>
      <span class="frame add"><Icon name="plus" size={12} /></span>
      <span class="name">{t('extensions-import-theme')}</span>
    </button>
  </div>
</section>

<style>
  .gallery-sec {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .grp-t {
    margin: 0;
  }
  .gallery {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s3);
  }
  .tile-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s15);
    inline-size: calc(var(--s1) * 31);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: var(--fs-small);
  }
  .frame {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--s05);
    border-radius: var(--r-lg);
  }
  /* The theme in use is ringed in the selection mark (3:1), its name in bold. */
  .on .frame {
    box-shadow: inset 0 0 0 var(--s05) var(--sel-mark);
  }
  .on .name {
    font-weight: var(--fw-semibold);
  }
  .add {
    inline-size: calc(var(--s1) * 30);
    block-size: calc(var(--s1) * 18.5);
    box-sizing: content-box;
    color: var(--fg-2);
    background: var(--bg);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
  }
  .name {
    max-inline-size: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
