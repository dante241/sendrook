<script lang="ts">
  // The Git bar at the foot of the main window's sidebar: the branch (the short sha on a detached HEAD)
  // with how far it is ahead of / behind its upstream and how many files changed, and Commit… opening the
  // Git window. A folder outside any repository offers Initialize, whose failure leaves an error card (the
  // Git window, where `gitError` shows, cannot open without a repository); a machine without Git says so.
  import { get } from 'svelte/store';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import { gitError, gitStatus, initRepo } from '../../stores/git';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';

  const repo = $derived($gitStatus?.repo ?? null);
  const summary = $derived.by(() => {
    if (!repo || !$gitStatus) return '';
    const ahead = repo.ahead ?? 0;
    const behind = repo.behind ?? 0;
    const count = $gitStatus.files.length;
    if (ahead === 0 && behind === 0 && count === 0) return t('git-bar-clean');
    return t('git-bar-summary', { ahead, behind, count });
  });

  async function init() {
    if (await initRepo()) return;
    // No error after a failure means the workspace changed meanwhile: nothing to report.
    const error = get(gitError);
    if (error) notify.error(error, { titleKey: 'git-bar-init-failed' });
  }
</script>

<div class="bar bot git-bar" data-testid="sidebar-git-bar">
  {#if $gitStatus && !$gitStatus.available}
    <Icon name="git-branch" size={13} />
    <span class="info" data-testid="sidebar-git-missing">{t('git-bar-missing')}</span>
  {:else if $gitStatus && !repo}
    <Icon name="git-branch" size={13} />
    <span class="info">{t('git-bar-no-repo')}</span>
    <span class="sp"></span>
    <Button variant="link" testid="sidebar-git-init" onclick={() => void init()}>{t('git-bar-init')}</Button>
  {:else if repo}
    <Icon name="git-branch" size={13} />
    <span class="branch" data-testid="sidebar-git-branch" title={repo.branch ?? repo.head ?? undefined}>{repo.branch ?? repo.head ?? ''}</span>
    <span class="info" data-testid="sidebar-git-summary">{summary}</span>
    <span class="sp"></span>
    <Button variant="link" inline testid="sidebar-git-commit" onclick={() => void executeCommand('git-open')}>{t('git-bar-commit')}</Button>
  {/if}
</div>

<style>
  .git-bar {
    block-size: calc(var(--s1) * 7.5);
    padding-block: 0;
    padding-inline: calc(var(--s1) * 3.5);
    gap: var(--s2);
    white-space: nowrap;
  }
  .branch {
    color: var(--fg);
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .info {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
