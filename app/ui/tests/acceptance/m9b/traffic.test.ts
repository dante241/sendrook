// The Mock traffic table under Problems over the fixture GUI: its bar, hits oldest first with method
// badge, mono path and status (error status in `--err`), the source label of every hit kind, the empty
// state, no table for a spec without mock, and the column split with Problems.
//
// | Clause  | Tests |
// | AC-30.a | ac30_a_* |
// | AC-30.b | ac30_b_* |
// | AC-30.c | ac30_c_* |
// | AC-30.d | ac30_d_* |
// | AC-30.e | ac30_e_* |
// | AC-30.f | ac30_f_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { all, closeApiDesign, declsFor, find, hit, isMethodBadge, one, openMockDesign, savedMocks, settle, text, tr } from './helpers';

afterEach(closeApiDesign);

const hits = () => all('mock-hit');
const cell = (row: HTMLElement, id: string) => one(id, row)!;
const isMono = (el: HTMLElement) => el.classList.contains('mono') || el.querySelector('.mono') !== null || el.closest('.mono') !== null;

async function fourHits(): Promise<HTMLElement[]> {
  await openMockDesign();
  await find('mock-traffic');
  return waitFor(() => {
    const rows = hits();
    if (rows.length !== 4) throw new Error(`${rows.length} hits`);
    return rows;
  });
}

describe('AC-30 mock traffic', () => {
  it('ac30_a_the_table_sits_under_problems_with_its_bar', async () => {
    await fourHits();
    const traffic = one('mock-traffic')!;
    const problems = one('spec-problems')!;
    expect(problems.compareDocumentPosition(traffic) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(problems.contains(traffic)).toBe(false);
    expect(text(traffic)).toContain('Mock traffic');
    expect(text(traffic)).toContain(tr('en', 'apidesign-mock-traffic'));
    expect(text(one('mock-traffic-last', traffic))).toBe('last 5');
  });

  it('ac30_b_four_hits_oldest_first_without_header_with_badge_and_mono_cells', async () => {
    const rows = await fourHits();
    expect(rows.map((r) => r.dataset.seq)).toEqual(['1', '2', '3', '4']);
    const traffic = one('mock-traffic')!;
    expect(traffic.querySelectorAll('thead, th')).toHaveLength(0);
    expect(rows.map((r) => text(cell(r, 'mock-hit-path')))).toEqual(['/users?page=1', '/users', '/users', '/users/43']);
    expect(rows.map((r) => text(cell(r, 'mock-hit-status')))).toEqual(['200', '201', '500', '200']);
    for (const r of rows) {
      expect(isMethodBadge(cell(r, 'mock-hit-method')), 'method via MethodBadge').toBe(true);
      expect(isMono(cell(r, 'mock-hit-path')), 'path mono').toBe(true);
      expect(isMono(cell(r, 'mock-hit-status')), 'status mono').toBe(true);
    }
    expect(rows.map((r) => text(cell(r, 'mock-hit-method')))).toEqual(['GET', 'POST', 'POST', 'GET']);
  });

  it('ac30_c_an_error_status_is_marked_and_coloured_err_others_fg', async () => {
    const rows = await fourHits();
    const status = rows.map((r) => cell(r, 'mock-hit-status'));
    expect(status[2].hasAttribute('data-error')).toBe(true);
    for (const i of [0, 1, 3]) expect(status[i].hasAttribute('data-error'), `seq ${i + 1}`).toBe(false);
    expect(declsFor(status[2], 'color', ['[data-error'])).toContain('var(--err)');
    expect(declsFor(status[0], 'color')).toContain('var(--fg)');
  });

  it('ac30_d_every_hit_kind_has_its_source_label', async () => {
    const rows = await fourHits();
    expect(rows.map((r) => text(cell(r, 'mock-hit-source')))).toEqual(['example “page 1”', 'example “201 Created”', 'injected error', 'generated from schema']);
    await closeApiDesign();

    await openMockDesign({
      handlers: {
        mock_traffic: () => [
          hit(1, { source: { kind: 'spec_example' } }),
          hit(2, { source: { kind: 'no_route' }, status: 404, operation: null }),
          hit(3, { source: { kind: 'method_not_allowed' }, status: 405, operation: null }),
          hit(4, { source: { kind: 'no_response' }, status: 404 }),
          hit(5, { source: { kind: 'preflight' }, method: 'OPTIONS', status: 204 }),
        ],
      },
    });
    await find('mock-traffic');
    await waitFor(() => expect(hits()).toHaveLength(5));
    expect(hits().map((r) => text(cell(r, 'mock-hit-source')))).toEqual(['spec example', 'no matching route', 'method not allowed', 'no response', 'preflight']);
  });

  it('ac30_e_no_hits_shows_the_empty_state_and_no_mock_hides_the_table', async () => {
    await openMockDesign({ handlers: { mock_traffic: () => [] } });
    const empty = await find('mock-traffic-empty');
    expect(text(empty)).toBe('No calls yet.');
    expect(text(empty)).toBe(tr('en', 'apidesign-mock-traffic-none'));
    await closeApiDesign();

    await openMockDesign({ handlers: { mock_server_list: () => [savedMocks()[1]], mock_list: () => [] } });
    await find('spec-problems');
    await settle(100);
    expect(one('mock-traffic')).toBeNull();
  });

  it('ac30_f_problems_sizes_to_content_and_traffic_takes_the_rest', async () => {
    await fourHits();
    expect(declsFor(one('spec-problems')!, 'flex')).toContain('0 1 auto');
    expect(declsFor(one('mock-traffic')!, 'flex')).toContain('1');
  });
});
