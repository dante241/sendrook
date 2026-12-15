// The sidebar's Mock servers (AC-27.a-d): heading without an add button, the saved mocks in order with
// their dot, name and port or "stopped", a click opening the spec, the context menu's Start / Stop /
// Delete. The mock bar (AC-28.b-f, AC-29): switch, address, source caption, a refused start, and the
// latency / error rate fields saved 300 ms after the last valid edit.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MockInfo, SavedMock } from '../../bindings';
import { setLang } from '../../i18n';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { current } from '../../stores/apidesign';
import { loadMocks, resetMocks } from '../../stores/mock';
import { notify } from '../../stores/notify';
import { calls, mockCommands } from '../../../test/ipc-mock';
import MockBar from './MockBar.svelte';
import MockServerList from './MockServerList.svelte';

type Json = any;

const USERS_PATH = 'specs/users.openapi.yaml';
const PETS_PATH = 'specs/petstore.yaml';

// The GUI fixture: Users mock running on 4010 with 6 saved examples, Petstore mock stopped.
const USERS: SavedMock = {
  id: 'm-users',
  workspace_id: 'w1',
  root: '/w',
  name: 'Users mock',
  source: { type: 'spec', path: USERS_PATH },
  port: 4010,
  knobs: { latency_ms: 120, error_rate: 5 },
  seed: null,
};
const PETS: SavedMock = {
  id: 'm-pets',
  workspace_id: 'w1',
  root: '/w',
  name: 'Petstore mock',
  source: { type: 'spec', path: PETS_PATH },
  port: 4011,
  knobs: { latency_ms: 0, error_rate: 0 },
  seed: null,
};

function info(saved: SavedMock, patch: Partial<MockInfo> = {}): MockInfo {
  return {
    id: saved.id,
    name: saved.name,
    source: saved.source,
    port: saved.port,
    url: `http://127.0.0.1:${saved.port}`,
    running: true,
    knobs: saved.knobs,
    operations: 5,
    examples: 6,
    error: null,
    warnings: [],
    ...patch,
  } as MockInfo;
}

/** The fixture backend, `extra` replacing or adding handlers; loads the mock store from it. */
async function engine(extra: Record<string, (a: Json) => unknown> = {}, saved = [USERS, PETS], live = [info(USERS)]) {
  mockCommands({
    mock_server_list: () => saved,
    mock_list: () => live,
    mock_traffic: () => [],
    spec_read: (a: Json) => ({ path: a.path, text: 'openapi: 3.1.0\n', revision: 'r1' }),
    spec_lint: () => ({ version: '3.1.0', paths: 0, operations: 0, errors: 0, warnings: 0, hints: 0, problems: [] }),
    ...extra,
  } as never);
  await loadMocks();
}

const open = (path: string) => current.set({ path, text: 'openapi: 3.1.0\n', revision: 'r1' });
const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="mock-server-row"]'));
const rowOf = (id: string) => rows().find((r) => r.dataset.id === id)!;
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const toggle = () => screen.getByRole('switch') as HTMLInputElement;
const latency = () => byTestId('mock-latency') as HTMLInputElement;
const errorRate = () => byTestId('mock-error-rate') as HTMLInputElement;

/** The context menu of `row`, as shown. */
async function menuOf(row: HTMLElement): Promise<MenuEntry[]> {
  let shown: MenuEntry[] = [];
  setMenuBackend(async (items) => {
    shown = items;
  });
  await fireEvent.contextMenu(row);
  return shown;
}

const labels = (items: MenuEntry[]) => items.map((i) => ('label' in i ? i.label : ''));
const run = (items: MenuEntry[], label: string) => {
  const item = items.find((i) => 'label' in i && i.label === label) as Json;
  return item.action();
};

beforeEach(() => {
  setLang('en');
  notify.clear();
  resetMocks();
  current.set(null);
});

afterEach(() => {
  cleanup();
  setMenuBackend(null);
  vi.useRealTimers();
  setLang('en');
});

