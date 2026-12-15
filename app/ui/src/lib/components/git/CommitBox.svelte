<script lang="ts">
  // The commit box at the foot of the Git window's side: a multi-line message, Commit N Files (N = staged
  // files; off without a message or with nothing staged), Commit Merge once a merge has no conflict left
  // (on even with nothing staged and no message, git then uses the merge's own message), Push / Pull /
  // Fetch with Cancel while one runs, and the last Git error in the UI language. Without Git every
  // control is off and the error says Git is missing.
  import type { ErrorInfo, GitSyncKind } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { cancelSync, commit, gitBusy, gitError, gitStatus, sync } from '../../stores/git';
  import Button from '../../ui/Button.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import TextField from '../../ui/TextField.svelte';

  const SYNC: readonly GitSyncKind[] = ['push', 'pull', 'fetch'];
  const MISSING: ErrorInfo = { code: 'git.not_installed', message: '', detail: {} };

  let message = $state('');
  let kind = $state<GitSyncKind>('push');
  let committing = $state(false);

  const repo = $derived($gitStatus?.repo ?? null);
  const off = $derived(!$gitStatus?.available || !repo);
  const files = $derived($gitStatus?.files ?? []);
  const staged = $derived(files.filter((f) => f.staged).length);
  const conflicted = $derived(files.some((f) => f.state === 'conflicted'));
  /** A merge with every conflict resolved: committing ends it. */
  const ending = $derived(!!repo?.merging && !conflicted);
  const canCommit = $derived(!off && !committing && (ending || (!conflicted && staged > 0 && message.trim() !== '')));
  const error = $derived($gitError ?? ($gitStatus && !$gitStatus.available ? MISSING : null));
  const syncOptions = $derived(SYNC.map((k) => ({ value: k, label: t(`git-sync-${k}`) })));

  async function submit() {
    if (!canCommit) return;
    committing = true;
    const made = await commit(message);
    committing = false;
    if (made) message = '';
  }
</script>

<div class="commit-box">
  <TextField
    multiline
    rows={3}
    bind:value={message}
    testid="git-commit-message"
    placeholder={t('git-commit-placeholder')}
    aria-label={t('git-commit-placeholder')}
    disabled={off}
    spellcheck={false}
  />
  <div class="actions">
    <span class="commit">
      <Button variant="default" testid="git-commit" disabled={!canCommit} onclick={() => void submit()}>
        {ending ? t('git-commit-merge') : t('git-commit-files', { count: staged })}
      </Button>
    </span>
    {#if $gitBusy}
      <Button testid="git-cancel" onclick={() => void cancelSync()}>{t('git-cancel')}</Button>
    {:else}
      <PopUp plain testid="git-sync" options={syncOptions} bind:value={kind} disabled={off} onchange={(k) => void sync(k)} />
    {/if}
  </div>
  {#if error}
    <p class="help err" role="alert" data-testid="git-error" data-code={error.code}>{tCode(error.code, { message: error.message, ...error.detail })}</p>
  {/if}
</div>

<style>
  .commit-box {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    padding: calc(var(--s1) * 2.5);
    border-block-start: var(--hairline) solid var(--sep);
  }
  .commit-box > :global(textarea) {
    block-size: calc(var(--s1) * 16);
    resize: none;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--s15);
  }
  /* One grid column the Commit button stretches across, shrinking with the side. */
  .commit {
    flex: 1;
    min-inline-size: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  .err {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
