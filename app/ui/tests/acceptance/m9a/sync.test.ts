// The Sync Collection sheet over the plan of scenario S: preview into the first linked collection (or a
// new one), the target pop-up, five sections with their default choices, Keep Mine / Use Spec on kept
// edits, Apply with the chosen keys and the vars revision, the status message with Undo, empty and
// relink-only plans, coded errors, plan warnings, the stale badge and the list refresh after commit and
// undo.
//
// | Clause      | Tests |
// | AC-30.a–k   | ac30_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { specs } from '../../../src/lib/stores/apidesign';
import {
  COLL,
  PLAN_ID,
  R,
  UNDO,
  USERS,
  VARS_REVISION,
  all,
  calls,
  checkbox,
  closeApiDesign,
  emptyPlan,
  errorInfo,
  find,
  linkedList,
  one,
  openApiDesign,
  specList,
  syncPlan,
  syncReport,
  syncRow,
  text,
  tr,
  type ApiDesignOptions,
  type Json,
} from './helpers';

afterEach(closeApiDesign);

async function openSync(opts: ApiDesignOptions = {}): Promise<HTMLElement> {
  await openApiDesign({ ...opts, handlers: { spec_list: () => linkedList(), ...opts.handlers } });
  await waitFor(() => expect(one('spec-sync-open')?.hasAttribute('disabled')).toBe(false));
  await fireEvent.click(one('spec-sync-open')!);
  const sheet = await find('spec-sync-sheet');
  await waitFor(() => expect(calls('spec_sync_preview').length).toBeGreaterThan(0));
  return sheet;
}

async function planShown(): Promise<void> {
  await waitFor(() => expect(all('spec-sync-row').length).toBeGreaterThan(0));
}

const commitArgs = () => calls('spec_sync_commit').at(-1) as Json;
const sorted = (xs: string[]) => [...xs].sort();

