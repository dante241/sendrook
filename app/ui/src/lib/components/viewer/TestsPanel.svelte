<script lang="ts" module>
  import type { TestResult } from '../../bindings';

  /** The Tests tab count: `passed/total`, empty when nothing ran, and whether any test failed. */
  export function testsCount(tests: readonly TestResult[] | undefined): { label: string; failed: boolean } {
    const total = tests?.length ?? 0;
    const passed = tests?.filter((r) => r.passed).length ?? 0;
    return { label: total > 0 ? `${passed}/${total}` : '', failed: passed < total };
  }
</script>

<script lang="ts">
  import type { Diagnostic } from '../../bindings';
  import { currentLang, t, tCode } from '../../i18n';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Table from '../../ui/Table.svelte';

  // The send's tests and assertions, in run order: a mark (✓ passed, error dot failed), the name with the
  // failure reason below it, where it came from and how long it took. Scripts skipped in an untrusted
  // workspace are named above the list.
  let { tests, warnings }: { tests: readonly TestResult[]; warnings: readonly Diagnostic[] } = $props();

  const skipped = $derived(warnings.find((w) => w.code === 'script.skipped_untrusted'));

  /** Run time in ms with one decimal, by the UI language (`0.4 ms`, `0,4 ms`). */
  function time(us: number): string {
    const ms = new Intl.NumberFormat(currentLang(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(us / 1000);
    return t('tests-time', { ms });
  }

  /** Why a test failed: an assertion's coded reason in the UI language, else the engine's text. */
  function why(r: TestResult): string | null | undefined {
    return r.reason ? tCode(r.reason.code, r.reason.args ?? undefined) : r.error;
  }
</script>

<div class="tests" data-testid="tests-panel">
  {#if skipped}
    <p class="skipped" data-testid="tests-skipped" role="status">
      <Icon name="circle-alert" size={14} />
      <span>{t('tests-skipped', { count: skipped.args?.count ?? '' })}</span>
    </p>
  {/if}
  {#if tests.length === 0}
    <Empty data-testid="tests-empty">{t('tests-empty')}</Empty>
  {:else}
    <div class="fill" data-selectable>
      <Table>
        <colgroup><col class="mark" /><col /><col class="source" /><col class="time" /></colgroup>
        <thead>
          <tr>
            <th aria-label={t('tests-col-result')}></th>
            <th>{t('tests-col-test')}</th>
            <th>{t('tests-col-source')}</th>
            <th>{t('tests-col-time')}</th>
          </tr>
        </thead>
        <tbody>
          {#each tests as r, i (i)}
            <tr data-testid="tests-row" data-passed={String(r.passed)} data-source={r.source} class:fail={!r.passed}>
              <td class="mark">
                {#if r.passed}<Icon name="check" size={12} />{:else}<span class="dot" aria-hidden="true"></span>{/if}<span
                  class="visually-hidden">{t(r.passed ? 'tests-passed' : 'tests-failed')}</span
                >
              </td>
              <td class="name"
                ><span class="title" title={r.name}>{r.name}</span>{#if !r.passed && why(r)}<span
                    class="mono reason"
                    data-testid="tests-row-error"
                    title={why(r)}>{why(r)}</span
                  >{/if}</td
              >
              <td class="dim">{t(r.source === 'script' ? 'tests-source-script' : 'tests-source-assertion')}</td>
              <td class="mono dim">{time(r.elapsed_us)}</td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </div>
  {/if}
</div>

<style>
  .tests {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    min-block-size: 0;
  }
  .fill {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  .skipped {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--s1);
    margin: 0;
    padding: var(--s15) var(--s2);
    border-block-end: var(--hairline) solid var(--sep);
    border-inline-start: calc(var(--hairline) * 2) solid var(--warn);
    background: var(--bg-3);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
  col.mark {
    inline-size: calc(var(--s1) * 8.5);
  }
  col.source {
    inline-size: calc(var(--s1) * 22.5);
  }
  col.time {
    inline-size: calc(var(--s1) * 17.5);
  }
  td.mark {
    color: var(--ok);
    text-align: center;
  }
  .dot {
    display: inline-block;
    inline-size: var(--s15);
    block-size: var(--s15);
    border-radius: var(--r-pill);
    background: var(--err);
  }
  /* The name and the reason under it are lines of their own: a long one ends in an ellipsis, its full
     text is the tooltip. */
  .title,
  .reason {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .reason {
    margin-block-start: var(--s05);
    color: var(--fg-2);
  }
  tr.fail .title {
    color: var(--err);
  }
  .dim {
    color: var(--fg-2);
  }
</style>
