<script lang="ts" module>
  /** The file shown in the Git window's content: a conflicted file or a change. */
  export interface GitPick {
    path: string;
    conflict: boolean;
  }
</script>

<script lang="ts">
  // The Source control side of the Git window: the branch pop-up (switch, or New Branch… asking a name),
  // the conflicted files, then the changes with a stage checkbox each (on when only staged, a dash when
  // the file has staged and unstaged edits) and their status letter. A row's context menu stages or
  // unstages every change. `children` sits at the foot (the commit box). Without Git every control is off.
  // The New Branch dialog is mounted beside the side: its backdrop filter would contain the overlay.
  import { onDestroy, type Snippet } from 'svelte';
  import type { GitBranch, GitFile, GitFileState } from '../../bindings';
  import { t } from '../../i18n';
  import { disposeContextMenus, openContextMenu } from '../../native-menu';
  import { gitStatus, stage, switchBranch, unstage } from '../../stores/git';
  import Check from '../../ui/Check.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import PromptDialog from '../../ui/PromptDialog.svelte';

  interface Props {
    branches: readonly GitBranch[];
    selected: GitPick | null;
    onselect: (pick: GitPick) => void;
    children?: Snippet;
  }

  let { branches, selected, onselect, children }: Props = $props();

  /** Value of the New Branch… item: a space cannot be in a branch name. */
  const NEW = ' new';
  const LETTER: Record<GitFileState, { key: string; tone: string }> = {
    new: { key: 'git-letter-new', tone: 'm-get' },
    modified: { key: 'git-letter-modified', tone: 'm-put' },
    renamed: { key: 'git-letter-renamed', tone: 'm-put' },
    deleted: { key: 'git-letter-deleted', tone: 'm-del' },
    conflicted: { key: 'git-letter-conflicted', tone: 'm-del' },
  };

  const repo = $derived($gitStatus?.repo ?? null);
  const off = $derived(!$gitStatus?.available || !repo);
  const files = $derived($gitStatus?.files ?? []);
  const conflicts = $derived(files.filter((f) => f.state === 'conflicted'));
  /** Staged files first, as the artboard lists them; each group keeps the status's path order. */
  const changes = $derived(files.filter((f) => f.state !== 'conflicted').sort((a, b) => Number(b.staged) - Number(a.staged)));

  /** The checked-out branch, `''` on a detached HEAD. */
  const current = $derived(repo?.branch ?? '');
  const options = $derived([
    ...(repo && !repo.branch ? [{ value: '', label: repo.head ?? '' }] : []),
    ...branches.map((b) => ({ value: b.name, label: b.name })),
    { value: NEW, label: t('git-branch-new') },
  ]);
  const caption = $derived(
    [repo?.ahead ? `↑${repo.ahead}` : '', repo?.behind ? `↓${repo.behind}` : ''].filter(Boolean).join(' ') || undefined,
  );

  let choice = $state('');
  let asking = $state(false);

  // The pop-up shows the branch checked out; a pick only moves it once the status says so.
  $effect.pre(() => {
    choice = current;
  });

  function pickBranch(value: string) {
    choice = current;
    if (value === NEW) asking = true;
    else if (value !== current) void switchBranch(value, false);
  }

  function createBranch(name: string) {
    asking = false;
    void switchBranch(name, true);
  }

  function toggle(f: GitFile, on: boolean) {
    void (on ? stage([f.path]) : unstage([f.path]));
  }

  function rowMenu(e: MouseEvent) {
    const paths = changes.map((f) => f.path);
    void openContextMenu(e, [
      { id: 'git-stage-all', label: t('git-stage-all'), enabled: !off, action: () => stage(paths) },
      { id: 'git-unstage-all', label: t('git-unstage-all'), enabled: !off, action: () => unstage(paths) },
    ]);
  }

  const isOn = (f: GitFile, conflict: boolean) => selected?.path === f.path && selected.conflict === conflict;

  onDestroy(disposeContextMenus);
</script>

