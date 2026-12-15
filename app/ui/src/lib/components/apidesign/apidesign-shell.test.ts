// The API Design window shell: `?view=apidesign` renders it and `?spec=` opens that spec (AC-23.g);
// the Specs sidebar lists `spec_list` in order with counts, the open spec selected and its count from
// the live lint, New Spec / Rename… / Move to Trash through their sheets, the empty state, long names
// cut with a title and an engine refusal kept in the sheet (AC-24); the toolbar's title and lint
// summary (AC-27.e-f).

import { cleanup, fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import ApiDesignWindow from '../../../ApiDesignWindow.svelte';
import type { SavedMock, SpecEntry_Serialize, SpecLint_Serialize, SpecText } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { current, lint, selectedProblem, specs, view } from '../../stores/apidesign';
import { notify } from '../../stores/notify';
import { resetMocks } from '../../stores/mock';
import { userSettings } from '../../../test/app-backend';
import { calls, mockCommands } from '../../../test/ipc-mock';

const PETS = 'specs/pets.yaml';
const USERS = 'specs/users.openapi.yaml';

function entry(path: string, name: string, errors = 0, warnings = 0): SpecEntry_Serialize {
  return { path, name, version: '3.1.0', errors, warnings, revision: `r-${name}`, collections: [] };
}

function summary(patch: Partial<SpecLint_Serialize> = {}): SpecLint_Serialize {
  return { version: '3.1.0', paths: 4, operations: 5, errors: 1, warnings: 2, hints: 0, problems: [], ...patch };
}

const text = (path: string): SpecText => ({ path, text: 'openapi: 3.1.0\n', revision: `rev-${path}` });

type Handler = (args: any) => unknown;

/** Opens the window at `search` on a backend whose `spec_list` answers `list()` (read at every call). */
async function openWindow(list: () => SpecEntry_Serialize[], extra: Record<string, Handler> = {}, search = '') {
  mockCommands({
    app_info: () => ({
      version: '0',
      system_locale: 'en-US',
      settings_path: '/s',
      data_dir: '/d',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'macos',
      appearance: null,
    }),
    settings_get: () => ({ settings: userSettings('en'), revision: 0 }),
    'plugin:window|show': () => null,
    spec_list: () => list(),
    spec_read: ({ path }: { path: string }) => text(path),
    mock_server_list: () => [],
    mock_list: () => [],
    ...extra,
  } as never);
  window.history.replaceState(null, '', `/?view=apidesign${search}`);
  render(ApiDesignWindow);
  await waitFor(() => expect(calls('spec_list').length).toBeGreaterThan(0));
}

const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="spec-row"]'));
const rowOf = (path: string) => rows().find((r) => r.dataset.path === path);
const countOf = (path: string) => rowOf(path)?.querySelector<HTMLElement>('[data-testid="spec-row-count"]') ?? null;
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

beforeEach(() => {
  setLang('en');
  resetMocks();
  notify.clear();
  specs.set([]);
  current.set(null);
  lint.set(null);
  view.set('editor');
  selectedProblem.set(null);
});

