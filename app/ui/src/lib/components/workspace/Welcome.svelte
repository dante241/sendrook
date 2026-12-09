<script lang="ts">
  import { onMount } from 'svelte';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { workspace } from '../../stores/workspace';
  import Icon from '../../ui/Icon.svelte';
  import { basename, shortPath, switchWorkspace } from './switching';

  // What the main window shows while no workspace is open: New Workspace… and Open Folder… on the
  // left, the recent workspaces on the right (none listed when there are none).

  let recent = $state<string[]>([]);

  onMount(() => {
    ipc.call('workspace_recent').then(
      (paths) => (recent = paths),
      (e) => notify.error(errorInfo(e)),
    );
  });
</script>

<div class="welcome" data-testid="welcome">
  <div class="drag" data-tauri-drag-region></div>
  <section class="start" aria-labelledby="welcome-title">
    <span class="logo" aria-hidden="true"><Icon name="send" size={44} /></span>
    <h1 id="welcome-title">{t('workspace-welcome-title')}</h1>
    <span class="cap">{t('workspace-welcome-subtitle')}</span>
    <nav class="actions" aria-label={t('workspace-welcome-actions')}>
      <button type="button" class="entry" data-testid="welcome-new" onclick={() => void executeCommand('new-workspace')}>
        <Icon name="plus" size={20} />
        <span class="txt"><b>{t('workspace-welcome-new')}</b><span class="cap">{t('workspace-welcome-new-hint')}</span></span>
      </button>
      <button type="button" class="entry" data-testid="welcome-open" onclick={() => void executeCommand('open-folder')}>
        <Icon name="folder-open" size={20} />
        <span class="txt"><b>{t('workspace-welcome-open')}</b><span class="cap">{t('workspace-welcome-open-hint')}</span></span>
      </button>
    </nav>
  </section>
  {#if recent.length > 0}
    <nav class="recent" aria-label={t('workspace-welcome-recent')}>
      {#each recent as path (path)}
        <button
          type="button"
          class="entry"
          data-testid="welcome-recent-item"
          data-path={path}
          title={path}
          onclick={() => void switchWorkspace(() => workspace.open(path))}
        >
          <Icon name="folder" size={20} />
          <span class="txt"><b>{basename(path)}</b><span class="cap">{shortPath(path)}</span></span>
        </button>
      {/each}
    </nav>
  {/if}
</div>

<style>
  .welcome {
    position: relative;
    display: flex;
    flex: 1;
    min-inline-size: 0;
    background: var(--bg);
  }
  .drag {
    position: absolute;
    inset: 0 0 auto;
    block-size: var(--h-titlebar);
  }
  .start {
    display: flex;
    flex: 3 1 0;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--s1);
    min-inline-size: 0;
    padding: var(--s8) var(--s8) var(--s6);
  }
  .logo {
    display: grid;
    place-items: center;
    inline-size: calc(var(--s8) * 3);
    block-size: calc(var(--s8) * 3);
    border-radius: var(--r-xl);
    background: var(--accent);
    color: var(--fg-on-accent);
    box-shadow: var(--sh-pop);
  }
  h1 {
    margin: var(--s3) 0 0;
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    inline-size: 100%;
    max-inline-size: calc(var(--s8) * 11);
    margin-block-start: var(--s6);
  }
  .actions :global(svg) {
    color: var(--link);
  }
  .entry {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--s3);
    inline-size: 100%;
    block-size: calc(var(--s1) * 11);
    padding: 0 var(--s2);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--fg);
    text-align: start;
  }
  .entry:hover {
    background: var(--fill-1);
  }
  .recent {
    display: flex;
    flex: 2 1 0;
    flex-direction: column;
    gap: var(--s05);
    min-inline-size: 0;
    padding: var(--s8) var(--s2) var(--s2);
    overflow: auto;
    border-inline-start: var(--hairline) solid var(--sep);
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
    line-height: var(--lh-tight);
  }
  .txt b {
    font-weight: var(--fw-semibold);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .txt .cap {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
