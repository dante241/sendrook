<script lang="ts">
  // One changed file's diff in the Git window, read with `git_diff` for its staged or unstaged side and
  // read again whenever the status changes. The file name is the toolbar title and the path its
  // subtitle. Each line is tagged by its kind (`hunk` header, `add`, `del`, `ctx`) and tinted by the
  // diff tokens. `children` renders below the diff in the same scroll area (recent commits).
  import type { Snippet } from 'svelte';
  import type { ErrorInfo, GitDiff } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { gitStatus } from '../../stores/git';
  import Empty from '../../ui/Empty.svelte';

  let { path, staged, children }: { path: string; staged: boolean; children?: Snippet } = $props();

  type Kind = 'hunk' | 'add' | 'del' | 'ctx';
  const KIND: Record<string, Kind> = { '@': 'hunk', '+': 'add', '-': 'del' };

  let diff = $state<GitDiff | null>(null);
  let failed = $state<ErrorInfo | null>(null);
  /** Number of the latest read sent; an older one answering late is dropped. */
  let reads = 0;

  $effect(() => {
    const asked = { path, staged };
    void $gitStatus;
    const read = ++reads;
    ipc
      .call('git_diff', asked)
      .then((d) => {
        if (read !== reads) return;
        diff = d;
        failed = null;
      })
      .catch((e) => {
        if (read === reads) failed = errorInfo(e);
      });
  });

  /** The diff of the file and side asked; another one still shown is not this file's. */
  const shown = $derived(diff && diff.path === path && diff.staged === staged ? diff : null);
  const lines = $derived(
    shown && !shown.binary && shown.text
      ? shown.text
          .replace(/\n$/, '')
          .split('\n')
          .map((text) => ({ text, kind: KIND[text[0]] ?? 'ctx' }))
      : [],
  );
  const name = $derived(path.split('/').at(-1) ?? path);
</script>

<header class="tbar">
  <span class="title"><b title={name}>{name}</b><span title={path}>{path}</span></span>
</header>
<div class="body">
  {#if failed}
    <Empty tone="error" data-code={failed.code}>{tCode(failed.code, failed.detail)}</Empty>
  {:else if shown}
    {#if shown.binary}
      <Empty data-testid="git-diff-binary">{t('git-diff-binary')}</Empty>
    {:else if lines.length === 0}
      <Empty data-testid="git-diff-empty">{t('git-diff-empty')}</Empty>
    {:else}
      <pre class="diff code" data-testid="git-diff" data-selectable>{#each lines as line, i (i)}<span class="ln" data-kind={line.kind}>{line.text}</span>{/each}</pre>
    {/if}
  {/if}
  {@render children?.()}
</div>

<style>
  .body {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: var(--s3);
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .diff {
    margin: 0;
    padding-block: var(--s1);
    border-radius: var(--r-md);
    background: var(--bg-2);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
    color: var(--fg);
    overflow-x: auto;
  }
  .ln {
    display: block;
    padding-inline: var(--s3);
    white-space: pre;
  }
  .ln[data-kind='hunk'] {
    color: var(--fg-2);
  }
  .ln[data-kind='add'] {
    background: var(--diff-ins);
  }
  .ln[data-kind='del'] {
    background: var(--diff-del);
  }
</style>
