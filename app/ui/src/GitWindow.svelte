<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount, tick } from 'svelte';
  import type { Appearance, GitBranch, GitCommit, ThemeCatalog } from './lib/bindings';
  import CommitBox from './lib/components/git/CommitBox.svelte';
  import CommitList from './lib/components/git/CommitList.svelte';
  import ConflictView from './lib/components/git/ConflictView.svelte';
  import DiffView from './lib/components/git/DiffView.svelte';
  import GitSidebar, { type GitPick } from './lib/components/git/GitSidebar.svelte';
  import { lang, t } from './lib/i18n';
  import { errorInfo, ipc } from './lib/ipc';
  import { followGit, gitStatus, loadGit } from './lib/stores/git';
  import { notify } from './lib/stores/notify';
  import { settings } from './lib/stores/settings';
  import { APPEARANCE_CHANGED, applyPlatform, revealWindow } from './lib/styles/appearance';
  import { THEMES_CHANGED, windowLook } from './lib/styles/window-look';
  import ErrorCard from './lib/ui/ErrorCard.svelte';

  // The Git window (`?view=git`), bound to its workspace's engine: the Source control side (branch,
  // conflicts, changes, commit box) beside the picked file, its diff or its merge conflict, with the
  // recent commits under it. Picking falls back to the first conflict, else the first change, whenever
  // the picked file leaves the status. The status follows `git://changed` and is read again when the
  // window comes to the front; branches and commits are read again with every new status.
  const look = windowLook(document.documentElement);
  /** Recent commits shown, as many as the engine's `GIT_LOG_LIMIT`. */
  const LOG_LIMIT = 20;

  let branches = $state<GitBranch[]>([]);
  let commits = $state<GitCommit[]>([]);
  let picked = $state<GitPick | null>(null);
  /** Number of the latest branch / log read sent; an older one answering late is dropped. */
  let reads = 0;

  const repo = $derived($gitStatus?.repo ?? null);
  const file = $derived(
    picked ? ($gitStatus?.files ?? []).find((f) => f.path === picked!.path && (f.state === 'conflicted') === picked!.conflict) : undefined,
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

  // Branches and commits of the status shown; a failed read keeps the last lists (the status read
  // reports a broken repository in the commit box).
  $effect(() => {
    if (!$gitStatus?.repo) return;
    const read = ++reads;
    ipc
      .call('git_branches')
      .then((b) => read === reads && (branches = b))
      .catch(() => {});
    ipc
      .call('git_log', { limit: LOG_LIMIT })
      .then((c) => read === reads && (commits = c))
      .catch(() => {});
  });

  // The picked file left the status (resolved, committed, discarded): show the next one.
  $effect(() => {
    const files = $gitStatus?.files ?? [];
    if (picked && file) return;
    const next = files.find((f) => f.state === 'conflicted') ?? files[0];
    picked = next ? { path: next.path, conflict: next.state === 'conflicted' } : null;
  });

  onMount(() => {
    let destroyed = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (destroyed ? stop() : stops.push(stop));
    void ipc.listen<Appearance>(APPEARANCE_CHANGED, look.appearance).then(keep);
    void ipc.listen<ThemeCatalog>(THEMES_CHANGED, (c) => look.theme(c.active)).then(keep);
    void followGit().then(keep);
    // An inactive window greys its chrome as macOS does; coming back to the front reads the status
    // again, so a commit or checkout made outside the app shows at once.
    const root = document.documentElement;
    void getCurrentWindow()
      .onFocusChanged(({ payload }) => {
        root.toggleAttribute('data-window-inactive', !payload);
        if (payload) void loadGit();
      })
      .then(keep);
    void loadGit();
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

{#snippet log()}
  <CommitList {commits} />
{/snippet}

<div class="git-window" data-testid="git-window">
  <GitSidebar {branches} selected={picked} onselect={(p) => (picked = p)}>
    <CommitBox />
  </GitSidebar>
  <main class="content" aria-label={t('git-window-title')}>
    {#if file && repo && picked?.conflict}
      <ConflictView path={file.path} {repo} children={log} />
    {:else if file}
      <DiffView path={file.path} staged={!file.unstaged} children={log} />
    {:else}
      <header class="tbar" data-tauri-drag-region></header>
      <div class="body">{@render log()}</div>
    {/if}
  </main>
</div>

<ErrorCard />

<style>
  .git-window {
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
  .body {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: var(--s3);
  }
</style>