afterEach(() => {
  setMenuBackend(null);
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('ac23 api design window', () => {
  it('ac23_g_view_apidesign_renders_the_window_and_spec_opens_that_spec', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml'), entry(PETS, 'pets.yaml')], {}, `&spec=${encodeURIComponent(PETS)}`);
    expect(byTestId('apidesign-window')).not.toBeNull();
    await waitFor(() => expect(calls('spec_read')).toEqual([{ path: PETS }]));
    await waitFor(() => expect(rowOf(PETS)?.getAttribute('aria-selected')).toBe('true'));
    expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('false');
  });
});

describe('ac24 specs sidebar', () => {
  it('ac24_a_rows_follow_spec_list_with_name_path_title_and_counts', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml', 1, 2), entry(PETS, 'pets.yaml')], {}, `&spec=${encodeURIComponent(PETS)}`);
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(rows().map((r) => r.querySelector('.txt')?.textContent)).toEqual(['users.openapi.yaml', 'pets.yaml']);
    expect(rows().map((r) => r.title)).toEqual([USERS, PETS]);
    expect(textOf(countOf(USERS))).toBe('3');
    expect(countOf(USERS)?.title).toBe('3 problems');
    expect(countOf(USERS)?.getAttribute('aria-label')).toBe('3 problems');
    expect(countOf(PETS)).toBeNull();
  });

  it('ac24_b_clicking_a_row_opens_and_selects_it', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml'), entry(PETS, 'pets.yaml')]);
    await waitFor(() => expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('true'));
    await fireEvent.click(rowOf(PETS)!);
    await waitFor(() => expect(rowOf(PETS)?.getAttribute('aria-selected')).toBe('true'));
    expect(calls('spec_read').at(-1)).toEqual({ path: PETS });
    expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('false');
  });

  it('ac24_c_new_spec_names_it_calls_spec_create_and_selects_it', async () => {
    let list = [entry(PETS, 'pets.yaml')];
    const created = 'specs/users-api.yaml';
    await openWindow(() => list, {
      spec_create: ({ name }: { name: string }) => {
        list = [...list, entry(created, 'users-api.yaml')];
        return { path: created, text: `info:\n  title: ${name}\n`, revision: 'r1' };
      },
    });
    await waitFor(() => expect(byTestId('spec-new')).not.toBeNull());
    await fireEvent.click(byTestId('spec-new')!);
    const input = (await waitFor(() => byTestId('spec-name-input')!)) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Users API' } });
    await fireEvent.click(byTestId('spec-name-ok')!);
    await waitFor(() => expect(calls('spec_create')).toEqual([{ name: 'Users API' }]));
    await waitFor(() => expect(rowOf(created)?.getAttribute('aria-selected')).toBe('true'));
    expect(byTestId('spec-name-input')).toBeNull();
  });

  it('ac24_d_context_menu_renames_and_deletes', async () => {
    let list = [entry(PETS, 'pets.yaml'), entry(USERS, 'users.openapi.yaml')];
    let shown: MenuEntry[] = [];
    setMenuBackend(async (items) => {
      shown = items;
    });
    const pick = async (id: string) => {
      const item = shown.find((i) => 'id' in i && i.id === id);
      if (!item || !('action' in item)) throw new Error(`no menu item ${id}`);
      await item.action();
    };
    await openWindow(() => list, {
      spec_rename: ({ path }: { path: string }) => {
        list = list.map((s) => (s.path === path ? entry('specs/pet-store.yaml', 'pet-store.yaml') : s));
        return 'specs/pet-store.yaml';
      },
      spec_delete: ({ path }: { path: string }) => {
        list = list.filter((s) => s.path !== path);
        return null;
      },
    });
    await waitFor(() => expect(rowOf(USERS)).toBeDefined());

    await fireEvent.contextMenu(rowOf(PETS)!);
    await waitFor(() => expect(shown.map((i) => ('id' in i ? i.id : ''))).toEqual(['spec-rename', 'spec-delete']));
    await pick('spec-rename');
    const input = (await waitFor(() => byTestId('spec-name-input')!)) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Pet Store' } });
    await fireEvent.click(byTestId('spec-name-ok')!);
    await waitFor(() => expect(calls('spec_rename')).toEqual([{ path: PETS, name: 'Pet Store' }]));
    await waitFor(() => expect(rowOf('specs/pet-store.yaml')).toBeDefined());

    await fireEvent.contextMenu(rowOf(USERS)!);
    await pick('spec-delete');
    await waitFor(() => expect(byTestId('spec-delete-ok')).not.toBeNull());
    expect(calls('spec_delete')).toEqual([]);
    await fireEvent.click(byTestId('spec-delete-ok')!);
    await waitFor(() => expect(calls('spec_delete')).toEqual([{ path: USERS }]));
    await waitFor(() => expect(rowOf(USERS)).toBeUndefined());
  });

  it('ac24_e_empty_list_shows_spec_empty_with_new_spec', async () => {
    await openWindow(() => []);
    await waitFor(() => expect(byTestId('spec-empty')).not.toBeNull());
    expect(within(byTestId('spec-empty')!).getByTestId('spec-new')).toBeTruthy();
    expect(rows()).toHaveLength(0);
  });

  it('ac24_f_long_name_is_cut_with_its_path_as_title', async () => {
    const name = `${'u'.repeat(102)}.openapi.yaml`.padEnd(120, 'x');
    const path = `specs/${name}`;
    await openWindow(() => [entry(path, name)]);
    await waitFor(() => expect(rowOf(path)).toBeDefined());
    expect(rowOf(path)!.title).toBe(path);
    expect(rowOf(path)!.querySelector('.txt')?.textContent).toBe(name);
  });

  it('ac24_g_spec_exists_shows_the_error_and_keeps_the_sheet', async () => {
    await openWindow(() => [entry(PETS, 'pets.yaml')], {
      spec_create: () => {
        throw { code: 'spec.exists', message: 'exists', detail: { path: 'specs/pets.yaml' } };
      },
    });
    await waitFor(() => expect(byTestId('spec-new')).not.toBeNull());
    await fireEvent.click(byTestId('spec-new')!);
    const input = (await waitFor(() => byTestId('spec-name-input')!)) as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'Pets' } });
    await fireEvent.click(byTestId('spec-name-ok')!);
    await waitFor(() => expect(document.body.textContent).toContain('A spec named specs/pets.yaml already exists'));
    expect(byTestId('spec-name-input')).not.toBeNull();
  });

  it('ac24_h_open_spec_count_comes_from_the_live_lint', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml', 1, 2)]);
    await waitFor(() => expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('true'));
    lint.set(summary({ errors: 0, warnings: 0 }));
    await waitFor(() => expect(countOf(USERS)).toBeNull());
    lint.set(summary({ errors: 2, warnings: 3, hints: 4 }));
    await waitFor(() => expect(textOf(countOf(USERS))).toBe('5'));
    expect(countOf(USERS)?.title).toBe('5 problems');
  });
});