describe('AC-30 Sync Collection', () => {
  it('ac30_a_opening_previews_into_the_first_linked_collection', async () => {
    await openSync();
    expect(calls('spec_sync_preview')).toEqual([{ path: USERS, collection: COLL }]);
  });

  it('ac30_a_without_a_link_previews_into_a_new_collection', async () => {
    await openSync({ handlers: { spec_list: () => specList() } });
    expect(calls('spec_sync_preview')).toEqual([{ path: USERS, collection: null }]);
  });

  it('ac30_b_target_lists_the_linked_collections_and_new_collection_and_previews_again', async () => {
    await openSync();
    const target = (await find('spec-sync-target')) as HTMLSelectElement;
    const labels = Array.from(target.options).map((o) => text(o));
    expect(labels).toEqual(['Pets API', tr('en', 'apidesign-sync-target-new')]);
    const fresh = Array.from(target.options).find((o) => text(o) === tr('en', 'apidesign-sync-target-new'))!;
    await fireEvent.change(target, { target: { value: fresh.value } });
    await waitFor(() => expect(calls('spec_sync_preview')).toHaveLength(2));
    expect(calls('spec_sync_preview')[1]).toEqual({ path: USERS, collection: null });
  });

  it('ac30_c_five_sections_with_added_updated_moved_checked_and_orphaned_not', async () => {
    const moved = { key: `mov:${R.get}`, request: R.get, name: 'Get pet', from: 'GET /pets/{id}', to: 'GET /pets/{petId}' };
    await openSync({ handlers: { spec_sync_preview: () => syncPlan({ moved: [moved] }) } });
    await planShown();
    for (const id of ['spec-sync-added', 'spec-sync-updated', 'spec-sync-conflicts', 'spec-sync-moved', 'spec-sync-orphaned']) {
      expect(one(id), id).not.toBeNull();
    }
    for (const key of ['add:DELETE /pets/{id}', `upd:${R.list}`, 'upd:collection', moved.key]) {
      expect(checkbox(syncRow(key))?.checked, key).toBe(true);
    }
    expect(checkbox(syncRow(`del:${R.create}`))?.checked).toBe(false);
    expect(one('spec-sync-added')!.contains(syncRow('add:DELETE /pets/{id}'))).toBe(true);
    expect(one('spec-sync-moved')!.contains(syncRow(moved.key))).toBe(true);
    expect(one('spec-sync-orphaned')!.contains(syncRow(`del:${R.create}`))).toBe(true);
  });

  it('ac30_d_kept_edits_default_to_keep_mine_and_show_ours_and_theirs', async () => {
    await openSync();
    await planShown();
    const row = syncRow(`con:${R.get}:headers`);
    expect(one('spec-sync-conflicts')!.contains(row)).toBe(true);
    const choice = one('spec-sync-conflict-choice', row)!;
    const pressed = Array.from(choice.querySelectorAll('button')).find((b) => b.getAttribute('aria-pressed') === 'true');
    expect(text(pressed)).toBe(tr('en', 'apidesign-sync-keep-mine'));
    expect(text(row)).toContain('X-Trace: 1');
    expect(text(row)).toContain('X-Api-Version: 2');
  });

  it('ac30_e_apply_commits_the_chosen_keys_and_use_spec_goes_to_theirs', async () => {
    await openSync();
    await planShown();
    const choice = one('spec-sync-conflict-choice', syncRow(`con:${R.get}:headers`))!;
    const useSpec = Array.from(choice.querySelectorAll('button')).find((b) => text(b) === tr('en', 'apidesign-sync-use-spec'))!;
    await fireEvent.click(useSpec);
    await fireEvent.click(one('spec-sync-apply')!);
    await waitFor(() => expect(calls('spec_sync_commit')).toHaveLength(1));
    const args = commitArgs();
    expect(args.id).toBe(PLAN_ID);
    expect(sorted(args.include)).toEqual(sorted(['add:DELETE /pets/{id}', `upd:${R.list}`, 'upd:collection']));
    expect(args.theirs).toEqual([`con:${R.get}:headers`]);
    expect(args.expectedVarsRevision).toBe(VARS_REVISION);
  });

  it('ac30_e_checking_an_orphan_and_unchecking_an_update_change_include', async () => {
    await openSync();
    await planShown();
    await fireEvent.click(checkbox(syncRow(`del:${R.create}`))!);
    await fireEvent.click(checkbox(syncRow('upd:collection'))!);
    await fireEvent.click(one('spec-sync-apply')!);
    await waitFor(() => expect(calls('spec_sync_commit')).toHaveLength(1));
    expect(sorted(commitArgs().include)).toEqual(sorted(['add:DELETE /pets/{id}', `upd:${R.list}`, `del:${R.create}`]));
    expect(commitArgs().theirs).toEqual([]);
  });

  it('ac30_f_done_closes_the_sheet_and_the_status_message_undoes_in_one_call', async () => {
    await openSync();
    await planShown();
    await fireEvent.click(one('spec-sync-apply')!);
    await waitFor(() => expect(one('spec-sync-sheet')).toBeNull());
    const status = await find('status-message');
    expect(text(status)).toContain(tr('en', 'apidesign-sync-done', { created: 1, updated: 2, deleted: 0 }));
    await fireEvent.click(one('status-message-undo', status)!);
    await waitFor(() => expect(calls('spec_sync_undo')).toEqual([{ undo: UNDO }]));
  });

  it('ac30_g_an_empty_plan_without_relink_has_nothing_to_apply', async () => {
    await openSync({ handlers: { spec_sync_preview: () => emptyPlan(false) } });
    await find('spec-sync-nothing');
    expect(one('spec-sync-apply')).toBeNull();
  });

  it('ac30_g_an_empty_plan_with_relink_applies_nothing_but_links', async () => {
    await openSync({ handlers: { spec_sync_preview: () => emptyPlan(true) } });
    await find('spec-sync-relink');
    await fireEvent.click(await find('spec-sync-apply'));
    await waitFor(() => expect(calls('spec_sync_commit')).toEqual([{ id: PLAN_ID, include: [], theirs: [], expectedVarsRevision: VARS_REVISION }]));
  });

  it('ac30_h_sync_expired_is_shown_by_code_in_the_sheet', async () => {
    await openSync({
      handlers: {
        spec_sync_commit: () => {
          throw errorInfo('spec.sync_expired');
        },
      },
    });
    await planShown();
    await fireEvent.click(one('spec-sync-apply')!);
    const sheet = await find('spec-sync-sheet');
    await waitFor(() => expect(text(sheet)).toContain(tr('en', 'spec-sync_expired')));
    expect(one('spec-sync-sheet')).not.toBeNull();
  });

  it('ac30_h_stale_vars_revision_reloads_the_environments_and_keeps_the_sheet', async () => {
    await openSync({
      handlers: {
        spec_sync_commit: () => {
          throw errorInfo('vars.stale_revision');
        },
      },
    });
    await planShown();
    const loads = calls('env_list').length;
    await fireEvent.click(one('spec-sync-apply')!);
    await waitFor(() => expect(calls('env_list').length).toBeGreaterThan(loads));
    await waitFor(() => expect(text(one('spec-sync-sheet'))).toContain(tr('en', 'vars-stale_revision')));
  });

  it('ac30_i_each_plan_warning_is_listed_with_its_code', async () => {
    const warnings = [{ code: 'spec.sync_duplicate_link', args: { operation: 'GET /pets' }, message: 'duplicate' }];
    await openSync({ handlers: { spec_sync_preview: () => syncPlan({ warnings }) } });
    await planShown();
    await waitFor(() => expect(all('spec-sync-warning').map((w) => w.dataset.code)).toEqual(['spec.sync_duplicate_link']));
  });

  it('ac30_j_the_badge_shows_only_while_a_link_is_stale', async () => {
    await openApiDesign({ handlers: { spec_list: () => linkedList(true) } });
    await find('spec-sync-badge');
    await closeApiDesign();
    await openApiDesign({ handlers: { spec_list: () => linkedList(false) } });
    await find('spec-sync-open');
    expect(one('spec-sync-badge')).toBeNull();
  });

  it('ac30_k_commit_and_undo_each_refresh_spec_list_once', async () => {
    let stale = true;
    await openSync({
      handlers: {
        spec_list: () => linkedList(stale),
        spec_sync_commit: () => {
          stale = false;
          return syncReport();
        },
        spec_sync_undo: () => {
          stale = true;
          return { tree: syncReport().tree, warnings: [] };
        },
      },
    });
    await planShown();
    const before = calls('spec_list').length;
    await fireEvent.click(one('spec-sync-apply')!);
    await waitFor(() => expect(calls('spec_list')).toHaveLength(before + 1));
    await waitFor(() => expect(get(specs).find((s) => s.path === USERS)?.collections[0]?.stale).toBe(false));
    await fireEvent.click(await find('status-message-undo'));
    await waitFor(() => expect(calls('spec_list')).toHaveLength(before + 2));
    await waitFor(() => expect(get(specs).find((s) => s.path === USERS)?.collections[0]?.stale).toBe(true));
  });
});
