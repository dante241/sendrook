// Times on the history surfaces: list rows and the History view's toolbar subtitle use the 24-hour clock,
// and the subtitle names Today / Yesterday in the UI language, in English and Vietnamese.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../../../App.svelte';
import { appBackend } from '../../../test/app-backend';
import { mockCommands } from '../../../test/ipc-mock';
import type { HistorySummary_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import { historyNow, historySelected } from '../../stores/history-view';
import { settings } from '../../stores/settings';
import { tabs } from '../../stores/tabs';
import HistoryList from './HistoryList.svelte';

const at = (day: number, h: number, m: number) => new Date(2026, 11, day, h, m).getTime();
const NOW = at(11, 23, 30);
const TREE = { root: '/w', name: 'W', read_only: false, nodes: [] } as unknown as WorkspaceTree_Serialize;

function summary(n: number, started: number): HistorySummary_Serialize {
  return {
    id: `01HXHTIMEH0000000000000H${String(n).padStart(2, '0')}`,
    workspace_id: '01HXHTIMEW0000000000000W01',
    request_id: '01HXHTIMER0000000000000R01',
    request_name: 'Login',
    environment_id: null,
    environment_name: 'Development',
    started_unix_ms: started,
    elapsed_us: 182_000,
    method: 'POST',
    url: 'https://api.x/auth/login',
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 10,
    truncated: false,
    redacted: false,
    preview: '/auth/login',
  };
}

const TODAY = summary(1, at(11, 23, 4));
const YESTERDAY = summary(2, at(10, 8, 3));

function backend(language: 'en' | 'vi') {
  mockCommands(
    appBackend(
      { tree: TREE, language },
      {
        history_list: () => ({ entries: [TODAY, YESTERDAY], next: null, revision: 1 }),
        history_view: () => null,
      },
    ),
  );
}

const text = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const rows = () => [...document.querySelectorAll<HTMLElement>('[data-testid="history-row"]')];
const present = (testid: string) =>
  waitFor(() => {
    const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });

/** The toolbar subtitle once the row of `entry` is picked in the History view of the app. */
async function subtitleOf(entry: HistorySummary_Serialize): Promise<string> {
  await fireEvent.click(await present('sidebar-view-history'));
  await waitFor(() => expect(rows().length).toBe(2));
  historyNow.set(NOW);
  await fireEvent.click(rows().find((r) => r.dataset.historyId === entry.id)!);
  await present('history-view');
  historyNow.set(NOW);
  return waitFor(() => {
    const shown = text(document.querySelector('[data-testid="toolbar-subtitle"]'));
    if (!shown) throw new Error('no subtitle');
    return shown;
  });
}

async function boot(language: 'en' | 'vi') {
  backend(language);
  render(App);
  await waitFor(() => expect(document.querySelector('[data-testid="split-pane"], [data-testid="request-pane"], [data-testid="sidebar-view-history"]')).not.toBeNull());
  setLang(language);
}

afterEach(() => {
  cleanup();
  settings.reset();
  tabs.restore([], null);
  historySelected.set(null);
  setLang('en');
});

describe('history times', () => {
  it.for(['en', 'vi'] as const)('list rows read 23:04 and 08:03 (%s)', async (lang) => {
    backend(lang);
    await settings.load(null);
    setLang(lang);
    historyNow.set(NOW);
    render(HistoryList);
    await waitFor(() => expect(rows().length).toBe(2));
    expect(text(rows()[0])).toContain('23:04');
    expect(text(rows()[1])).toContain('08:03');
  });

  it('the subtitle says Today and the 24-hour time (en)', async () => {
    await boot('en');
    expect(await subtitleOf(TODAY)).toBe('Today 23:04 · Development · 200 OK · 182 ms');
  });

  it('the subtitle says Yesterday and the 24-hour time (en)', async () => {
    await boot('en');
    expect(await subtitleOf(YESTERDAY)).toBe('Yesterday 08:03 · Development · 200 OK · 182 ms');
  });

  it('the subtitle in Vietnamese', async () => {
    await boot('vi');
    expect(await subtitleOf(TODAY)).toBe('Hôm nay 23:04 · Development · 200 OK · 182 ms');
  });
});
