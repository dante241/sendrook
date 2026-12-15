<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import type { ErrorInfo, SyncGroup, SyncPlan_Serialize, SyncReport_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { current, refreshSpecs, specs } from '../../stores/apidesign';
  import { env } from '../../stores/env';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Check from '../../ui/Check.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';

  // Sync Collection, in the look of the Import sheet: the engine previews the open spec against the
  // collection picked in the pop-up (its first linked one, else a new collection) and the sheet shows
  // the plan in five sections. Added, updated and moved requests start checked, requests no longer in
  // the spec start unchecked; a kept edit stays the user's unless Use Spec is picked. Apply commits the
  // plan id with the checked keys, the Use Spec keys and the vars revision shown; an empty plan that
  // only links the collection still applies (nothing included). Done: the sheet closes and the
  // window's status message offers Undo, which the engine reverts in one step, deletions included.
  // A commit or an undo writes the vars revision, so both read the environments again for the next
  // sync of this window. A request changed since the preview: the sheet says so and previews again.
  let { onclose }: { onclose: () => void } = $props();

  type Choice = 'mine' | 'spec';
  const CHOICES = [
    { value: 'mine', labelKey: 'apidesign-sync-keep-mine' },
    { value: 'spec', labelKey: 'apidesign-sync-use-spec' },
  ] as const;
  /** The pop-up value of "New collection" (collection ids are never empty). */
  const NEW = '';

  const uid = $props.id();
  const path = untrack(() => get(current)?.path ?? '');
  const links = $derived($specs.find((s) => s.path === path)?.collections ?? []);
  let into = $state(untrack(() => get(specs).find((s) => s.path === path)?.collections[0]?.collection ?? NEW));
  const targets = $derived([
    ...links.map((l) => ({ value: l.collection, label: l.name })),
    { value: NEW, label: t('apidesign-sync-target-new') },
  ]);

  let plan = $state<SyncPlan_Serialize | null>(null);
  /** Include checkbox per `add:` / `upd:` / `mov:` / `del:` key of the current plan. */
  let included = $state<Record<string, boolean>>({});
  /** Keep Mine / Use Spec per `con:` key of the current plan. */
  let chosen = $state<Record<string, Choice>>({});
  let error = $state<ErrorInfo | null>(null);
  let busy = $state(false);

  const rowCount = $derived(
    plan ? plan.added.length + plan.updated.length + plan.conflicts.length + plan.moved.length + plan.orphaned.length : 0,
  );
  const include = $derived(Object.keys(included).filter((k) => included[k]));
  const theirs = $derived(Object.keys(chosen).filter((k) => chosen[k] === 'spec'));
  const canApply = $derived(!!plan && !busy && (include.length > 0 || theirs.length > 0 || plan.relink));

  const groupName = (g: SyncGroup) => t(`apidesign-sync-group-${g}`);

  async function preview(): Promise<void> {
    busy = true;
    error = null;
    try {
      const next = await ipc.call('spec_sync_preview', { path, collection: into === NEW ? null : into });
      const keys: Record<string, boolean> = {};
      for (const r of [...next.added, ...next.updated, ...next.moved]) keys[r.key] = true;
      for (const r of next.orphaned) keys[r.key] = false;
      const choices: Record<string, Choice> = {};
      for (const c of next.conflicts) choices[c.key] = 'mine';
      plan = next;
      included = keys;
      chosen = choices;
    } catch (e) {
      plan = null;
      error = errorInfo(e);
    } finally {
      busy = false;
    }
  }

  async function undo(report: SyncReport_Serialize): Promise<void> {
    const undone = await ipc.call('spec_sync_undo', { undo: report.undo });
    notify.status('apidesign-sync-undone', {}, { warnings: undone.warnings });
    await Promise.all([refreshSpecs(), env.load()]);
  }

  async function apply(): Promise<void> {
    if (!plan || !canApply) return;
    busy = true;
    error = null;
    try {
      if (!get(env.snapshot)) await env.load();
      const expectedVarsRevision = get(env.snapshot)?.revision ?? 0;
      const report = await ipc.call('spec_sync_commit', { id: plan.id, include, theirs, expectedVarsRevision });
      onclose();
      notify.status(
        'apidesign-sync-done',
        { created: report.created.length, updated: report.updated.length, deleted: report.deleted.length },
        { undo: () => undo(report), warnings: report.warnings },
      );
      await Promise.all([refreshSpecs(), env.load()]);
    } catch (e) {
      const info = errorInfo(e);
      if (info.code === 'spec.sync_stale') await preview();
      // A failed new preview keeps its own error.
      error ??= info;
      if (info.code === 'vars.stale_revision') await env.load();
    } finally {
      busy = false;
    }
  }

  onMount(() => void preview());
</script>

{#snippet check(key: string, name: string)}
  <td class="cc">
    <Check bind:checked={included[key]} label={t('apidesign-sync-include', { name })} />
  </td>
{/snippet}

{#snippet section(id: string, labelKey: string, count: number)}
  <span class="count" class:none={count === 0}>
    <b id="{uid}-{id}">{t(labelKey)}</b>
    <span class="n">{count}</span>
  </span>
{/snippet}

<Sheet title={t('apidesign-sync-title')} width="lg" flush testid="spec-sync-sheet" {onclose}>
  {#snippet head(titleId)}
    <header class="head">
      <b id={titleId}>{t('apidesign-sync-title')}</b>
      <span class="cap mono">{path}</span>
    </header>
  {/snippet}

  <div class="review">
    <div class="left">
      {#if plan && rowCount === 0}
        <p class="state" data-testid={plan.relink ? 'spec-sync-relink' : 'spec-sync-nothing'}>
          {t(plan.relink ? 'apidesign-sync-relink' : 'apidesign-sync-nothing')}
        </p>
      {:else if plan}
        <section data-testid="spec-sync-added">
          {@render section('added', 'apidesign-sync-added', plan.added.length)}
          {#if plan.added.length > 0}
            <div class="frame">
              <Table aria-labelledby="{uid}-added">
                <tbody>
                  {#each plan.added as row (row.key)}
                    <tr data-testid="spec-sync-row" data-key={row.key} class={{ off: !included[row.key] }}>
                      {@render check(row.key, row.name)}
                      <td class="item"><b>{row.name}</b></td>
                      <td class="mono dim">{row.operation}</td>
                      <td class="dim">{row.folder ?? ''}</td>
                    </tr>
                  {/each}
                </tbody>
              </Table>
            </div>
          {/if}
        </section>

        <section data-testid="spec-sync-updated">
          {@render section('updated', 'apidesign-sync-updated', plan.updated.length)}
          {#if plan.updated.length > 0}
            <div class="frame">
              <Table aria-labelledby="{uid}-updated">
                <tbody>
                  {#each plan.updated as row (row.key)}
                    <tr data-testid="spec-sync-row" data-key={row.key} class={{ off: !included[row.key] }}>
                      {@render check(row.key, row.name)}
                      <td class="item"><b>{row.name}</b></td>
                      <td class="dim">{row.groups.map(groupName).join(', ')}</td>
                    </tr>
                  {/each}
                </tbody>
              </Table>
            </div>
          {/if}
        </section>

        <section data-testid="spec-sync-conflicts">
          {@render section('conflicts', 'apidesign-sync-conflicts', plan.conflicts.length)}
          {#if plan.conflicts.length > 0}
            <div class="frame">
              <Table aria-labelledby="{uid}-conflicts">
                <thead>
                  <tr>
                    <th></th>
                    <th>{t('apidesign-sync-keep-mine')}</th>
                    <th>{t('apidesign-sync-use-spec')}</th>
                    <th class="choice"></th>
                  </tr>
                </thead>
                <tbody>
                  {#each plan.conflicts as row (row.key)}
                    <tr data-testid="spec-sync-row" data-key={row.key}>
                      <td class="item">
                        <b>{row.name}</b>
                        <span class="dim">{groupName(row.group)}</span>
                      </td>
                      <td class="preview mono" class:dim={chosen[row.key] === 'spec'} data-testid="spec-sync-ours" title={row.ours}>
                        {row.ours}
                      </td>
                      <td class="preview mono" class:dim={chosen[row.key] !== 'spec'} data-testid="spec-sync-theirs" title={row.theirs}>
                        {row.theirs}
                      </td>
                      <td class="choice">
                        <Segmented
                          options={CHOICES}
                          bind:value={chosen[row.key]}
                          size="sm"
                          label={t('apidesign-sync-choice', { name: row.name, group: groupName(row.group) })}
                          testid="spec-sync-conflict-choice"
                        />
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </Table>
            </div>
          {/if}
        </section>

        <section data-testid="spec-sync-moved">
          {@render section('moved', 'apidesign-sync-moved', plan.moved.length)}
          {#if plan.moved.length > 0}
            <div class="frame">
              <Table aria-labelledby="{uid}-moved">
                <tbody>
                  {#each plan.moved as row (row.key)}
                    <tr data-testid="spec-sync-row" data-key={row.key} class={{ off: !included[row.key] }}>
                      {@render check(row.key, row.name)}
                      <td class="item"><b>{row.name}</b></td>
                      <td class="mono dim">{t('apidesign-sync-move', { from: row.from, to: row.to })}</td>
                    </tr>
                  {/each}
                </tbody>
              </Table>
            </div>
          {/if}
        </section>

        <section data-testid="spec-sync-orphaned">
          {@render section('orphaned', 'apidesign-sync-orphaned', plan.orphaned.length)}
          {#if plan.orphaned.length > 0}
            <div class="frame">
              <Table aria-labelledby="{uid}-orphaned">
                <tbody>
                  {#each plan.orphaned as row (row.key)}
                    <tr data-testid="spec-sync-row" data-key={row.key} class={{ off: !included[row.key] }}>
                      {@render check(row.key, row.name)}
                      <td class="item"><b>{row.name}</b></td>
                      <td class="mono dim">{row.operation}</td>
                    </tr>
                  {/each}
                </tbody>
              </Table>
            </div>
          {/if}
        </section>
      {/if}
    </div>
    <div class="right">
      <div class="box">
        <div class="frow">
          <span class="l" id="{uid}-target">{t('apidesign-sync-target')}</span>
          <PopUp
            testid="spec-sync-target"
            options={targets}
            bind:value={into}
            disabled={busy}
            onchange={() => void preview()}
            aria-labelledby="{uid}-target"
          />
        </div>
      </div>
      {#if plan && plan.warnings.length > 0}
        <b id="{uid}-warnings" class="count">{t('apidesign-sync-warnings', { count: plan.warnings.length })}</b>
        <div class="frame">
          <Table aria-labelledby="{uid}-warnings">
            <tbody>
              {#each plan.warnings as w, i (i)}
                <tr data-testid="spec-sync-warning" data-code={w.code}>
                  <td class="wrap"><span class="st warn mid">{tCode(w.code, w.args)}</span></td>
                </tr>
              {/each}
            </tbody>
          </Table>
        </div>
      {/if}
      {#if error}
        <p class="error" role="alert" data-testid="spec-sync-error" data-code={error.code}>
          {tCode(error.code, { message: error.message, ...error.detail })}
        </p>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <Button testid="spec-sync-cancel" onclick={onclose}>{t('apidesign-sync-cancel')}</Button>
    {#if plan && (rowCount > 0 || plan.relink)}
      <Button variant="default" testid="spec-sync-apply" disabled={!canApply} onclick={apply}>{t('apidesign-sync-apply')}</Button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .head {
    display: flex;
    flex-direction: column;
    padding: var(--s4) calc(var(--s1) * 4.5) var(--s2);
  }
  .head b {
    font-size: var(--fs-chrome);
    font-weight: var(--fw-bold);
    line-height: var(--lh-normal);
  }
  .head .cap {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .review {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--s1) * 3.5);
    padding: var(--s2) calc(var(--s1) * 4.5) 0;
  }
  .left,
  .right {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .left {
    flex: 1 1 calc(var(--s1) * 120);
    gap: calc(var(--s1) * 2.5);
  }
  .right {
    flex: 1 1 calc(var(--s1) * 70);
    gap: var(--s2);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .frame {
    overflow: hidden;
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .count {
    font-size: var(--fs-note);
    font-weight: var(--fw-bold);
  }
  .count .n {
    margin-inline-start: var(--s1);
    font-weight: var(--fw-regular);
    color: var(--fg-2);
  }
  .count.none b {
    color: var(--fg-2);
  }
  td b {
    font-weight: var(--fw-semibold);
  }
  .item,
  .preview {
    max-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .choice {
    inline-size: calc(var(--s1) * 50);
  }
  /* A row left out of the sync: its name reads secondary, like the rest of its cells. */
  .off b {
    color: var(--fg-2);
  }
  .wrap {
    white-space: normal;
    height: auto;
    padding: calc(var(--s1) * 1.75) var(--s2);
  }
  .state {
    margin: 0;
    color: var(--fg-2);
  }
  .error {
    margin: 0;
    color: var(--err);
  }
</style>