describe('Mock servers sidebar', () => {
  it('names the list Mock servers with a heading and no add button (AC-27.a)', async () => {
    await engine();
    render(MockServerList);
    const list = byTestId('mock-servers')!;
    expect(list.getAttribute('aria-label')).toBe('Mock servers');
    expect(textOf(list.querySelector('.sec'))).toBe('Mock servers');
    expect(list.querySelectorAll('.sec button')).toHaveLength(0);
    expect(rows().every((r) => r.tagName === 'BUTTON')).toBe(true);
  });

  it('lists the mocks in mock_server_list order with dot, name and port or stopped (AC-27.b)', async () => {
    await engine();
    render(MockServerList);
    expect(rows().map((r) => r.dataset.id)).toEqual(['m-users', 'm-pets']);
    const [users, pets] = rows();
    expect(users.dataset.running).toBe('true');
    expect(pets.dataset.running).toBe('false');
    expect(textOf(users.querySelector('.txt'))).toBe('Users mock');
    expect(textOf(pets.querySelector('.txt'))).toBe('Petstore mock');
    expect(textOf(users.querySelector('[data-testid="mock-server-state"]'))).toBe(':4010');
    expect(textOf(pets.querySelector('[data-testid="mock-server-state"]'))).toBe('stopped');
    const dot = (r: HTMLElement) => r.querySelector<HTMLElement>('[data-testid="mock-server-dot"]')!;
    expect(dot(users).classList).toContain('dotc');
    expect(dot(users).classList).toContain('env-green');
    expect(dot(pets).classList).toContain('env-gray');
    expect(dot(users).getAttribute('aria-hidden')).toBe('true');
    expect(dot(pets).getAttribute('aria-hidden')).toBe('true');
  });

  it('keeps the mock name as saved in Vietnamese and hides while there is no mock', async () => {
    setLang('vi');
    await engine();
    render(MockServerList);
    expect(textOf(rowOf('m-users').querySelector('.txt'))).toBe('Users mock');
    expect(textOf(rowOf('m-pets').querySelector('[data-testid="mock-server-state"]'))).toBe('đã dừng');
    cleanup();
    await engine({}, [], []);
    render(MockServerList);
    expect(byTestId('mock-servers')).toBeNull();
  });

  it('opens the spec of the clicked mock (AC-27.c)', async () => {
    await engine();
    render(MockServerList);
    await fireEvent.click(rowOf('m-users'));
    await waitFor(() => expect(calls('spec_read')).toEqual([{ path: USERS_PATH }]));
  });

  it('starts a stopped mock, stops a running one and deletes from the context menu (AC-27.d)', async () => {
    await engine({
      mock_start: (a) => info(a.id === 'm-pets' ? PETS : USERS),
      mock_stop: () => true,
      mock_server_delete: () => null,
    });
    render(MockServerList);

    const petsMenu = await menuOf(rowOf('m-pets'));
    expect(labels(petsMenu)).toEqual(['Start', 'Delete']);
    await run(petsMenu, 'Start');
    expect(calls('mock_start')).toEqual([{ id: 'm-pets' }]);
    await waitFor(() => expect(rowOf('m-pets').dataset.running).toBe('true'));

    const usersMenu = await menuOf(rowOf('m-users'));
    expect(labels(usersMenu)).toEqual(['Stop', 'Delete']);
    await run(usersMenu, 'Stop');
    expect(calls('mock_stop')).toEqual([{ id: 'm-users' }]);

    await run(await menuOf(rowOf('m-users')), 'Delete');
    expect(calls('mock_server_delete')).toEqual([{ id: 'm-users' }]);
    await waitFor(() => expect(rows().map((r) => r.dataset.id)).toEqual(['m-pets']));
  });
});

