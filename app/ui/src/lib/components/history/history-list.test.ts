// The History list of the sidebar: the third switcher view, day sections against `historyNow`,
// two-line rows (method, name, time / preview · status or error code), error colouring, selection
// with the mouse and ↑/↓/Enter, refresh on `history://changed`, paging at the end of the scroll,
// the footer from settings, the empty / no-match / unavailable states, the `toggle-history` command
// (catalog, default keys per platform, cheat sheet row), `--err` contrast and the selected-row style.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { get, type Writable } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import { Palette, contrast, over, parseCss, selectors, sourcesMatching, source, tokenRules } from '../../../../tests/acceptance/design-css';
import type { ErrorInfo, HistorySummary_Serialize, ShortcutBinding, WorkspaceTree_Serialize } from '../../bindings';
import { COMMAND_IDS, commandList, type CommandId } from '../../commands';
import { setLang, t, tCode } from '../../i18n';
import { bindingLabel, bindingParts, effectiveBindings } from '../../shortcuts';
import { settings } from '../../stores/settings';
import { view } from '../../stores/view';
import CheatSheet from '../shortcuts/CheatSheet.svelte';
import Sidebar from '../sidebar/Sidebar.svelte';

type Json = any;

// Loaded by glob: a missing module fails each test's assertions instead of the whole file's import.
const first = <T>(m: Record<string, T>): T | undefined => Object.values(m)[0];
const List = first(import.meta.glob<{ default: Component }>('./HistoryList.svelte', { eager: true }))?.default;
/** What the list's stores and constants offer. */
interface HistoryStore {
  historyText: Writable<string>;
}
interface HistoryView {
  historySelected: Writable<HistorySummary_Serialize | null>;
  historyNow: Writable<number>;
}
interface HistoryRows {
  HISTORY_ROW_PX: number;
  HISTORY_SEC_PX: number;
}
const historyStore = first(import.meta.glob<HistoryStore>('../../stores/history.ts', { eager: true }));
const historyView = first(import.meta.glob<HistoryView>('../../stores/history-view.ts', { eager: true }));
const rowsConst = first(import.meta.glob<HistoryRows>('./history-rows.ts', { eager: true }));
const tokensCss = source('lib/styles/tokens.css');
/** The command id, typed loosely until the catalog lists it. */
const TOGGLE = 'toggle-history' as string as CommandId;

const WS = '01HXHLSTW00000000000000W01';
const REQ = '01HXHLSTR00000000000000R01';
const H = {
  login: '01HXHLSTH00000000000000H01',
  refresh: '01HXHLSTH00000000000000H02',
  me: '01HXHLSTH00000000000000H03',
  yesterday: '01HXHLSTH00000000000000H04',
  failed: '01HXHLSTH00000000000000H05',
};

/** Local time on a December 2026 day. */
const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime();
const NOW = at(11, 23, 30);

function summary(id: string, patch: Partial<HistorySummary_Serialize> = {}): HistorySummary_Serialize {
  return {
    id,
    workspace_id: WS,
    request_id: REQ,
    request_name: 'Login',
    environment_id: null,
    environment_name: null,
    started_unix_ms: at(11, 23, 4),
    elapsed_us: 182_000,
    method: 'POST',
    url: 'https://api.x/auth/login',
    outcome: 'completed',
    status: 200,
    reason: 'OK',
    error_code: null,
    body_len: 64,
    truncated: false,
    redacted: false,
    preview: '/auth/login',
    ...patch,
  };
}

/** Newest first: two today, two yesterday, one failed on 8 December. */
function entries(): HistorySummary_Serialize[] {
  return [
    summary(H.login),
    summary(H.refresh, { request_name: 'Refresh token', started_unix_ms: at(11, 22, 51), status: 401, reason: 'Unauthorized', preview: '/auth/refresh_token' }),
    summary(H.me, { request_name: 'Me', method: 'GET', started_unix_ms: at(10, 21, 30), preview: 'Authorization: Bearer ***' }),
    summary(H.yesterday, { started_unix_ms: at(10, 17, 12) }),
    summary(H.failed, {
      request_name: 'Revoke token',
      method: 'DELETE',
      started_unix_ms: at(8, 16, 40),
      outcome: 'failed',
      status: null,
      reason: null,
      error_code: 'http.connect',
      elapsed_us: null,
      preview: '/auth/tokens/current',
    }),
  ];
}

