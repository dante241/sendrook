// Content of the Git window over the fixture GUI. A Changes row shows its diff (lines tagged add / del).
// A conflicted request shows its title, subtitle, hint and field table with a kit `Segmented` Mine / Theirs
// per field. Mark Resolved sends the chosen sides, Use Mine / Use Theirs take a whole side, a non-request
// conflict shows both texts and Abort Merge aborts. Recent commits show sha, summary, author (or `you`)
// and age.
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_* |
// | AC-25.b | ac25_b_* |
// | AC-25.c | ac25_c_* |
// | AC-25.d | ac25_d_* |
// | AC-25.e | ac25_e_* |
// | AC-25.f | ac25_f_* |
// | AC-25.g | ac25_g_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { BRANCH, CHANGE_PATHS, CONFLICT_PATH, FIELDS, all, callsOf, changeFiles, changeRow, closeGit, find, gitConflict, gitFile, gitStatus, isDisabled, one, openGit, text, tr } from './helpers';

afterEach(closeGit);

/** Opens the fixture conflict from the Conflicts list. */
async function openConflict(): Promise<HTMLElement> {
  const row = await waitFor(() => {
    const r = all('git-conflict-row')[0];
    if (!r) throw new Error('no git-conflict-row');
    return r;
  });
  await fireEvent.click(row);
  await waitFor(() => expect(callsOf('git_conflict')).toContainEqual({ path: CONFLICT_PATH }));
  await waitFor(() => expect(all('git-conflict-field')).toHaveLength(4));
  return find('git-conflict-table');
}

const fieldRow = (key: string): HTMLElement => {
  const r = all('git-conflict-field').find((x) => x.dataset.field === key);
  if (!r) throw new Error(`no git-conflict-field ${key}`);
  return r;
};

const chosen = (row: HTMLElement): boolean => Array.from(row.querySelectorAll('[data-testid="git-keep"] button')).some((b) => b.getAttribute('aria-pressed') === 'true');

async function keep(key: string, side: 'mine' | 'theirs'): Promise<void> {
  await fireEvent.click(one(`git-keep-${side}`, fieldRow(key))!);
}

