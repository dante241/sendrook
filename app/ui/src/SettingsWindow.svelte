<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Appearance } from './lib/bindings';
  import SettingsScreen, { SECTION_IDS, SECTIONS, type SectionId } from './lib/components/settings/SettingsScreen.svelte';
  import { lang, t } from './lib/i18n';
  import { fold } from './lib/i18n/fold';
  import { errorInfo, ipc } from './lib/ipc';
  import { notify } from './lib/stores/notify';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { windowLook } from './lib/styles/window-look';
  import ErrorCard from './lib/ui/ErrorCard.svelte';
  import IconTile from './lib/ui/IconTile.svelte';
  import SearchField from './lib/ui/SearchField.svelte';

  // The settings window (`?view=settings`), without workspace or tabs: the sections in the sidebar,
  // which the search narrows to those whose name or row labels contain the text, and the selected
  // section's pane on the right. It opens on the URL's `section`, else General.
  const requested = new URLSearchParams(window.location.search).get('section');
  let selected = $state<SectionId>(SECTION_IDS.find((id) => id === requested) ?? 'general');
  let query = $state('');

  const look = windowLook(document.documentElement);

  const matching = $derived.by(() => {
    const q = fold(query.trim());
    return SECTIONS.filter((s) => !q || [`settings-section-${s.id}`, ...s.rows].some((key) => fold(t(key)).includes(q)));
  });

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
    } catch (e) {
      notify.error(errorInfo(e));
    }
    await tick();
    void revealWindow();
  }

  onMount(() => {
    let destroyed = false;
    let unlisten: (() => void) | undefined;
    void ipc
      .listen<Appearance>(APPEARANCE_CHANGED, look.appearance)
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    void boot();
    return () => {
      destroyed = true;
      unlisten?.();
    };
  });

  $effect(() => look.settings($settings));

  $effect(() => {
    document.documentElement.lang = $lang;
  });
</script>

<div class="settings-window" data-testid="settings-window">
  <aside class="side">
    <div class="find">
      <SearchField bind:value={query} placeholderKey="settings-search" testid="settings-search" />
    </div>
    <nav class="sections" aria-label={t('settings-sections')}>
      {#each matching as s (s.id)}
        <button
          type="button"
          class={['row', selected === s.id && 'on']}
          data-testid="settings-section-{s.id}"
          aria-current={selected === s.id ? 'page' : undefined}
          onclick={() => (selected = s.id)}
        >
          <IconTile name={s.icon} color={s.color} />
          <span>{t(`settings-section-${s.id}`)}</span>
        </button>
      {:else}
        <p class="cap none">{t('settings-search-none')}</p>
      {/each}
    </nav>
  </aside>
  <main class="content">
    <header class="tbar"><span class="title"><b>{t(`settings-section-${selected}`)}</b></span></header>
    <div class="pane">
      <SettingsScreen section={selected} />
    </div>
  </main>
</div>

<ErrorCard />

<style>
  .settings-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  .find {
    padding: var(--s2);
  }
  .sections {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--hairline);
    padding: 0 var(--s2) var(--s2);
    overflow: auto;
  }
  .none {
    margin: var(--s2);
  }
  .pane {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: var(--s1) var(--s6) var(--s6);
  }
</style>