const TREE: WorkspaceTree_Serialize = { root: '/w', name: 'History WS', read_only: false, nodes: [] };

interface World {
  all: HistorySummary_Serialize[];
  pageSize: number;
  fail: ErrorInfo | null;
}
let world: World;

function settingsOf(history: { max_days: number; max_entries: number }): Json {
  return { language: 'en', history: { max_body_bytes: 1_048_576, per_request: 10, ...history } };
}

function engine() {
  mockCommands({
    workspace_tree: () => TREE,
    response_close: () => null,
    settings_get: () => ({ settings: settingsOf({ max_days: 30, max_entries: 5000 }), revision: 1 }),
    history_list: (a: Json) => {
      if (world.fail) throw world.fail;
      const q = a.query;
      const text = typeof q.text === 'string' ? q.text.toLowerCase() : '';
      const matching = world.all.filter((e) => !text || e.request_name.toLowerCase().includes(text) || e.preview.toLowerCase().includes(text));
      const start = q.before ? matching.findIndex((e) => e.id === q.before.id) + 1 : 0;
      const page = matching.slice(start, start + world.pageSize);
      const last = page.at(-1);
      const next = last && start + world.pageSize < matching.length ? { started_unix_ms: last.started_unix_ms, id: last.id } : null;
      return { entries: page, next, revision: 1 };
    },
  });
}

const one = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
/** Whether `title` names 8 December 2026 in `lang` through Intl: its day and its month in any Intl month form. */
function datedIn(lang: string, title: string): boolean {
  return (['numeric', '2-digit', 'short', 'long'] as const).some((month) => {
    const parts = new Intl.DateTimeFormat(lang, { day: 'numeric', month }).formatToParts(at(8, 12, 0));
    const part = (type: string) => parts.find((p) => p.type === type)?.value ?? '\u0000';
    return title.includes(part('day')) && title.includes(part('month'));
  });
}
const rows = () => all('history-row');
const queries = (): Json[] => calls('history_list').map((c: Json) => c.query);
const settle = (ms = 20) => new Promise((r) => setTimeout(r, ms));

function present(testid: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = one(testid);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });
}

function rowOf(id: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = rows().find((r) => r.dataset.historyId === id);
    if (!el) throw new Error(`no history row ${id}`);
    return el;
  });
}

const selected = () => get(historyView!.historySelected as Writable<HistorySummary_Serialize | null>);

/** Mounts the list with `historyNow` fixed, and waits for it to show. */
async function mount(): Promise<HTMLElement> {
  expect(List, 'components/history/HistoryList.svelte exists').toBeTruthy();
  render(List!);
  return present('history-list');
}

/** Where the keyboard goes: the focused element inside the list, else the list. */
function keyTarget(list: HTMLElement): HTMLElement {
  const active = document.activeElement as HTMLElement | null;
  return active && list.contains(active) ? active : list;
}

beforeEach(async () => {
  expect(historyStore?.historyText, 'stores/history.ts exports historyText').toBeTruthy();
  expect(historyView?.historyNow, 'stores/history-view.ts exports historyNow').toBeTruthy();
  world = { all: entries(), pageSize: 50, fail: null };
  engine();
  setLang('en');
  await settings.load(null);
  historyView!.historyNow.set(NOW);
  historyView!.historySelected.set(null);
});

afterEach(() => {
  cleanup();
  document.querySelectorAll('[data-testid="history-view"]').forEach((e) => e.remove());
  historyStore?.historyText.set('');
  historyView?.historySelected.set(null);
  settings.reset();
  view.set('requests');
  setLang('en');
});

