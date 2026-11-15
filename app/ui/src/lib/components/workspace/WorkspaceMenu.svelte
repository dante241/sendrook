<script lang="ts">
  import { open as pickFolder } from '@tauri-apps/plugin-dialog';
  import { onMount } from 'svelte';
  import type { WorkspaceTemplate } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import { workspace } from '../../stores/workspace';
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

<div class="workspace-menu">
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
              data-testid="ws-recent-item"
              data-path={path}
              title={path}
              aria-current={tree?.root === path ? 'true' : undefined}
              onclick={() => guarded(() => workspace.open(path))}
            >
              <span class="base">{basename(path)}</span>
              <span class="path">{path}</span>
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
    gap: 0.25rem;
    padding: 0.5rem 0.5rem 0.25rem;
    border-block-end: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: center;
    gap: 0.125rem;
  }
  .name {
    flex: 1;
    min-inline-size: 0;
    padding-inline-start: 0.25rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .templates {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    padding: 0.25rem;
  }
  .templates span {
    color: var(--text-muted);
  }
  .readonly {
    margin: 0;
    padding: 0.375rem 0.625rem;
    border-radius: var(--radius-sm);
    background: color-mix(in oklch, var(--danger), transparent 88%);
    color: var(--text);
    font-size: 0.8125rem;
  }
  .recent summary {
    padding: 0.125rem 0.25rem;
    color: var(--text-muted);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .recent ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .recent button {
    display: flex;
    flex-direction: column;
    inline-size: 100%;
    padding: 0.25rem 0.5rem;
    border-color: transparent;
    background: transparent;
    text-align: start;
  }
  .recent button:hover {
    background: var(--surface-2);
  }
  .recent button[aria-current] .base {
    font-weight: 600;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .none {
    margin: 0;
    padding: 0.25rem 0.5rem;
    color: var(--text-muted);
  }
  .body {
    margin: 0;
    color: var(--text-muted);
  }
</style>
