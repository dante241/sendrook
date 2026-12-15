<script lang="ts">
  // The recent commits of the Git window, newest first: short sha, summary, then the author (`you` for
  // the user's own) and how long ago, in the UI language's short units. Nothing shows without commits.
  import type { GitCommit } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import Card from '../../ui/Card.svelte';
  import Table from '../../ui/Table.svelte';

  let { commits }: { commits: readonly GitCommit[] } = $props();

  const MINUTE = 60_000;
  const HOUR = 60 * MINUTE;
  const DAY = 24 * HOUR;

  /** Whole minutes, hours or days since `ms` (at least one minute). */
  function age(ms: number, now: number): string {
    const ago = Math.max(MINUTE, now - ms);
    const [value, unit]: [number, string] = ago < HOUR ? [ago / MINUTE, 'minute'] : ago < DAY ? [ago / HOUR, 'hour'] : [ago / DAY, 'day'];
    return new Intl.NumberFormat(currentLang(), { style: 'unit', unit, unitDisplay: 'narrow' }).format(Math.floor(value));
  }

  const now = $derived.by(() => {
    void commits;
    return Date.now();
  });
</script>

{#if commits.length}
  <section class="log" aria-labelledby="git-log-heading">
    <h2 class="h2" id="git-log-heading">{t('git-log-heading')}</h2>
    <Card>
      <Table>
        <tbody>
          {#each commits as c (c.id)}
            <!-- The trailing space keeps the cells apart in the row's text (copy, screen readers); a space
                 at the end of a line is not drawn. -->
            <tr data-testid="git-log-row">
              <td class="mono sha">{c.short}{' '}</td>
              <td class="summary" title={c.summary}>{c.summary}{' '}</td>
              <td class="dim who">{c.mine ? t('git-log-you') : c.author} · {age(c.time_ms, now)}</td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </Card>
  </section>
{/if}

<style>
  .log {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  .sha,
  .who {
    inline-size: 1%;
    white-space: nowrap;
  }
  /* Takes the rest of the row and ends in an ellipsis instead of widening the table. */
  .summary {
    inline-size: 100%;
    max-inline-size: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
