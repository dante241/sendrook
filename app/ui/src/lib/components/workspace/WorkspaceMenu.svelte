<script lang="ts">
  import { open as pickFolder } from '@tauri-apps/plugin-dialog';
  import { onMount } from 'svelte';
  import type { WorkspaceTemplate } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
  import { openInNewWindow } from '../../windows';
  import Modal from '../common/Modal.svelte';

  // Open / create / switch workspace, the recent list and the read-only banner.

  let recent = $state<string[]>([]);
  let choosing = $state(false);
  /** A switch waiting for the answer about unsaved drafts. */
  let pending = $state<{ run: () => Promise<boolean>; dirty: string[] } | null>(null);

  const tree = $derived($workspace.tree);
  const basename = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

  async function loadRecent() {
    try {
      recent = await ipc.call('workspace_recent');
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  onMount(loadRecent);

  /** Requests with unsaved drafts; none when no workspace is open yet. */
  async function unsaved(): Promise<string[]> {
    try {
      return await ipc.call('workspace_dirty');
    } catch {
      return [];
    }
  }

  async function finish(run: () => Promise<boolean>) {
    if (await run()) await loadRecent();
  }

  /** Switches right away, or asks first while drafts are unsaved. */
  async function guarded(run: () => Promise<boolean>) {
    const dirty = await unsaved();
    if (dirty.length > 0) pending = { run, dirty };
    else await finish(run);
  }

  async function answer(save: boolean) {
    const p = pending;
    pending = null;
    if (!p) return;
    if (save) for (const id of p.dirty) if (!(await workspace.saveRequest(id))) return;
    await finish(p.run);
  }

  async function pick(title: string): Promise<string | null> {
    try {
      const path = await pickFolder({ directory: true, title });
      return typeof path === 'string' ? path : null;
    } catch (e) {
      toasts.error(errorInfo(e));
      return null;
    }
  }

  async function openPicked() {
    const path = await pick(t('workspace-menu-pick-open'));
    if (path) await guarded(() => workspace.open(path));
  }

  async function create(template: WorkspaceTemplate) {
    choosing = false;
    const path = await pick(t('workspace-menu-pick-create'));
    if (path) await guarded(() => workspace.create(path, basename(path), template));
  }
</script>

<div class="workspace-menu" data-testid="workspace-menu">
  <header>
    <span class="name" title={tree?.root}>{tree?.name ?? t('workspace-menu-none')}</span>
    <button
      type="button"
      class="icon"
      data-testid="ws-open"
      title={t('workspace-menu-open')}
      aria-label={t('workspace-menu-open')}
      onclick={openPicked}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4.5h4l1.5 1.5H14v6.5H2zM2 7.5h12" /></svg>
    </button>
    <button
      type="button"
      class="icon"
      data-testid="ws-create"
      title={t('workspace-menu-create')}
      aria-label={t('workspace-menu-create')}
      aria-expanded={choosing}
      onclick={() => (choosing = !choosing)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
    </button>
  </header>

  {#if choosing}
    <div class="templates" role="group" aria-label={t('workspace-menu-template-label')}>
      <span>{t('workspace-menu-template-label')}</span>
      <button type="button" data-testid="ws-template-empty" onclick={() => create('Empty')}>
        {t('workspace-menu-template-empty')}
      </button>
      <button type="button" data-testid="ws-template-demo" onclick={() => create('Demo')}>
        {t('workspace-menu-template-demo')}
      </button>
    </div>
  {/if}

  {#if tree?.read_only}
    <p class="readonly" role="status" data-testid="ws-readonly">{t('workspace-menu-readonly')}</p>
  {/if}

  <details class="recent">
    <summary>{t('workspace-menu-recent')}</summary>
    {#if recent.length === 0}
      <p class="none">{t('workspace-menu-recent-empty')}</p>
    {:else}
      <ul>
        {#each recent as path (path)}
          <li>
            <button
              type="button"
              class="item"
              data-testid="ws-recent-item"
              data-path={path}
              title={path}
              aria-current={tree?.root === path ? 'true' : undefined}
              onclick={() => guarded(() => workspace.open(path))}
            >
              <span class="base">{basename(path)}</span>
              <span class="path">{path}</span>
            </button>
            <button
              type="button"
              class="icon"
              data-testid="ws-recent-new-window"
              data-path={path}
              title={t('workspace-menu-open-window', { name: basename(path) })}
              aria-label={t('workspace-menu-open-window', { name: basename(path) })}
              onclick={() => openInNewWindow({ type: 'workspace', path })}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M9 2.5h4.5V7M13.5 2.5 8 8M11.5 9.5v4h-9v-9h4" /></svg>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </details>
</div>

{#if pending}
  <Modal title={t('workspace-menu-switch-title')} testid="confirm-dialog" onclose={() => (pending = null)}>
    <p class="body">{t('workspace-menu-switch-body', { count: pending.dirty.length })}</p>
    {#snippet footer()}
      <button type="button" data-testid="confirm-cancel" onclick={() => (pending = null)}>
        {t('workspace-menu-switch-cancel')}
      </button>
      <button type="button" data-testid="confirm-discard" onclick={() => answer(false)}>
        {t('workspace-menu-switch-discard')}
      </button>
      <button type="button" class="primary" data-testid="confirm-save" onclick={() => answer(true)}>
        {t('workspace-menu-switch-save')}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .workspace-menu {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-4) var(--space-2);
    border-block-end: var(--border-width) solid var(--color-border);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    padding-inline-start: var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: var(--font-weight-semibold);
  }
  /* A one-column list, like the recent workspaces: labels wrap in a narrow sidebar, never cut. */
  .templates {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-1);
    padding-block: var(--space-2);
  }
  .templates span {
    padding: var(--space-1) var(--space-4);
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .templates button {
    padding: var(--space-2) var(--space-4);
    border-color: transparent;
    background: transparent;
    text-align: start;
    overflow-wrap: anywhere;
  }
  .templates button:hover {
    background: var(--color-surface-2);
  }
  .readonly {
    margin: 0;
    padding: var(--space-3) var(--space-5);
    border-radius: var(--radius-sm);
    background: color-mix(in oklch, var(--color-danger), transparent 88%);
    color: var(--color-text);
    font-size: var(--font-size-chrome);
  }
  .recent summary {
    padding: var(--space-1) var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
  }
  .recent ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .recent li {
    display: flex;
    align-items: center;
  }
  .recent .item {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-inline-size: 0;
    padding: var(--space-2) var(--space-4);
    border-color: transparent;
    background: transparent;
    text-align: start;
  }
  .recent .item:hover {
    background: var(--color-surface-2);
  }
  .recent .item[aria-current] .base {
    font-weight: var(--font-weight-semibold);
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .none {
    margin: 0;
    padding: var(--space-2) var(--space-4);
    color: var(--color-text-muted);
  }
  .body {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
