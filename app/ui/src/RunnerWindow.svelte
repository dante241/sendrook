<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Appearance, RunTarget, ThemeCatalog } from './lib/bindings';
  import PromptVariablesDialog from './lib/components/prompt/PromptVariablesDialog.svelte';
  import RunResults from './lib/components/runner/RunResults.svelte';
  import RunSetup from './lib/components/runner/RunSetup.svelte';
  import TrustAlert from './lib/components/trust/TrustAlert.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc, listenWindow } from './lib/ipc';
  import { notify } from './lib/stores/notify';
  import { parseTarget, run } from './lib/stores/run';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import { trustQuestion } from './lib/trust';
  import Alert from './lib/ui/Alert.svelte';
  import ErrorCard from './lib/ui/ErrorCard.svelte';

  // The runner window (`?view=runner&target=workspace|item:<id>`), bound to its workspace's engine:
  // the run setup in the sidebar, the run and its results beside it, and the trust and prompt
  // questions a run may need answered first. `workspace://changed` reloads the plan keeping the user's order and
  // ticks; `runner://target` (the Runner asked for again on another target) switches target, after
  // asking when a run is going.
  const look = windowLook(document.documentElement);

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
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void ipc.listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active)).then(keep);
    void listenWindow('workspace://changed', () => void run.refresh()).then(keep);
    void listenWindow<RunTarget>('runner://target', (target) => void run.retarget(target)).then(keep);
    void run.open(parseTarget(new URLSearchParams(window.location.search).get('target')));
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

<div class="runner-window" data-testid="runner-window">
  <aside class="side" aria-label={t('runner-setup')}>
    <div class="side-top" data-tauri-drag-region></div>
    <RunSetup />
  </aside>
  <main class="content" aria-label={t('runner-title')}>
    <RunResults />
  </main>
</div>

{#if $run.pendingTarget}
  <Alert
    titleKey="runner-retarget-title"
    message={t('runner-retarget-message')}
    testid="runner-retarget-confirm"
    onclose={() => run.answerRetarget(false)}
    actions={[
      { labelKey: 'runner-retarget-ok', variant: 'danger', testid: 'runner-retarget-ok', run: () => run.answerRetarget(true) },
      { labelKey: 'runner-retarget-cancel', variant: 'normal', testid: 'runner-retarget-cancel', cancel: true, run: () => run.answerRetarget(false) },
    ]}
  />
{/if}

{#if $trustQuestion}
  <TrustAlert trust={$trustQuestion.trust} name={$trustQuestion.name} onanswer={$trustQuestion.answer} />
{/if}
<PromptVariablesDialog />

<ErrorCard />

<style>
  .runner-window {
    display: flex;
    block-size: 100vh;
    background: var(--bg-app);
  }
  .side {
    flex: 0 0 calc(var(--s5) * 15);
    min-inline-size: 0;
  }
  .content {
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
  }
</style>