describe('switcher', () => {
  it('ac15_a_history_is_the_third_view_and_shows_search_and_list', async () => {
    render(Sidebar);
    const switcher = await present('sidebar-switcher');
    const ids = Array.from(switcher.querySelectorAll('[data-testid^="sidebar-view-"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids).toEqual(['sidebar-view-collections', 'sidebar-view-environments', 'sidebar-view-history']);
    expect(t('sidebar-view-history')).not.toBe('sidebar-view-history');
    expect(text(one('sidebar-view-history'))).toBe(t('sidebar-view-history'));
    await fireEvent.click(one('sidebar-view-history')!);
    await waitFor(() => expect(get(view)).toBe('history'));
    await present('history-search');
    await present('history-list');
  });

  it('ac15_f_typing_in_history_search_sets_history_text', async () => {
    render(Sidebar);
    await fireEvent.click(await present('sidebar-view-history'));
    const field = await present('history-search');
    const input = (field instanceof HTMLInputElement ? field : field.querySelector('input'))!;
    await fireEvent.input(input, { target: { value: 'tok' } });
    expect(get(historyStore!.historyText)).toBe('tok');
  });
});

describe('history list', () => {
  it('ac15_c_sections_are_today_yesterday_then_dates_in_the_ui_language', async () => {
    await mount();
    await waitFor(() => expect(all('history-section')).toHaveLength(3));
    const titles = all('history-section').map(text);
    expect(titles[0]).toBe('Today');
    expect(titles[1]).toBe('Yesterday');
    expect(datedIn('en', titles[2]), `"${titles[2]}" names 8 December in en`).toBe(true);

    setLang('vi');
    await waitFor(() => expect(text(all('history-section')[0])).not.toBe('Today'));
    const older = text(all('history-section')[2]);
    expect(datedIn('vi', older), `"${older}" names 8 December in vi`).toBe(true);
  });

  it('ac15_c_sections_follow_history_now', async () => {
    await mount();
    await waitFor(() => expect(all('history-section')).toHaveLength(3));
    historyView!.historyNow.set(at(12, 9, 0));
    await waitFor(() => expect(text(all('history-section')[0])).toBe('Yesterday'));
    expect(all('history-section').map(text)).not.toContain('Today');
  });

  it('ac15_d_rows_show_method_name_time_then_preview_and_status', async () => {
    await mount();
    const row = await rowOf(H.login);
    expect(rows().map((r) => r.dataset.historyId)).toEqual(world.all.map((e) => e.id));
    const line = text(row);
    expect(line).toContain('POST');
    expect(line).toContain('Login');
    expect(line).toMatch(/23:04|11:04/);
    expect(text(one('history-row-preview', row))).toBe('/auth/login');
    expect(text(one('history-row-status', row))).toBe('200');
    // Line 2 is the preview, ` · `, then the status, in that order.
    expect(line).toMatch(/\/auth\/login\s*·\s*200/);
    expect(row.getAttribute('aria-selected')).not.toBe('true');
  });

  it('ac15_e_error_status_and_failed_rows_carry_the_error_class', async () => {
    await mount();
    /** Classes on the status and on each element up to its row. */
    const classes = async (id: string) => {
      const row = await rowOf(id);
      const out = new Set<string>();
      for (let el: Element | null = one('history-row-status', row); el; el = el === row ? null : el.parentElement) {
        el.classList.forEach((c) => out.add(c));
      }
      return out;
    };
    const normal = await classes(H.login);
    const status401 = await classes(H.refresh);
    const failed = await classes(H.failed);
    const shared = [...status401].filter((c) => failed.has(c) && !normal.has(c));
    expect(shared, 'a class marks 4xx and failed rows but not 2xx rows').not.toEqual([]);
  });

  it('ac15_k_failed_row_second_line_ends_with_the_error_code', async () => {
    await mount();
    const row = await rowOf(H.failed);
    expect(text(one('history-row-status', row))).toBe('http.connect');
    expect(text(row)).toMatch(/\/auth\/tokens\/current\s*·\s*http\.connect$/);
  });

  it('ac15_g_click_selects_the_summary_and_marks_the_row', async () => {
    await mount();
    await fireEvent.click(await rowOf(H.refresh));
    await waitFor(() => expect(selected()).toEqual(world.all[1]));
    await waitFor(() => expect((rows().find((r) => r.dataset.historyId === H.refresh))!.getAttribute('aria-selected')).toBe('true'));
    expect(rows().filter((r) => r.getAttribute('aria-selected') === 'true')).toHaveLength(1);
  });

  it('ac15_g_arrows_move_the_selection_and_enter_focuses_the_view', async () => {
    const pane = document.createElement('div');
    pane.dataset.testid = 'history-view';
    pane.tabIndex = -1;
    document.body.append(pane);
    const list = await mount();
    await fireEvent.click(await rowOf(H.refresh));
    await waitFor(() => expect(selected()?.id).toBe(H.refresh));
    await fireEvent.keyDown(keyTarget(list), { key: 'ArrowDown' });
    await waitFor(() => expect(selected()?.id).toBe(H.me));
    await fireEvent.keyDown(keyTarget(list), { key: 'ArrowDown' });
    await waitFor(() => expect(selected()?.id).toBe(H.yesterday));
    await fireEvent.keyDown(keyTarget(list), { key: 'ArrowUp' });
    await waitFor(() => expect(selected()?.id).toBe(H.me));
    await fireEvent.keyDown(keyTarget(list), { key: 'Enter' });
    expect(selected()?.id).toBe(H.me);
    await waitFor(() => expect(pane.contains(document.activeElement)).toBe(true));
  });

  it('ac15_h_changed_event_lists_again', async () => {
    await mount();
    await rowOf(H.login);
    const n = calls('history_list').length;
    const fresh = summary('01HXHLSTH00000000000000H09', { request_name: 'Fresh', started_unix_ms: at(11, 23, 20) });
    world.all = [fresh, ...entries()];
    await emitEvent('history://changed', { workspace_id: WS, revision: 2 });
    await waitFor(() => expect(calls('history_list').length).toBeGreaterThan(n));
    await rowOf(fresh.id);
  });

  it('ac15_h_scrolling_to_the_end_asks_the_next_page', async () => {
    // Paging may follow scroll events or an IntersectionObserver sentinel: drive both.
    const observers: { cb: IntersectionObserverCallback; targets: Element[]; self: IntersectionObserver }[] = [];
    const original = globalThis.IntersectionObserver;
    class Stub {
      readonly root = null;
      readonly rootMargin = '';
      readonly thresholds: number[] = [];
      private rec: (typeof observers)[number];
      constructor(cb: IntersectionObserverCallback) {
        this.rec = { cb, targets: [], self: this as unknown as IntersectionObserver };
        observers.push(this.rec);
      }
      observe(el: Element) {
        this.rec.targets.push(el);
      }
      unobserve(el: Element) {
        this.rec.targets = this.rec.targets.filter((t) => t !== el);
      }
      disconnect() {
        this.rec.targets = [];
      }
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
    }
    globalThis.IntersectionObserver = Stub as unknown as typeof IntersectionObserver;
    try {
      world.pageSize = 3;
      const list = await mount();
      await waitFor(() => expect(rows()).toHaveLength(3));
      for (const el of [list, ...Array.from(list.querySelectorAll<HTMLElement>('*'))]) {
        Object.defineProperty(el, 'scrollTop', { value: 10_000, configurable: true });
        await fireEvent.scroll(el);
      }
      for (const o of observers) {
        const seen = o.targets.map((target) => ({ target, isIntersecting: true, intersectionRatio: 1 }) as unknown as IntersectionObserverEntry);
        if (seen.length) o.cb(seen, o.self);
      }
      const third = world.all[2];
      await waitFor(() => expect(queries().at(-1).before).toEqual({ started_unix_ms: third.started_unix_ms, id: third.id }));
      await waitFor(() => expect(rows()).toHaveLength(5));
    } finally {
      globalThis.IntersectionObserver = original;
    }
  });

  it('ac15_i_footer_shows_the_limits_from_settings', async () => {
    await mount();
    const footer = await present('history-footer');
    expect(text(footer)).toBe(t('history-footer', { days: 30, entries: 5000 }));
    expect(text(footer)).toContain('5,000');
    await emitEvent('settings://changed', { settings: settingsOf({ max_days: 7, max_entries: 1200 }), revision: 2 });
    await waitFor(() => expect(text(one('history-footer'))).toBe(t('history-footer', { days: 7, entries: 1200 })));
    expect(text(one('history-footer'))).toContain('1,200');
  });

  it('ac15_j_no_entries_shows_empty', async () => {
    world.all = [];
    await mount();
    await present('history-empty');
    expect(one('history-no-match')).toBeNull();
    expect(rows()).toHaveLength(0);
  });

  it('ac15_j_text_without_match_shows_no_match', async () => {
    await mount();
    await rowOf(H.login);
    historyStore!.historyText.set('zzz-nothing');
    await present('history-no-match');
    expect(one('history-empty')).toBeNull();
    expect(rows()).toHaveLength(0);
  });

  for (const code of ['history.unavailable', 'history.too_new']) {
    it(`ac15_m_${code.replace('.', '_')}_shows_its_message_and_does_not_retry`, async () => {
      const detail = { reason: 'locked', found: '9', known: '1' };
      world.fail = { code, message: code, detail };
      await mount();
      const card = await present('history-unavailable');
      expect(text(card)).toContain(code);
      expect(text(card)).toContain(tCode(code, detail));
      expect(rows()).toHaveLength(0);
      await settle(400);
      const n = calls('history_list').length;
      await settle(400);
      expect(calls('history_list').length, 'retried on its own').toBe(n);

      world.fail = null;
      await emitEvent('history://changed', { workspace_id: null, revision: 3 });
      await rowOf(H.login);
      expect(one('history-unavailable')).toBeNull();
    });

    it(`ac15_m_${code.replace('.', '_')}_is_asked_again_when_the_list_opens_again`, async () => {
      world.fail = { code, message: code, detail: { reason: 'locked', found: '9', known: '1' } };
      await mount();
      await present('history-unavailable');
      cleanup();
      const n = calls('history_list').length;
      world.fail = null;
      await mount();
      await rowOf(H.login);
      expect(calls('history_list').length).toBeGreaterThan(n);
    });
  }

  it('ac15_l_row_constants_match_the_tokens', () => {
    expect(rowsConst?.HISTORY_ROW_PX).toBe(44);
    expect(rowsConst!.HISTORY_SEC_PX).toBeGreaterThan(0);
    expect(rowsConst!.HISTORY_SEC_PX).toBeLessThan(rowsConst!.HISTORY_ROW_PX);
    expect(tokensCss).toMatch(new RegExp(`--row-history:\\s*${rowsConst!.HISTORY_ROW_PX}px`));
    expect(tokensCss).toMatch(new RegExp(`--row-history-sec:\\s*${rowsConst!.HISTORY_SEC_PX}px`));
  });
});

describe('toggle-history command', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.resetModules();
  });

  it('ac15_b_is_in_the_catalog_with_a_palette_label_in_en_and_vi', () => {
    expect(COMMAND_IDS).toContain(TOGGLE);
    const def = commandList().find((c) => c.id === TOGGLE);
    expect(def?.labelKey).toBe('palette-cmd-toggle-history');
    for (const language of ['en', 'vi']) {
      setLang(language);
      expect(t('palette-cmd-toggle-history'), language).not.toBe('palette-cmd-toggle-history');
    }
  });

  for (const [platform, ua, key, code] of [
    ['MacIntel', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)', 'y', 'KeyY'],
    ['Win32', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)', 'h', 'KeyH'],
    ['Linux x86_64', 'Mozilla/5.0 (X11; Linux x86_64)', 'h', 'KeyH'],
  ] as const) {
    it(`ac15_b_default_key_on_${platform.split(' ')[0]}_is_mod_${key}`, async () => {
      vi.spyOn(navigator, 'platform', 'get').mockReturnValue(platform);
      vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(ua);
      vi.resetModules();
      const fresh = await import('../../shortcuts');
      const bindings = fresh.effectiveBindings({}).get(TOGGLE) ?? [];
      expect(bindings).toHaveLength(1);
      expect(bindings[0]).toMatchObject({ key, code, mod_key: true, alt: false, shift: false });
      expect(Boolean((bindings[0] as ShortcutBinding & { ctrl?: boolean }).ctrl)).toBe(false);
    });
  }

  it('ac15_b_cheatsheet_lists_toggle_history_with_its_key', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    const sheet = await present('cheatsheet');
    const [binding] = effectiveBindings({}).get(TOGGLE) ?? [];
    expect(binding).toBeTruthy();
    const label = t('palette-cmd-toggle-history');
    /** Text without spaces or `+`, so the keys read the same however the sheet spaces them. */
    const squash = (s: string) => s.replace(/[\s+]/g, '');
    const keys = squash(bindingParts(binding).join(''));
    const others = commandList()
      .filter((c) => c.id !== TOGGLE)
      .map((c) => t(c.labelKey))
      .filter((l) => l && !label.includes(l));
    // The innermost element naming the command, then the nearest enclosing one that also shows its keys:
    // that entry belongs to toggle-history alone.
    const named = Array.from(sheet.querySelectorAll<HTMLElement>('*')).filter(
      (el) => text(el).includes(label) && !Array.from(el.children).some((c) => text(c).includes(label)),
    );
    expect(named.length, 'the cheat sheet names toggle-history').toBeGreaterThan(0);
    const entry = named
      .map((el) => {
        let up: HTMLElement | null = el;
        while (up && sheet.contains(up) && !squash(text(up)).includes(keys)) up = up.parentElement;
        return up && sheet.contains(up) ? up : null;
      })
      .find((el) => el && !others.some((o) => text(el).includes(o)));
    expect(entry, `an entry shows "${label}" with ${bindingLabel(binding)}`).toBeTruthy();
  });
});

