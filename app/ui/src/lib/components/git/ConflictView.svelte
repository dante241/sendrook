<script lang="ts">
  // One conflicted file of a merge in the Git window, read with `git_conflict`. A request file shows the
  // fields the two sides changed differently (as the engine lists them) with a Mine / Theirs choice
  // each; Mark Resolved sends the choices once every field has one. Any other file shows both texts.
  // Use Mine / Use Theirs take one whole side; Abort Merge (while a merge runs) gives the merge up.
  // `children` renders below the conflict in the same scroll area (recent commits).
  import type { Snippet } from 'svelte';
  import type { ErrorInfo, GitConflict, GitRepo, GitSide } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { abortMerge, resolve } from '../../stores/git';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Table from '../../ui/Table.svelte';

  let { path, repo, children }: { path: string; repo: GitRepo; children?: Snippet } = $props();

  const SIDES: readonly { value: GitSide | ''; labelKey: string; testid: string }[] = [
    { value: 'ours', labelKey: 'git-keep-mine', testid: 'git-keep-mine' },
    { value: 'theirs', labelKey: 'git-keep-theirs', testid: 'git-keep-theirs' },
  ];

  let conflict = $state<GitConflict | null>(null);
  let failed = $state<ErrorInfo | null>(null);
  /** Side kept for each field key. */
  let keep = $state<Record<string, GitSide>>({});
  /** Number of the latest read sent; an older one answering late is dropped. */
  let reads = 0;

  $effect(() => {
    const asked = path;
    const read = ++reads;
    conflict = null;
    failed = null;
    keep = {};
    ipc
      .call('git_conflict', { path: asked })
      .then((c) => {
        if (read === reads) conflict = c;
      })
      .catch((e) => {
        if (read === reads) failed = errorInfo(e);
      });
  });

  const name = $derived(path.split('/').at(-1) ?? path);
  const merging = $derived(repo.merging ?? null);
  const fields = $derived(conflict?.fields ?? []);
  const complete = $derived(fields.length > 0 && fields.every((f) => keep[f.key] !== undefined));
  const mineLabel = $derived(t('git-conflict-mine', { branch: repo.branch ?? repo.head ?? '' }));
  const theirsLabel = $derived(t('git-conflict-theirs', { theirs: merging?.theirs ?? repo.upstream ?? '' }));

  function markResolved() {
    void resolve(path, { type: 'fields', keep: Object.fromEntries(fields.map((f) => [f.key, keep[f.key]])) });
  }
</script>

<header class="tbar">
  <span class="title">
    <b data-testid="git-conflict-title" title={name}>{name}</b>
    {#if merging}
      <span data-testid="git-conflict-subtitle">{t('git-conflict-subtitle', { commits: merging.commits, remote: merging.remote ?? merging.theirs })}</span>
    {/if}
  </span>
  <span class="sp"></span>
  <Button testid="git-use-mine" disabled={!conflict} onclick={() => void resolve(path, { type: 'ours' })}>{t('git-use-mine')}</Button>
  <Button testid="git-use-theirs" disabled={!conflict} onclick={() => void resolve(path, { type: 'theirs' })}>{t('git-use-theirs')}</Button>
  {#if fields.length}
    <Button variant="default" testid="git-mark-resolved" disabled={!complete} onclick={markResolved}>{t('git-mark-resolved')}</Button>
  {/if}
</header>
{#if fields.length || merging}
  <div class="bar">
    {#if fields.length}<span class="cap hint">{t('git-conflict-hint')}</span>{/if}
    <span class="sp"></span>
    {#if merging}
      <Button size="sm" testid="git-merge-abort" onclick={() => void abortMerge()}>{t('git-merge-abort')}</Button>
    {/if}
  </div>
{/if}
<div class="body">
  {#if failed}
    <Empty tone="error" data-code={failed.code}>{tCode(failed.code, failed.detail)}</Empty>
  {:else if conflict && fields.length}
    <Card>
      <Table testid="git-conflict-table">
        <thead>
          <tr>
            <th class="key">{t('git-conflict-field')}</th>
            <th>{mineLabel}</th>
            <th>{theirsLabel}</th>
            <th class="keep">{t('git-conflict-keep')}</th>
          </tr>
        </thead>
        <tbody>
          {#each fields as f (f.key)}
            <tr data-testid="git-conflict-field" data-field={f.key}>
              <td class="value">{f.key}</td>
              {#each [f.ours, f.theirs] as value, i (i)}
                {#if value === null || value === undefined}
                  <td class="dim" data-testid="git-conflict-absent">{t('git-conflict-absent')}</td>
                {:else}
                  <td class="mono value">{value}</td>
                {/if}
              {/each}
              <td class="keep">
                <Segmented
                  options={SIDES}
                  value={keep[f.key] ?? ''}
                  label={f.key}
                  testid="git-keep"
                  onchange={(side) => {
                    if (side) keep[f.key] = side;
                  }}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </Card>
  {:else if conflict}
    <div class="texts" data-testid="git-conflict-text">
      {#each [{ label: mineLabel, text: conflict.ours_text }, { label: theirsLabel, text: conflict.theirs_text }] as side, i (i)}
        <section class="side-text" aria-label={side.label}>
          <span class="cap">{side.label}</span>
          {#if side.text === null || side.text === undefined}
            <span class="cap">{t('git-conflict-absent')}</span>
          {:else}
            <pre class="code file" data-selectable>{side.text}</pre>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
  {@render children?.()}
</div>

<style>
  /* A narrow window cuts the subtitle with its ellipsis rather than at the title's edge; the end padding
     keeps the last glyph's ink inside the title, which clips. */
  .title > span {
    min-inline-size: 0;
    padding-inline-end: var(--s05);
  }
  .hint {
    min-inline-size: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .body {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    padding: calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .key {
    inline-size: 18%;
  }
  /* The Keep column holds its switch (150 px as on the artboard); the two sides share the rest. */
  .keep {
    inline-size: calc(var(--s1) * 37.5);
    white-space: nowrap;
  }
  .value {
    overflow-wrap: anywhere;
  }
  .texts {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--s3);
  }
  .side-text {
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .file {
    margin: 0;
    padding: var(--s2) var(--s3);
    border-radius: var(--r-md);
    background: var(--bg-2);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
    color: var(--fg);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
