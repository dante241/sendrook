<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { WorkspaceEntry } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';
  import { untrustedRoots } from '../../trust';
  import AppIcon from '../../ui/AppIcon.svelte';
  import Check from '../../ui/Check.svelte';
  import Icon from '../../ui/Icon.svelte';
  import IconTile from '../../ui/IconTile.svelte';
  import { shortPath, switchWorkspace } from './switching';

  // What the main window shows while no workspace is open: the app icon and version, New Workspace…,
  // Open Folder… and Import… on the left with the "show at start" choice under them, and on the right
  // the recent workspaces whose folders still exist (none listed when there are none). The selected
  // recent row (the newest at first) moves with the arrow keys; a click or Enter opens it.

  let recent = $state<WorkspaceEntry[]>([]);
  let version = $state('');
  let selected = $state(0);
  let list = $state<HTMLElement>();
  /** Recent workspaces whose scripts are not trusted, asked again when the trusted roots may have changed. */
  let untrusted = $state(new Set<string>());
  $effect(() => {
    const paths = recent.map((e) => e.path);
    void $settings?.trusted_workspaces;
    void untrustedRoots(paths).then((set) => (untrusted = set));
  });

  onMount(() => {
    ipc.call('workspaces_list').then(
      (entries) => (recent = entries.filter((e) => !e.missing)),
      (e) => notify.error(errorInfo(e)),
    );
    ipc.call('app_info').then(
      (info) => (version = info.version),
      (e) => notify.error(errorInfo(e)),
    );
  });

  async function step(e: KeyboardEvent) {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by || recent.length === 0) return;
    e.preventDefault();
    selected = (selected + by + recent.length) % recent.length;
    await tick();
    list?.querySelectorAll<HTMLElement>('[data-testid="welcome-recent-item"]')[selected]?.focus();
  }
</script>

<div class="welcome" data-testid="welcome">
  <div class="drag" data-tauri-drag-region></div>
  <section class="start" aria-labelledby="welcome-title">
    <AppIcon />
    <h1 id="welcome-title">{t('workspace-welcome-title')}</h1>
    <span class="cap" data-testid="welcome-version">{version ? t('workspace-welcome-version', { version }) : ''}</span>
    <nav class="actions" aria-label={t('workspace-welcome-actions')}>
      <button type="button" class="row entry" data-testid="welcome-new" onclick={() => void executeCommand('new-workspace')}>
        <Icon name="file-plus" size={22} />
        <span class="txt"><b>{t('workspace-welcome-new')}</b><span class="cap">{t('workspace-welcome-new-hint')}</span></span>
      </button>
      <button type="button" class="row entry" data-testid="welcome-open" onclick={() => void executeCommand('open-folder')}>
        <Icon name="folder" size={22} />
        <span class="txt"><b>{t('workspace-welcome-open')}</b><span class="cap">{t('workspace-welcome-open-hint')}</span></span>
      </button>
      <button type="button" class="row entry" data-testid="welcome-import" onclick={() => void executeCommand('import-open')}>
        <Icon name="arrow-down-to-line" size={22} />
        <span class="txt"><b>{t('workspace-welcome-import')}</b><span class="cap">{t('workspace-welcome-import-hint')}</span></span>
      </button>
    </nav>
    {#if $settings}
      <span class="show">
        <Check
          testid="welcome-show"
          checked={$settings.show_welcome}
          onchange={(e) => {
            const show_welcome = e.currentTarget.checked;
            settings.update((s) => ({ ...s, show_welcome }));
          }}>{t('workspace-welcome-show')}</Check
        >
      </span>
    {/if}
  </section>
  <aside class="side recent" aria-label={t('workspace-welcome-recent')}>
    {#if recent.length > 0}
      <nav bind:this={list} class="list" aria-label={t('workspace-welcome-recent')}>
        {#each recent as entry, i (entry.path)}
          <button
            type="button"
            class={['row', 'entry', i === selected && 'on']}
            data-testid="welcome-recent-item"
            data-path={entry.path}
            title={entry.path}
            tabindex={i === selected ? 0 : -1}
            onfocus={() => (selected = i)}
            onkeydown={step}
            onclick={() => void switchWorkspace(() => workspace.open(entry.path))}
          >
            {#if i === selected}<Icon name="folder" size={26} />{:else}<IconTile name="folder" />{/if}
            <span class="txt"><b>{entry.name}</b><span class="cap">
                {shortPath(entry.path)}
                {#if untrusted.has(entry.path)}
                  <span data-testid="workspace-trust-label">{t('workspace-not-trusted')}</span>
                {/if}
              </span></span>
          </button>
        {/each}
      </nav>
    {/if}
  </aside>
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
  /* Under the traffic lights: the icon sits 50 px from the top like the window's own row of lights. */
  .start {
    display: flex;
    flex: 3 1 calc(var(--s1) * 110);
    flex-direction: column;
    align-items: center;
    min-inline-size: 0;
    padding: calc(var(--s1) * 12.5) calc(var(--s1) * 10) calc(var(--s1) * 7);
  }
  h1 {
    margin: calc(var(--s1) * 3.5) 0 var(--s05);
    font-size: var(--fs-large-title);
    font-weight: var(--fw-bold);
    letter-spacing: var(--ls-display);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    inline-size: 100%;
    max-inline-size: calc(var(--s1) * 85);
    margin-block-start: calc(var(--s1) * 6.5);
  }
  .actions :global(svg) {
    color: var(--link);
  }
  .entry {
    flex: none;
    block-size: calc(var(--s1) * 11);
    gap: var(--s3);
    font-weight: var(--fw-regular);
    text-align: start;
  }
  .show {
    display: flex;
    margin-block-start: auto;
    color: var(--fg-2);
  }
  .recent {
    flex: 2 1 calc(var(--s1) * 70);
    margin: var(--r-inset) var(--r-inset) var(--r-inset) 0;
    padding: calc(var(--s1) * 11.5) calc(var(--s1) * 2.5) calc(var(--s1) * 2.5);
    border-inline-start: var(--hairline) solid var(--sep);
  }
  .list {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    overflow: auto;
  }
  .list .entry {
    block-size: calc(var(--s1) * 11.5);
    gap: calc(var(--s1) * 2.5);
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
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
  .on .txt .cap {
    font-weight: inherit;
  }
</style>