describe('AC-25 diff, conflict and recent commits', () => {
  it('ac25_a_a_changes_row_asks_git_diff_with_its_staged_side_and_tags_add_and_del_lines', async () => {
    await openGit();
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    await fireEvent.click(changeRow(CHANGE_PATHS[2]));
    await waitFor(() => expect(callsOf('git_diff')).toContainEqual({ path: CHANGE_PATHS[2], staged: false }));
    const diff = await find('git-diff');
    await waitFor(() => expect(diff.querySelectorAll('[data-kind="add"]').length).toBe(1));
    expect(diff.querySelectorAll('[data-kind="del"]')).toHaveLength(1);
    expect(text(diff.querySelector('[data-kind="add"]'))).toContain('c');
    expect(text(diff.querySelector('[data-kind="del"]'))).toContain('b');

    await fireEvent.click(changeRow(CHANGE_PATHS[0]));
    await waitFor(() => expect(callsOf('git_diff')).toContainEqual({ path: CHANGE_PATHS[0], staged: true }));
  });

  it('ac25_b_a_conflict_row_asks_git_conflict_and_shows_title_subtitle_and_hint', async () => {
    await openGit();
    await openConflict();
    expect(text(await find('git-conflict-title'))).toBe('create-order.req.yaml');
    const subtitle = text(one('git-conflict-subtitle'));
    expect(subtitle).toBe('Merge conflict · pulled 2 commits from origin');
    expect(subtitle).toBe(tr('en', 'git-conflict-subtitle', { commits: 2, remote: 'origin' }));
    const hint = 'Resolve field by field. Only the request this file describes is affected.';
    expect(hint).toBe(tr('en', 'git-conflict-hint'));
    expect(text(document.body)).toContain(hint);
  });

  it('ac25_c_table_has_mine_and_theirs_columns_four_fields_in_order_absent_values_and_a_segmented_keep', async () => {
    await openGit();
    const table = await openConflict();
    expect(text(table)).toContain(`Mine (${BRANCH})`);
    expect(text(table)).toContain('Theirs (origin/main)');
    expect(text(table)).toContain(tr('en', 'git-conflict-mine', { branch: BRANCH }));
    expect(all('git-conflict-field').map((r) => r.dataset.field)).toEqual(FIELDS);
    expect(text(fieldRow('url'))).toContain('{{baseUrl}}/v2/orders');
    expect(text(fieldRow('url'))).toContain('{{baseUrl}}/orders');

    for (const key of ['headers.Idempotency-Key', 'settings.timeout']) {
      const absent = one('git-conflict-absent', fieldRow(key));
      expect(absent, key).not.toBeNull();
      expect(text(absent)).toBe(tr('en', 'git-conflict-absent'));
    }
    expect(one('git-conflict-absent', fieldRow('url'))).toBeNull();
    expect(text(table)).not.toContain('—');

    for (const key of FIELDS) {
      const seg = one('git-keep', fieldRow(key))!;
      expect(seg, key).not.toBeNull();
      expect(seg.getAttribute('role')).toBe('group');
      expect(seg.classList.contains('seg'), `${key} git-keep is the kit Segmented`).toBe(true);
      const buttons = Array.from(seg.querySelectorAll('button'));
      expect(buttons.map((b) => b.dataset.testid)).toEqual(['git-keep-mine', 'git-keep-theirs']);
      expect(buttons.map((b) => text(b))).toEqual(['Mine', 'Theirs']);
      expect(buttons.map((b) => text(b))).toEqual([tr('en', 'git-keep-mine'), tr('en', 'git-keep-theirs')]);
      for (const b of buttons) expect(b.hasAttribute('aria-pressed'), `${key} ${b.dataset.testid}`).toBe(true);
    }
  });

  it('ac25_d_mark_resolved_is_off_until_every_field_has_a_side_then_sends_fields_keep', async () => {
    await openGit();
    await openConflict();
    const resolved = await find('git-mark-resolved');
    expect(text(resolved)).toBe(tr('en', 'git-mark-resolved'));
    expect(
      all('git-conflict-field').some((r) => !chosen(r)),
      'a fresh conflict has fields without a side',
    ).toBe(true);
    expect(isDisabled(resolved)).toBe(true);

    await keep('url', 'mine');
    await keep('headers.Idempotency-Key', 'mine');
    await keep('settings.timeout', 'theirs');
    if (!chosen(fieldRow('body.currency'))) expect(isDisabled(one('git-mark-resolved')), 'one field left').toBe(true);
    await keep('body.currency', 'theirs');
    await waitFor(() => expect(isDisabled(one('git-mark-resolved'))).toBe(false));
    await fireEvent.click(one('git-mark-resolved')!);
    await waitFor(() => expect(callsOf('git_resolve')).toHaveLength(1));
    expect(callsOf('git_resolve')[0]).toEqual({
      path: CONFLICT_PATH,
      resolution: {
        type: 'fields',
        keep: { url: 'ours', 'headers.Idempotency-Key': 'ours', 'body.currency': 'theirs', 'settings.timeout': 'theirs' },
      },
    });
  });

  it('ac25_e_use_mine_sends_ours_and_use_theirs_sends_theirs', async () => {
    await openGit();
    await openConflict();
    const mine = await find('git-use-mine');
    expect(text(mine)).toBe(tr('en', 'git-use-mine'));
    await fireEvent.click(mine);
    await waitFor(() => expect(callsOf('git_resolve')).toEqual([{ path: CONFLICT_PATH, resolution: { type: 'ours' } }]));

    const theirs = await find('git-use-theirs');
    expect(text(theirs)).toBe(tr('en', 'git-use-theirs'));
    await fireEvent.click(theirs);
    await waitFor(() => expect(callsOf('git_resolve')).toHaveLength(2));
    expect(callsOf('git_resolve')[1]).toEqual({ path: CONFLICT_PATH, resolution: { type: 'theirs' } });
  });

  it('ac25_f_a_non_request_conflict_shows_both_texts_and_abort_merge_runs_git_merge_abort', async () => {
    const path = 'sendrook.yaml';
    const oursText = 'name: Shop Mine\nversion: 2\n';
    const theirsText = 'name: Shop Theirs\nversion: 3\n';
    await openGit({
      handlers: {
        git_status: () => gitStatus({ files: [...changeFiles(), gitFile(path, 'conflicted', false, true)] }),
        git_conflict: () => gitConflict({ path, item: null, base: null, ours: null, theirs: null, fields: [], ours_text: oursText, theirs_text: theirsText }),
      },
    });
    const row = await waitFor(() => {
      const r = all('git-conflict-row').find((x) => text(x).includes(path));
      if (!r) throw new Error('no sendrook.yaml conflict row');
      return r;
    });
    await fireEvent.click(row);
    await waitFor(() => expect(callsOf('git_conflict')).toContainEqual({ path }));
    const both = await find('git-conflict-text');
    expect(text(both)).toContain('name: Shop Mine');
    expect(text(both)).toContain('name: Shop Theirs');
    expect(text(both).indexOf('Shop Mine')).toBeLessThan(text(both).indexOf('Shop Theirs'));
    expect(all('git-conflict-field')).toHaveLength(0);

    const abort = await find('git-merge-abort');
    expect(text(abort)).toBe(tr('en', 'git-merge-abort'));
    await fireEvent.click(abort);
    await waitFor(() => expect(callsOf('git_merge_abort')).toHaveLength(1));
  });

  it('ac25_g_three_log_rows_with_sha_summary_author_and_age_and_you_for_mine', async () => {
    await openGit();
    await waitFor(() => expect(all('git-log-row')).toHaveLength(3));
    const [first, mine, last] = all('git-log-row');
    expect(text(first)).toContain('9de62d2');
    expect(text(first)).toContain('chore: rename staging host');
    expect(text(first)).toMatch(/\ban\s*·\s*2h\b/);
    expect(text(mine)).toContain('f690551');
    expect(text(mine)).toContain(tr('en', 'git-log-you'));
    expect(text(mine)).toMatch(/\byou\s*·\s*5h\b/);
    expect(text(mine)).not.toContain('Ada');
    expect(text(last)).toMatch(/\bminh\s*·\s*1d\b/);
  });
});
