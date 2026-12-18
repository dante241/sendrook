// The in-app assistant as an MCP client: an ask with `in_app` names it with the translated client name
// ("Trợ lý Sendrook" in vi), an outside client that merely calls itself "Sendrook Assistant" keeps its raw
// name; the activity sheet translates the client cell of in-app rows only; in-app activity never changes the
// "Connected:" line of the MCP card.
//
// | Topic           | Tests     |
// | in-app ask      | ac35_a_* |
// | outside ask     | ac35_b_* |
// | activity client | ac35_c_* |
// | card line       | ac35_d_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ASK,
  ASK_AGENT,
  activityRow,
  byTestId,
  closeAll,
  emitEvent,
  find,
  mcpStatus,
  openMcpMainIn,
  openPanel,
  pushAsk,
  settle,
  text,
  type Json,
} from './helpers';

afterEach(closeAll);

/** The title of the ask Alert (its heading, else the whole Alert). */
function titleOf(alert: HTMLElement): string {
  return text(alert.querySelector('h1, h2, h3, [role="heading"]') ?? alert);
}

async function askIn(language: string, a: Json): Promise<HTMLElement> {
  await openMcpMainIn(language);
  await pushAsk(a);
  return find('mcp-ask-alert');
}

describe('AC-35.a in-app ask', () => {
  it('ac35_a_vi_title_names_the_assistant', async () => {
    const alert = await askIn('vi', ASK_AGENT);
    expect(titleOf(alert)).toContain('Trợ lý Sendrook');
  });
});

describe('AC-35.b outside ask', () => {
  it('ac35_b_outside_client_keeps_its_raw_name', async () => {
    const alert = await askIn('vi', { ...ASK, client: 'Sendrook Assistant', in_app: false });
    expect(titleOf(alert)).toContain('Sendrook Assistant');
    expect(text(alert)).not.toContain('Trợ lý Sendrook');
  });
});

/** Boots in `language` with `rows`, opens the card and its activity sheet. */
async function sheetIn(language: string, rows: Json[]): Promise<HTMLElement[]> {
  await openMcpMainIn(language, { activity: rows });
  const panel = await openPanel();
  const card = await find('mcp-server-card', panel);
  await fireEvent.click(await find('mcp-server-activity', card));
  const sheet = await find('mcp-activity-sheet');
  return waitFor(() => {
    const r = byTestId('mcp-activity-row').filter((e) => sheet.contains(e));
    if (r.length !== rows.length) throw new Error(`${r.length} rows`);
    return r;
  });
}

/** The client cell of an activity row (second column). */
const clientCell = (row: HTMLElement): string => text(row.querySelectorAll('td')[1] ?? null);

const IN_APP = activityRow(1, { client: 'Sendrook Assistant', in_app: true });
const OUTSIDE = activityRow(2, { client: 'Cursor', in_app: false });
const NAMESAKE = activityRow(3, { client: 'Sendrook Assistant', in_app: false });

describe('AC-35.c activity client', () => {
  it('ac35_c_vi_in_app_row_is_translated_others_raw', async () => {
    const [inApp, outside, namesake] = await sheetIn('vi', [IN_APP, OUTSIDE, NAMESAKE]);
    expect(clientCell(inApp)).toBe('Trợ lý Sendrook');
    expect(clientCell(outside)).toBe('Cursor');
    expect(clientCell(namesake)).toBe('Sendrook Assistant');
  });

  it('ac35_c_en_in_app_row', async () => {
    const [inApp] = await sheetIn('en', [IN_APP]);
    expect(clientCell(inApp)).toBe('Sendrook Assistant');
  });
});

describe('AC-35.d card line', () => {
  it('ac35_d_in_app_activity_keeps_the_connected_line', async () => {
    await openMcpMainIn('en');
    const card = await find('mcp-server-card', await openPanel());
    const state = await find('mcp-server-state', card);
    await waitFor(() => expect(text(state)).toBe('Connected: Claude Desktop'));
    await emitEvent('mcp-server://activity', activityRow(9, { client: 'Sendrook Assistant', in_app: true }));
    await settle(60);
    expect(text(await find('mcp-server-state', card))).toBe('Connected: Claude Desktop');
  });

  it('ac35_d_in_app_activity_keeps_no_client_connected', async () => {
    await openMcpMainIn('en', { status: mcpStatus({ client: null }) });
    const card = await find('mcp-server-card', await openPanel());
    await waitFor(async () => expect(text(await find('mcp-server-state', card))).toBe('No client connected'));
    await emitEvent('mcp-server://activity', activityRow(9, { client: 'Sendrook Assistant', in_app: true }));
    await settle(60);
    expect(text(await find('mcp-server-state', card))).toBe('No client connected');
  });
});