describe('error and selection colours', () => {
  const contexts = [
    { theme: 'light' as const },
    { theme: 'dark' as const },
    { theme: 'light' as const, platform: 'macos' as const },
    { theme: 'dark' as const, platform: 'macos' as const },
  ];

  it('ac15_e_err_reaches_4_5_on_the_sidebar_and_on_the_selection', () => {
    for (const ctx of contexts) {
      const p = new Palette(tokenRules(), ctx);
      const sidebar = p.opaque('--bg-sidebar');
      const selection = over(p.color('--sel-bg'), sidebar);
      const label = `${ctx.theme}${ctx.platform ? ` ${ctx.platform}` : ''}`;
      expect(contrast(p.color('--err'), sidebar), `${label}: --err on --bg-sidebar`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(p.color('--err'), selection), `${label}: --err on --sel-bg`).toBeGreaterThanOrEqual(4.5);
    }
  });

  /** Values of `prop` declared by stylesheet rules (outside at-rules, without pseudo-classes) that match `el`. */
  function declared(el: Element, prop: string): string[] {
    const out: string[] = [];
    for (const [, css] of sourcesMatching(/\.css$/)) {
      for (const rule of parseCss(css)) {
        if (rule.at.length || !selectors(rule).some((s) => !s.includes(':') && el.matches(s))) continue;
        for (const d of rule.decls) if (d.prop === prop || (prop === 'background' && d.prop === 'background-color')) out.push(d.value);
      }
    }
    return out;
  }

  it('ac15_e_selected_row_uses_the_selection_tokens', async () => {
    await mount();
    await fireEvent.click(await rowOf(H.refresh));
    const row = await waitFor(() => {
      const el = rows().find((r) => r.getAttribute('aria-selected') === 'true');
      if (!el) throw new Error('no selected row');
      return el;
    });
    expect(row.dataset.historyId).toBe(H.refresh);
    const uses = (values: string[], token: string) => values.some((v) => v.includes(`var(${token})`));
    expect(uses(declared(row, 'background'), '--sel-bg'), 'the selected row resolves its background to --sel-bg').toBe(true);
    expect(uses(declared(row, 'color'), '--sel-fg'), 'the selected row resolves its colour to --sel-fg').toBe(true);
    const other = rows().find((r) => r.dataset.historyId === H.login)!;
    expect(uses(declared(other, 'background'), '--sel-bg'), 'an unselected row does not').toBe(false);
  });
});
