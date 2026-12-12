<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Appearance } from './lib/bindings';
  import WorkspaceDetail from './lib/components/workspaces/WorkspaceDetail.svelte';
  import { initials, shortPath, avatarColor } from './lib/components/workspace/switching';
  import { lang, t } from './lib/i18n';
  import { fold } from './lib/i18n/fold';
  import { errorInfo, ipc } from './lib/ipc';
  import { notify } from './lib/stores/notify';
  import { settings } from './lib/stores/settings';
  import { untrustedRoots } from './lib/trust';
  import { workspaces } from './lib/stores/workspaces';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { windowLook } from './lib/styles/window-look';
  import Empty from './lib/ui/Empty.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';
  import Icon from './lib/ui/Icon.svelte';
  import SearchField from './lib/ui/SearchField.svelte';
  import Tag from './lib/ui/Tag.svelte';

  // The workspaces window (`?view=workspaces[&path=]`), without workspace or tabs: the recent
  // workspaces in the sidebar, narrowed by the filter (name or folder, accents ignored), and the
  // selected one's settings on the right. It opens on the URL's `path`, else the first row, and
  // reloads the list whenever it gets the focus.
  const requested = new URLSearchParams(window.location.search).get('path');
  let query = $state('');

  const look = windowLook(document.documentElement);

  const shown = $derived.by(() => {
    const q = fold(query.trim());
    return $workspaces.entries.filter((e) => !q || fold(e.name).includes(q) || fold(e.path).includes(q));
  });
  const current = $derived($workspaces.entries.find((e) => e.path === $workspaces.selected) ?? null);

  /** Listed workspaces whose scripts are not trusted, asked again when the trusted roots may have changed. */
  let untrusted = $state<Set<string> | null>(null);
  $effect(() => {
    const paths = $workspaces.entries.filter((e) => !e.missing).map((e) => e.path);
    void $settings?.trusted_workspaces;
    void untrustedRoots(paths).then((set) => (untrusted = set));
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
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (destroyed ? stop() : stops.push(stop));
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void workspaces.listen().then(keep);
    workspaces.reset(requested);
    void workspaces.load();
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

<svelte:window onfocus={() => workspaces.load()} />

<div class="workspaces-window" data-testid="workspaces-window">
  <aside class="side" aria-label={t('workspaces-title')}>
    <div class="side-top" data-tauri-drag-region></div>
    <div class="find">
      <SearchField bind:value={query} placeholderKey="workspaces-filter" testid="wss-filter" />
    </div>
    <nav class="list" aria-label={t('workspaces-recent')}>
      <div class="sec">{t('workspaces-recent')}</div>
      {#each shown as e (e.path)}
        {@const on = e.path === $workspaces.selected}
        <button
          type="button"
          class={['row', 'item', on && 'on', e.missing && 'missing']}
          data-testid="wss-row"
          data-path={e.path}
          data-open={String(e.open)}
          data-missing={String(e.missing)}
          aria-current={on ? 'true' : undefined}
          onclick={() => workspaces.select(e.path)}
        >
          <span class="ws-ico sm tint-{avatarColor(e.name)}" aria-hidden="true">{initials(e.name)}</span>
          <span class="ws-txt"><b>{e.name}</b><span>{e.missing ? t('workspaces-row-missing') : shortPath(e.path)}</span></span>
          {#if e.open}
            <Tag testid="wss-row-open">{t('workspaces-row-open')}</Tag>
          {:else if e.missing}
            <Tag tone="warn"><Icon name="triangle-alert" size={11} /></Tag>
          {/if}
          {#if untrusted?.has(e.path)}
            <Tag tone="warn" testid="workspace-trust-badge">{t('workspaces-untrusted-badge')}</Tag>
          {/if}
        </button>
      {:else}
        <p class="cap none">{t($workspaces.entries.length ? 'workspaces-no-match' : 'workspaces-none')}</p>
      {/each}
    </nav>
  </aside>
  <main class="content">
    {#if current}
      {#key current.path}
        <WorkspaceDetail
          entry={current}
          info={$workspaces.info}
          untrusted={untrusted && !current.missing ? untrusted.has(current.path) : undefined}
        />
      {/key}
    {:else}
      <header class="tbar" data-tauri-drag-region></header>
      <Empty>{t('workspaces-none')}</Empty>
    {/if}
  </main>
</div>

<ErrorCard />

<style>
  .workspaces-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  /* A row's badges (Open, Untrusted) never widen the list: its path ends in an ellipsis instead. */
  .side {
    min-inline-size: 0;
  }
  .find {
    padding: 0 var(--s2) var(--s2);
  }
  .list {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--hairline);
    padding: 0 var(--s2) var(--s2);
    overflow: auto;
  }
  .item {
    flex: none;
    height: calc(var(--s1) * 11);
  }
  .none {
    margin: var(--s2);
  }
</style>