describe('ac27 toolbar title and summary', () => {
  async function openUsers() {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')]);
    await waitFor(() => expect(rowOf(USERS)?.getAttribute('aria-selected')).toBe('true'));
  }

  it('ac27_e_subtitle_counts_with_plurals', async () => {
    await openUsers();
    lint.set(summary());
    await waitFor(() => expect(textOf(byTestId('apidesign-subtitle'))).toBe('OpenAPI 3.1 · 4 paths · 2 warnings, 1 error'));
    lint.set(summary({ paths: 1, warnings: 1, errors: 0 }));
    await waitFor(() => expect(textOf(byTestId('apidesign-subtitle'))).toBe('OpenAPI 3.1 · 1 path · 1 warning, 0 errors'));
  });

  it('ac27_f_other_versions_are_not_openapi_and_the_title_is_the_file_name', async () => {
    await openUsers();
    expect(textOf(byTestId('apidesign-title'))).toBe('users.openapi.yaml');
    for (const version of [null, '3.2.0', '2.0']) {
      lint.set(summary({ version }));
      await waitFor(() => expect(textOf(byTestId('apidesign-subtitle'))).toBe('Not an OpenAPI document'));
    }
    lint.set(summary({ version: '3.0.3' }));
    await waitFor(() => expect(textOf(byTestId('apidesign-subtitle'))).toContain('OpenAPI 3.0 ·'));
  });
});

/** IPC handlers for the saved mock of spec `path`, running on 4010 with no hits. */
function running(path: string) {
  const s = saved(path);
  const info = { id: s.id, name: s.name, source: s.source, port: s.port, url: 'http://127.0.0.1:4010', running: true, knobs: s.knobs, operations: 5, examples: 0, error: null, warnings: [] };
  return { mock_server_list: () => [s], mock_list: () => [info], mock_traffic: () => [] };
}

/** A stopped saved mock of spec `path`. */
function saved(path: string): SavedMock {
  return { id: 'm-users', workspace_id: 'w1', root: '/w', name: 'Users mock', source: { type: 'spec', path }, port: 4010, knobs: { latency_ms: 0, error_rate: 0 }, seed: null };
}