<aside class="side" aria-label={t('git-side-label')}>
  <div class="side-top" data-tauri-drag-region></div>
  <div class="branch">
    <PopUp plain testid="git-branch" icon="git-branch" {caption} {options} bind:value={choice} disabled={off} onchange={pickBranch} />
  </div>
  <nav class="lists edge-scroll">
    {#if conflicts.length}
      <h2 class="sec">{t('git-section-conflicts')}</h2>
      {#each conflicts as f (f.path)}
        {@const on = isOn(f, true)}
        <button
          type="button"
          class={['row', on && 'on']}
          aria-current={on ? 'true' : undefined}
          title={f.path}
          data-testid="git-conflict-row"
          data-path={f.path}
          onclick={() => onselect({ path: f.path, conflict: true })}
        >
          <span class="letter m-del" title={t('git-mark-conflicted')}>{t(LETTER.conflicted.key)}</span>
          <span class="path">{f.path}</span>
        </button>
      {/each}
    {/if}
    {#if changes.length}
      <h2 class="sec">{t('git-section-changes')}</h2>
      {#each changes as f (f.path)}
        {@const on = isOn(f, false)}
        {@const letter = LETTER[f.state]}
        <!-- The row's button is its keyboard path; a click anywhere on the row picks it too. -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class={['row', on && 'on']}
          title={f.path}
          data-testid="git-change-row"
          data-path={f.path}
          data-staged={f.staged}
          onclick={() => onselect({ path: f.path, conflict: false })}
          oncontextmenu={rowMenu}
        >
          <Check
            testid="git-stage"
            label={f.path}
            checked={f.staged && !f.unstaged}
            mixed={f.staged && f.unstaged}
            disabled={off}
            onclick={(e: MouseEvent) => e.stopPropagation()}
            onchange={(e: Event) => toggle(f, (e.currentTarget as HTMLInputElement).checked)}
          />
          <button type="button" class="pick" aria-current={on ? 'true' : undefined}>
            <span class={['letter', letter.tone]} data-testid="git-change-status">{t(letter.key)}</span>
            <span class="path">{f.path}</span>
          </button>
        </div>
      {/each}
    {/if}
  </nav>
  {@render children?.()}
</aside>

<PromptDialog
  open={asking}
  titleKey="git-branch-new"
  labelKey="git-branch-name"
  okKey="git-branch-create"
  cancelKey="git-cancel"
  onsubmit={createBranch}
  oncancel={() => (asking = false)}
/>

<style>
  .side {
    flex: 0 0 calc(var(--w-sidebar) + var(--hairline));
    min-inline-size: 0;
  }
  /* 34 px as on the artboard: its 26 px pop-up over an 8 px gap, the kit's 24 px one centred in that box. */
  .branch {
    display: flex;
    padding: calc(var(--s05) / 2) calc(var(--s1) * 2.5) calc(var(--s2) + var(--s05) / 2);
  }
  .branch :global(.face) {
    font-weight: var(--fw-semibold);
  }
  .branch > :global(*) {
    flex: 1;
    min-inline-size: 0;
  }
  .lists {
    flex: 1;
    min-block-size: 0;
    overflow-y: scroll;
    padding: 0 0 var(--s2) calc(var(--s1) * 2.5);
  }
  .sec {
    margin: 0;
  }
  .row {
    border: 0;
    background: transparent;
    font: inherit;
    text-align: start;
  }
  /* The selection reads by its ring (3:1), not by the tint alone. */
  .row.on {
    background: var(--sel-bg);
    color: var(--sel-fg);
    box-shadow: var(--sh-sel-mark);
  }
  .pick {
    flex: 1;
    min-inline-size: 0;
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
  }
  .letter {
    flex: none;
    inline-size: calc(var(--s1) * 3.5);
    font-family: var(--mono);
    font-size: var(--fs-micro);
    font-weight: var(--fw-semibold);
  }
  /* On the selection tint the letter takes the row's text colour (method colours are for the plain ground). */
  .row.on .letter {
    color: inherit;
  }
  .path {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
