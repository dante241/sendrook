// The MCP activity sheet opened from the card: one row per `McpActivity` (newest last) with time, client,
// tool, workspace, request, outcome, status and ms; a row appended per activity event while open; the
// newest 100 rows kept; the empty state and the outcome labels.
//
// | Clause  | Tests |
// | AC-27.a | ac27_a_* |
// | AC-27.b | ac27_b_* |
// | AC-27.c | ac27_c_* |
// | AC-27.d | ac27_d_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { activityRow, byTestId, closeAll, emitEvent, find, openCard, openMcpMain, settle, text, type Json } from './helpers';

afterEach(closeAll);

/** Boots with `rows`, opens the card and its sheet. */
async function openSheet(rows: Json[]): Promise<HTMLElement> {
  await openMcpMain({ activity: rows });
  const card = await openCard();
  const button = await find('mcp-server-activity', card);
  expect(text(button)).toBe('Activity…');
  await fireEvent.click(button);
  return find('mcp-activity-sheet');
}

const rows = (sheet: HTMLElement) => byTestId('mcp-activity-row').filter((r) => sheet.contains(r));

const SEND = activityRow(2, {
  tool: 'send_request',
  request: 'Post JSON',
  status: 200,
  elapsed_ms: 345,
  client: 'Cursor',
  workspace: '/Users/me/Billing',
});

describe('AC-27.a sheet', () => {
  it('ac27_a_rows_in_order_newest_last', async () => {
    const sheet = await openSheet([activityRow(1), SEND]);
    await waitFor(() => expect(rows(sheet)).toHaveLength(2));
    const [first, last] = rows(sheet);
    expect(text(first)).toContain('list_collections');
    expect(text(last)).toContain('send_request');
  });

  it('ac27_a_row_shows_every_column', async () => {
    const sheet = await openSheet([SEND]);
    const row = await waitFor(() => {
      const r = rows(sheet)[0];
      if (!r) throw new Error('no row');
      return r;
    });
    const t = text(row);
    for (const part of ['Cursor', 'send_request', 'Billing', 'Post JSON', 'OK', '200', '345']) expect(t, part).toContain(part);
    const head = text(sheet);
    for (const col of ['Time', 'Client', 'Tool', 'Workspace', 'Request', 'Outcome', 'Status', 'ms']) expect(head, col).toContain(col);
  });
});

describe('AC-27.b live rows', () => {
  it('ac27_b_activity_event_appends_one_row_at_the_end', async () => {
    const sheet = await openSheet([activityRow(1), activityRow(2)]);
    await waitFor(() => expect(rows(sheet)).toHaveLength(2));
    await emitEvent('mcp-server://activity', activityRow(3, { tool: 'get_request', request: 'Echo' }));
    await settle();
    await waitFor(() => expect(rows(sheet)).toHaveLength(3));
    expect(text(rows(sheet)[2])).toContain('get_request');
  });
});

describe('AC-27.c cap', () => {
  it('ac27_c_101_rows_show_the_newest_100', async () => {
    const many = Array.from({ length: 101 }, (_, i) => activityRow(i + 1, { request: `R${i + 1}x` }));
    const sheet = await openSheet(many);
    await waitFor(() => expect(rows(sheet)).toHaveLength(100));
    const all = rows(sheet).map(text);
    expect(all.some((t) => t.includes('R1x'))).toBe(false);
    expect(all[0]).toContain('R2x');
    expect(all[99]).toContain('R101x');
  });
});

describe('AC-27.d empty and outcomes', () => {
  it('ac27_d_no_rows_says_no_calls_yet', async () => {
    const sheet = await openSheet([]);
    expect(text(await find('mcp-activity-empty', sheet))).toBe('No calls yet');
    expect(rows(sheet)).toHaveLength(0);
  });

  it('ac27_d_denied_outcome_label', async () => {
    const sheet = await openSheet([activityRow(1, { tool: 'send_request', request: 'Post JSON', outcome: 'denied', code: 'mcp_server.permission_denied' })]);
    await waitFor(() => expect(rows(sheet)).toHaveLength(1));
    expect(text(rows(sheet)[0])).toContain('Denied');
  });
});