const sources = import.meta.glob(['../../../ApiDesignWindow.svelte', './*.svelte'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Waits for the element of `testid`. */
const shown = (testid: string) =>
  waitFor(() => {
    const el = byTestId(testid);
    if (!el) throw new Error(`no ${testid}`);
    return el;
  });

/** The declarations of the rule `selector` in the `<style>` of the source file ending in `file`. */
function rule(file: string, selector: string): string {
  const src = Object.entries(sources).find(([p]) => p.endsWith(`/${file}`))![1];
  const css = src.slice(src.indexOf('<style>'));
  const at = css.search(new RegExp(`(^|\\n)\\s*${selector.replace(/\./g, '\\.')}\\s*\\{`));
  if (at < 0) return '';
  return css.slice(css.indexOf('{', at) + 1, css.indexOf('}', at));
}

describe('mock ui in the window', () => {
  it('ac27_e_specs_and_mock_servers_scroll_together_in_the_side', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')], { mock_server_list: () => [saved(USERS)] });
    const servers = await shown('mock-servers');
    const side = servers.closest('.side')!;
    expect(side.contains(byTestId('apidesign-sidebar'))).toBe(true);
    expect(rule('ApiDesignWindow.svelte', '.side')).toMatch(/overflow-y:\s*auto/);
    expect(rule('SpecSidebar.svelte', '.lists')).not.toMatch(/(^|[\s;])flex:/);
    expect(rule('SpecSidebar.svelte', '.lists')).not.toMatch(/overflow/);
  });

  it('ac28_a_the_mock_bar_shows_on_an_open_spec_in_both_views_and_not_without_one', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')]);
    await waitFor(() => expect(byTestId('mock-bar')).not.toBeNull());
    expect(byTestId('apidesign-window')!.querySelector('main')!.contains(byTestId('mock-bar'))).toBe(true);
    view.set('docs');
    await waitFor(() => expect(byTestId('spec-problems')).toBeNull());
    expect(byTestId('mock-bar')).not.toBeNull();
    cleanup();

    current.set(null);
    await openWindow(() => []);
    await waitFor(() => expect(byTestId('spec-empty')).not.toBeNull());
    expect(byTestId('mock-bar')).toBeNull();
  });

  it('ac30_e_traffic_shows_under_problems_only_when_the_open_spec_has_a_running_mock', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')]);
    await waitFor(() => expect(calls('mock_list').length).toBe(1));
    await waitFor(() => expect(byTestId('spec-problems')).not.toBeNull());
    expect(byTestId('mock-traffic')).toBeNull();
    expect(byTestId('spec-problems')!.classList.contains('fit')).toBe(false);
    cleanup();

    current.set(null);
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')], { mock_server_list: () => [saved(USERS)] });
    await waitFor(() => expect(byTestId('mock-bar')).not.toBeNull());
    await waitFor(() => expect(calls('mock_list').length).toBe(1));
    expect(byTestId('mock-traffic')).toBeNull();
    expect(byTestId('spec-problems')!.classList.contains('fit')).toBe(false);
    cleanup();

    current.set(null);
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')], running(USERS));
    const traffic = await shown('mock-traffic');
    expect(byTestId('mock-traffic-empty')).not.toBeNull();
    const problems = byTestId('spec-problems')!;
    expect(problems.parentElement).toBe(traffic.parentElement);
    expect(problems.compareDocumentPosition(traffic) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('ac30_f_with_traffic_problems_sizes_to_its_rows_and_traffic_takes_the_rest', async () => {
    await openWindow(() => [entry(USERS, 'users.openapi.yaml')], running(USERS));
    await waitFor(() => expect(byTestId('mock-traffic')).not.toBeNull());
    expect(byTestId('spec-problems')!.classList.contains('fit')).toBe(true);
    expect(rule('SpecProblems.svelte', '.spec-problems.fit')).toMatch(/flex:\s*0 1 auto/);
    expect(rule('SpecProblems.svelte', '.spec-problems')).toMatch(/flex:\s*1;/);
    expect(rule('MockTraffic.svelte', '.mock-traffic')).toMatch(/flex:\s*1;/);
  });
});
