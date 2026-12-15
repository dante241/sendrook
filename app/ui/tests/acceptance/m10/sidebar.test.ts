// Git status letters on the main window's sidebar rows. `items` marks show as `A` / `M` / `!` with
// `data-git`, a translated title and aria-label. Rows keep their height and their name, and a `git://changed`
// event updates the letters without reloading the tree.
//
// | Clause  | Tests |
// | AC-21.a | ac21_a_* |
// | AC-21.b | ac21_b_* (mono / 600 / dim is fidelity AC-28.b) |
// | AC-21.c | ac21_c_* (cutting long names is fidelity AC-28.b) |
// | AC-21.d | ac21_d_* |

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { SOURCES } from '../design-css';
import { callCount, defaultRequests, row } from '../harness';
import { ID, bootMain, gitChanged, mainStatus, markOf, text, tr } from './helpers';

/** `Users` conflicted, `List users` modified, `Stats` new (sorted by id). */
const ITEMS = [
  { id: ID.users, mark: 'conflicted' },
  { id: ID.list, mark: 'modified' },
  { id: ID.stats, mark: 'new' },
];

const CASES: Array<[string, string, string]> = [
  [ID.stats, 'new', 'A'],
  [ID.list, 'modified', 'M'],
  [ID.users, 'conflicted', '!'],
];

describe('AC-21 status letters on sidebar rows', () => {
  it('ac21_a_new_modified_conflicted_rows_show_a_m_bang_with_data_git_and_unmarked_rows_none', async () => {
    await bootMain({ git_status: () => mainStatus({ items: ITEMS }) });
    for (const [id, mark, letter] of CASES) {
      const r = await row(id);
      await waitFor(() => expect(markOf(r), `${id} mark`).not.toBeNull());
      expect(text(markOf(r))).toBe(letter);
      expect(text(markOf(r))).toBe(tr('en', `git-letter-${mark}`));
      expect(markOf(r)!.dataset.git).toBe(mark);
    }
    expect(markOf(await row(ID.del))).toBeNull();
    expect(markOf(await row(ID.admin))).toBeNull();
  });

  it('ac21_b_the_letter_has_a_translated_title_and_aria_label', async () => {
    await bootMain({ git_status: () => mainStatus({ items: ITEMS }) });
    const names: Record<string, string> = { new: 'New', modified: 'Modified', conflicted: 'Conflict' };
    for (const [id, mark] of CASES) {
      const r = await row(id);
      const el = await waitFor(() => {
        const m = markOf(r);
        if (!m) throw new Error(`no mark on ${id}`);
        return m;
      });
      expect(el.getAttribute('title')).toBe(names[mark]);
      expect(el.getAttribute('aria-label')).toBe(names[mark]);
      expect(el.getAttribute('title')).toBe(tr('en', `git-mark-${mark}`));
    }
  });

  it('ac21_c_row_height_stays_28_px_and_a_marked_row_keeps_its_name', async () => {
    expect(SOURCES['lib/components/sidebar/Sidebar.svelte']).toMatch(/\bROW_PX\s*=\s*28\b/);
    await bootMain({ git_status: () => mainStatus({ items: ITEMS }) });
    const r = await row(ID.list);
    await waitFor(() => expect(markOf(r)).not.toBeNull());
    const name = defaultRequests()[ID.list].name as string;
    expect(text(r)).toContain(name);
    expect(text(markOf(r))).not.toContain(name);
  });

  it('ac21_d_git_changed_updates_the_letters_without_calling_workspace_tree', async () => {
    const { world } = await bootMain({ git_status: () => mainStatus({ items: ITEMS }) });
    const list = await row(ID.list);
    await waitFor(() => expect(text(markOf(list))).toBe('M'));
    const trees = callCount('workspace_tree');

    await gitChanged(mainStatus({ items: [{ id: ID.list, mark: 'conflicted' }] }), world.label);
    await waitFor(() => expect(text(markOf(list))).toBe('!'));
    expect(markOf(list)!.dataset.git).toBe('conflicted');
    expect(markOf(await row(ID.stats))).toBeNull();
    expect(markOf(await row(ID.users))).toBeNull();
    expect(callCount('workspace_tree')).toBe(trees);
  });
});
