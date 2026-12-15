<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { ApiDesignOpen_Serialize, Appearance, SpecChanged_Serialize, SpecEntry_Serialize, ThemeCatalog } from './lib/bindings';
  import MockBar from './lib/components/apidesign/MockBar.svelte';
  import MockServerList from './lib/components/apidesign/MockServerList.svelte';
  import MockTraffic from './lib/components/apidesign/MockTraffic.svelte';
  import SpecDeleteSheet from './lib/components/apidesign/SpecDeleteSheet.svelte';
  import SpecDocs from './lib/components/apidesign/SpecDocs.svelte';
  import SpecEditor from './lib/components/apidesign/SpecEditor.svelte';
  import SpecNameSheet from './lib/components/apidesign/SpecNameSheet.svelte';
  import SpecProblems from './lib/components/apidesign/SpecProblems.svelte';
  import SpecSidebar from './lib/components/apidesign/SpecSidebar.svelte';
  import SpecSyncSheet from './lib/components/apidesign/SpecSyncSheet.svelte';
  import SpecToolbar from './lib/components/apidesign/SpecToolbar.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc, listenWindow } from './lib/ipc';
  import { createSpec, current, openSpec, refreshSpecs, renameSpec, specs, view } from './lib/stores/apidesign';
  import { followMocks, loadMocks, mockFor, resetMocks } from './lib/stores/mock';
  import { startSpecEditor } from './lib/stores/spec-editor';
  import { notify } from './lib/stores/notify';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import ErrorCard from './lib/ui/ErrorCard.svelte';
  import StatusMessage from './lib/ui/StatusMessage.svelte';

  // The API Design window (`?view=apidesign[&spec=specs/x.yaml]`), bound to its workspace's engine:
  // the Specs and Mock servers of the sidebar in one scroll; the toolbar and the open spec's mock bar
  // over the editor beside the Problems panel, the mock's traffic under it when the spec has a mock
  // (that column wraps under the editor in a narrow window), or the Docs Preview. `?spec=` opens that
  // spec, else the first one; `apidesign://open` (asked for again from the main window) opens the spec
  // it names; `spec://changed` of another spec reloads the list (the editor handles the open one).
  // Sheets (name, delete, sync) are mounted beside the window: the sidebar's backdrop filter would
  // contain their fixed overlay.
  const look = windowLook(document.documentElement);

  type Sheet =
    | { kind: 'new' }
    | { kind: 'rename'; spec: SpecEntry_Serialize }
    | { kind: 'delete'; spec: SpecEntry_Serialize }
    | { kind: 'sync' };
  let sheet = $state<Sheet | null>(null);
  let loaded = $state(false);
  const close = () => (sheet = null);

  const openMock = $derived(mockFor($current?.path ?? null));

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

  /** The list, then the spec of `?spec=` (else the first one) in the editor. */
  async function start(): Promise<void> {
    await refreshSpecs();
    loaded = true;
    const asked = new URLSearchParams(window.location.search).get('spec');
    const path = asked ?? $specs[0]?.path;
    if (path && !$current) await openSpec(path);
  }

  onMount(() => {
    let destroyed = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (destroyed ? stop() : stops.push(stop));
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void ipc.listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active)).then(keep);
    void listenWindow<ApiDesignOpen_Serialize>('apidesign://open', (open) => {
      if (open.spec && open.spec !== $current?.path) void openSpec(open.spec);
    }).then(keep);
    void listenWindow<SpecChanged_Serialize>('spec://changed', (changed) => {
      if (changed.path !== $current?.path) void refreshSpecs();
    }).then(keep);
    void startSpecEditor().then(keep);
    void followMocks().then(keep);
    void loadMocks();
    void start();
    void boot();
    return () => {
      destroyed = true;
      for (const stop of stops) stop();
      resetMocks();
    };
  });

  $effect(() => look.settings($settings));

  $effect(() => {
    document.documentElement.lang = $lang;
  });
</script>

<div class="apidesign-window" data-testid="apidesign-window">
  <aside class="side" aria-label={t('apidesign-specs')}>
    <div class="side-top" data-tauri-drag-region></div>
    <SpecSidebar
      {loaded}
      onnew={() => (sheet = { kind: 'new' })}
      onrename={(spec) => (sheet = { kind: 'rename', spec })}
      ondelete={(spec) => (sheet = { kind: 'delete', spec })}
    />
    <MockServerList />
  </aside>
  <main class="content" aria-label={t('apidesign-window-title')}>
    <SpecToolbar onsync={() => (sheet = { kind: 'sync' })} />
    <MockBar />
    {#if $view === 'docs'}
      <div class="docs" class:under-bar={$current !== null}><SpecDocs /></div>
    {:else}
      <div class="panes" class:under-bar={$current !== null}>
        <div class="editor"><SpecEditor /></div>
        <div class="problems">
          <SpecProblems fit={$openMock?.info != null} />
          {#if $openMock?.info}<MockTraffic id={$openMock.saved.id} />{/if}
        </div>
      </div>
    {/if}
    <StatusMessage />
  </main>
</div>

{#if sheet?.kind === 'new'}
  <SpecNameSheet titleKey="apidesign-spec-new-title" okKey="apidesign-spec-create" onsubmit={createSpec} onclose={close} />
{:else if sheet?.kind === 'rename'}
  {@const path = sheet.spec.path}
  <SpecNameSheet
    titleKey="apidesign-spec-rename-title"
    okKey="apidesign-spec-rename-ok"
    initial={sheet.spec.name}
    onsubmit={(name) => renameSpec(path, name)}
    onclose={close}
  />
{:else if sheet?.kind === 'delete'}
  <SpecDeleteSheet spec={sheet.spec} onclose={close} />
{:else if sheet?.kind === 'sync'}
  <SpecSyncSheet onclose={close} />
{/if}

<ErrorCard />

<style>
  .apidesign-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  /* 240 px of sidebar, its hairline outside them, as on the artboard; Specs and Mock servers scroll together. */
  .side {
    flex: 0 0 calc(var(--s5) * 12 + var(--hairline));
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }
  .content {
    position: relative;
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
  }
  /* The artboard's split: the editor (480 px basis, its hairline on the right) beside Problems (340 px);
     under 820 px Problems wraps below the editor. */
  .panes {
    flex: 1;
    min-block-size: 0;
    display: flex;
    flex-wrap: wrap;
    overflow: auto;
    border-block-start: var(--hairline) solid var(--sep);
  }
  /* Under the mock bar (shown while a spec is open) its own hairline is the separator, as on the artboard. */
  .under-bar {
    border-block-start: 0;
  }
  .editor {
    flex: 1 1 calc(var(--s1) * 120);
    min-inline-size: 0;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
    border-inline-end: var(--hairline) solid var(--sep);
  }
  .problems {
    flex: 1 1 calc(var(--s1) * 85);
    min-inline-size: 0;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
  }
  .docs {
    flex: 1;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
    border-block-start: var(--hairline) solid var(--sep);
  }
</style>