describe('Mock bar', () => {
  it('shows nothing without an open spec', async () => {
    await engine();
    render(MockBar);
    expect(byTestId('mock-bar')).toBeNull();
  });

  it('labels the switch with the spec file name, on while its mock runs (AC-28.b)', async () => {
    await engine();
    open(USERS_PATH);
    render(MockBar);
    const sw = toggle();
    expect(sw.dataset.testid).toBe('mock-toggle');
    expect(sw.getAttribute('aria-label')).toBe('Mock server for users.openapi.yaml');
    expect(sw.getAttribute('aria-checked')).toBe('true');
    expect(sw.checked).toBe(true);
    expect(textOf(byTestId('mock-bar')!.querySelector('b'))).toBe('Mock server');
  });

  it('creates then starts the mock of a spec without one, in that order (AC-28.c)', async () => {
    const order: string[] = [];
    const created: SavedMock = { ...PETS, id: 'm-new', source: { type: 'spec', path: 'specs/new.yaml' } };
    await engine({
      mock_server_create: () => {
        order.push('create');
        return created;
      },
      mock_start: (a) => {
        order.push(`start ${a.id}`);
        return info(created);
      },
    });
    open('specs/new.yaml');
    render(MockBar);
    expect(toggle().checked).toBe(false);
    await fireEvent.click(toggle());
    await waitFor(() => expect(toggle().getAttribute('aria-checked')).toBe('true'));
    expect(calls('mock_server_create')).toEqual([{ path: 'specs/new.yaml' }]);
    expect(calls('mock_start')).toEqual([{ id: 'm-new' }]);
    expect(order).toEqual(['create', 'start m-new']);
  });

  it('only starts a saved mock, and stops a running one (AC-28.c)', async () => {
    await engine({ mock_start: () => info(PETS), mock_stop: () => true, mock_server_create: () => PETS });
    open(PETS_PATH);
    const { unmount } = render(MockBar);
    await fireEvent.click(toggle());
    await waitFor(() => expect(toggle().checked).toBe(true));
    expect(calls('mock_start')).toEqual([{ id: 'm-pets' }]);
    expect(calls('mock_server_create')).toEqual([]);
    unmount();

    open(USERS_PATH);
    render(MockBar);
    await fireEvent.click(toggle());
    await waitFor(() => expect(toggle().checked).toBe(false));
    expect(calls('mock_stop')).toEqual([{ id: 'm-users' }]);
    expect(toggle().getAttribute('aria-checked')).toBe('false');
  });

  it('shows the live URL while running and the saved port while stopped (AC-28.d)', async () => {
    await engine();
    open(USERS_PATH);
    render(MockBar);
    expect(textOf(byTestId('mock-url'))).toBe('http://127.0.0.1:4010');
    open(PETS_PATH);
    await waitFor(() => expect(textOf(byTestId('mock-url'))).toBe('http://127.0.0.1:4011'));
  });

  it('says where the mock answers from, the whole sentence in its title (AC-28.e)', async () => {
    await engine();
    open(USERS_PATH);
    render(MockBar);
    const source = byTestId('mock-source')!;
    expect(textOf(source)).toBe('from spec + 6 saved examples');
    expect(source.getAttribute('title')).toBe('from spec + 6 saved examples');
    cleanup();

    await engine({}, [USERS, PETS], [info(USERS, { examples: 0 })]);
    render(MockBar);
    expect(textOf(byTestId('mock-source'))).toBe('from spec');
    expect(byTestId('mock-source')!.getAttribute('title')).toBe('from spec');
  });

  it('shows a refused start with its code and translated text, gone after a start that works (AC-28.f)', async () => {
    let fail = true;
    await engine({
      mock_start: () => {
        if (fail) throw { code: 'mock.port_in_use', message: 'busy', detail: { port: '4011' } };
        return info(PETS);
      },
    });
    open(PETS_PATH);
    render(MockBar);
    await fireEvent.click(toggle());
    const error = await screen.findByTestId('mock-bar-error');
    expect(error.dataset.code).toBe('mock.port_in_use');
    expect(textOf(error)).toBe('Port 4011 is already in use');
    expect(toggle().getAttribute('aria-checked')).toBe('false');
    expect(toggle().checked).toBe(false);

    fail = false;
    await fireEvent.click(toggle());
    await waitFor(() => expect(byTestId('mock-bar-error')).toBeNull());
    expect(toggle().checked).toBe(true);
  });

  it('fills latency and error rate from the saved knobs, labelled by their visible text (AC-29.a)', async () => {
    await engine();
    open(USERS_PATH);
    render(MockBar);
    expect(latency().value).toBe('120');
    expect(errorRate().value).toBe('5');
    expect(screen.getByLabelText('Latency')).toBe(latency());
    expect(screen.getByLabelText('Error rate')).toBe(errorRate());
    expect(latency().classList).toContain('mono');
    expect(errorRate().classList).toContain('mono');
  });

  it('saves the knobs once, 300 ms after the last edit (AC-29.b)', async () => {
    await engine({ mock_update: (a) => info(USERS, { knobs: a.knobs }) });
    open(USERS_PATH);
    render(MockBar);
    vi.useFakeTimers();
    await fireEvent.input(latency(), { target: { value: '2' } });
    await fireEvent.input(latency(), { target: { value: '25' } });
    await fireEvent.input(latency(), { target: { value: '250' } });
    await vi.advanceTimersByTimeAsync(299);
    expect(calls('mock_update')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(calls('mock_update')).toEqual([{ id: 'm-users', knobs: { latency_ms: 250, error_rate: 5 } }]);
  });

  it('takes a decimal error rate, and saves the knobs of a stopped mock too (AC-29.c)', async () => {
    await engine({ mock_update: (a) => info(PETS, { running: false, knobs: a.knobs }) });
    open(PETS_PATH);
    render(MockBar);
    vi.useFakeTimers();
    await fireEvent.input(errorRate(), { target: { value: '5.5' } });
    await vi.advanceTimersByTimeAsync(300);
    expect(calls('mock_update')).toEqual([{ id: 'm-pets', knobs: { latency_ms: 0, error_rate: 5.5 } }]);
  });

  it('marks an out-of-range or non-numeric value with its help and saves nothing (AC-29.d)', async () => {
    await engine({ mock_update: (a) => info(USERS, { knobs: a.knobs }) });
    open(USERS_PATH);
    render(MockBar);
    vi.useFakeTimers();
    const help = (input: HTMLInputElement) => document.getElementById(input.getAttribute('aria-describedby') ?? '');
    expect(latency().getAttribute('aria-invalid')).toBeNull();
    await fireEvent.input(errorRate(), { target: { value: '101' } });
    expect(errorRate().getAttribute('aria-invalid')).toBe('true');
    expect(textOf(help(errorRate()))).toBe('Use a number from 0 to 100');
    await vi.advanceTimersByTimeAsync(300);
    expect(calls('mock_update')).toEqual([]);

    for (const value of ['-1', '60001', 'abc', '']) {
      await fireEvent.input(latency(), { target: { value } });
      expect(latency().getAttribute('aria-invalid')).toBe('true');
      expect(textOf(help(latency()))).toBe('Use a whole number from 0 to 60000');
    }
    await vi.advanceTimersByTimeAsync(300);
    expect(calls('mock_update')).toEqual([]);
  });
});
