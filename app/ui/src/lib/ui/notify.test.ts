// The notification views rendered over the `notify` store: the status message with Undo in the
// status bar, its warnings button and sheet, and the error cards (AC-07.a–e).

import { fireEvent, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

type Any = any;

const modules = import.meta.glob([
  './StatusMessage.svelte',
  './ErrorCard.svelte',
  '../stores/notify.ts',
  '../components/layout/StatusBar.svelte',
]);

type Svelte = typeof import('svelte');
let svelte: Svelte;
const mounted: Record<string, Any>[] = [];

/** Mounts `C` with the Svelte runtime the fresh views were compiled against. */
function render(C: Component<Any>, props: Record<string, Any> = {}) {
  const target = document.body.appendChild(document.createElement('div'));
  mounted.push(svelte.mount(C, { target, props }));
  svelte.flushSync();
  return { container: target };
}

const tick = async () => {
  svelte.flushSync();
  await svelte.tick();
};

/** Fresh store, translator, Svelte runtime and views sharing that store. */
async function fresh() {
  vi.resetModules();
  svelte = await import('svelte');
  const get = async (path: string) => {
    const load = modules[path];
    expect(load, path).toBeDefined();
    return (await load()) as Any;
  };
  const store = await get('../stores/notify.ts');
  return {
    notify: store.notify,
    STATUS_MS: store.STATUS_MS as number,
    StatusMessage: (await get('./StatusMessage.svelte')).default as Component<Any>,
    ErrorCard: (await get('./ErrorCard.svelte')).default as Component<Any>,
    StatusBar: (await get('../components/layout/StatusBar.svelte')).default as Component<Any>,
  };
}

const q = (testid: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
/** Waits until `testid` is rendered under `root`. */
const found = (testid: string, root: ParentNode = document) =>
  waitFor(() => {
    const el = q(testid, root);
    if (!el) throw new Error(`${testid} not rendered`);
    return el;
  });
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

afterEach(() => {
  for (const app of mounted.splice(0)) svelte.unmount(app);
  document.body.innerHTML = '';
  vi.useRealTimers();
});

// Messages and warnings use keys and codes already in `locales/en`: `import-done` ("Imported N
// items"), `import-undo`, the import warning codes (argument `location`) and engine error codes. A
// translated message shows its arguments and never the raw key.

const KEY = 'import-done';

describe('ErrorCard title arguments and second button', () => {
  const failed = { code: 'monitor.failed', message: 'm', detail: { target: 'Auth › Me', environment: 'Production', cause: '500', streak: '3' } };

  it('ac19_c_title_args_fill_the_title_and_secondary_adds_a_second_button', async () => {
    const { notify, ErrorCard } = await fresh();
    render(ErrorCard);
    const run = vi.fn();
    const other = vi.fn();
    notify.error(failed, {
      titleKey: 'monitor-card-title',
      titleArgs: { name: 'Health check' },
      action: { labelKey: 'monitor-card-show-run', run },
      secondary: { labelKey: 'monitor-card-mute', run: other },
    });
    const card = await found('error-card');
    // `monitor-card-title` takes `name`: the argument shows, no placeholder is left.
    expect(text(card)).toContain('Health check');
    expect(text(card)).not.toMatch(/\{\s*\$name\s*\}|monitor-card-title/);
    await fireEvent.click(q('error-card-secondary', card)!);
    expect(other).toHaveBeenCalledTimes(1);
    expect(run).not.toHaveBeenCalled();
  });

  it('ac19_c_a_card_without_secondary_has_no_second_button', async () => {
    const { notify, ErrorCard } = await fresh();
    render(ErrorCard);
    notify.error(failed, { titleKey: 'monitor-card-title', titleArgs: { name: 'Health check' }, action: { labelKey: 'import-undo', run: vi.fn() } });
    const card = await found('error-card');
    expect(q('error-card-action', card)).not.toBeNull();
    expect(q('error-card-secondary', card)).toBeNull();
  });
});

describe('StatusMessage', () => {
  it('shows the translated message as a polite status with an Undo button', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    notify.status(KEY, { count: 2 }, { undo: async () => undefined });
    const msg = await found('status-message');
    expect(msg.getAttribute('role')).toBe('status');
    expect(msg.getAttribute('aria-live') ?? 'polite').toBe('polite');
    expect(text(msg)).toContain('2');
    expect(text(msg)).not.toContain(KEY);
    expect(q('status-message-undo', msg)).not.toBeNull();
  });

  it('lives inside the status bar', async () => {
    const { notify, StatusBar } = await fresh();
    // The bar's environment and console stores follow window events: give them a mocked window.
    const { mockCommands } = await import('../../test/ipc-mock');
    mockCommands({});
    render(StatusBar);
    notify.status(KEY, { count: 2 }, { undo: async () => undefined });
    const msg = await found('status-message');
    expect(msg.closest('[data-testid="status-bar"]')).not.toBeNull();
  });

  it('Undo calls undo() once and hides the message', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    const button = await found('status-message-undo');
    await fireEvent.click(button);
    await waitFor(() => expect(q('status-message')).toBeNull());
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it('has no Undo button when the message has no undo', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    notify.status(KEY, { count: 1 });
    const msg = await found('status-message');
    expect(q('status-message-undo', msg)).toBeNull();
  });

  it('a new message replaces the old one', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    notify.status(KEY, { count: 111 });
    await found('status-message');
    notify.status(KEY, { count: 222 });
    await waitFor(() => expect(text(q('status-message'))).toContain('222'));
    expect(all('status-message')).toHaveLength(1);
    expect(text(q('status-message'))).not.toContain('111');
  });

  it('hides after STATUS_MS (8000) unless hovered, focused or listing warnings', async () => {
    const { notify, STATUS_MS, StatusMessage } = await fresh();
    expect(STATUS_MS).toBe(8000);
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    render(StatusMessage);
    const step = async (ms: number) => {
      vi.advanceTimersByTime(ms);
      await tick();
    };

    notify.status(KEY, { count: 1 });
    await tick();
    expect(q('status-message')).not.toBeNull();
    await step(STATUS_MS - 200);
    expect(q('status-message'), 'still shown before 8 s').not.toBeNull();
    await step(400);
    expect(q('status-message'), 'hidden after 8 s').toBeNull();

    notify.status(KEY, { count: 1 });
    await tick();
    await fireEvent.mouseEnter(q('status-message')!);
    await fireEvent.pointerEnter(q('status-message')!);
    await step(STATUS_MS * 2);
    expect(q('status-message'), 'kept while hovered').not.toBeNull();

    notify.status(KEY, { count: 1 }, { undo: async () => undefined });
    await tick();
    await fireEvent.focusIn(q('status-message-undo')!);
    await step(STATUS_MS * 2);
    expect(q('status-message'), 'kept while focused').not.toBeNull();

    notify.status(KEY, { count: 3 }, { warnings: [{ code: 'import.script_kept', args: { location: 'L' }, message: 'm' }] });
    await tick();
    await step(STATUS_MS * 2);
    expect(q('status-message'), 'kept with warnings').not.toBeNull();
  });
});

describe('warnings', () => {
  it('the warnings button counts them and opens warnings-sheet listing each translated by code + args', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    const warnings = [
      { code: 'import.script_kept', args: { location: 'Folder Alpha' }, message: 'engine text one' },
      { code: 'import.graphql_as_raw', args: { location: 'Folder Beta' }, message: 'engine text two' },
      { code: 'import.body_disabled', args: { location: 'Folder Gamma' }, message: 'engine text three' },
    ];
    notify.status(KEY, { count: 4 }, { warnings });
    const msg = await found('status-message');
    const button = q('status-message-warnings', msg)!;
    expect(button).not.toBeNull();
    expect(text(button)).toContain('3');
    expect(q('warnings-sheet')).toBeNull();
    await fireEvent.click(button);
    const sheet = await found('warnings-sheet');
    for (const w of warnings) {
      expect(text(sheet)).toContain(w.args.location);
      expect(text(sheet)).not.toContain(w.message);
    }
  });

  it('a message without warnings has no warnings button', async () => {
    const { notify, StatusMessage } = await fresh();
    render(StatusMessage);
    notify.status(KEY, { count: 1 });
    const msg = await found('status-message');
    expect(q('status-message-warnings', msg)).toBeNull();
  });
});

describe('ErrorCard', () => {
  /** An IPC error (`{ code, message, detail }`, AR-62). */
  const info = (code: string, detail: Record<string, string> = {}) => ({ code, message: 'm', detail });

  it('is an alert with the title translated by code, the code, Details, the action and close', async () => {
    const { notify, ErrorCard } = await fresh();
    render(ErrorCard);
    const run = vi.fn();
    // Action shape from the shared Frontend contract: `{ labelKey: string; run: () => void }`.
    notify.error(info('workspace.path_outside', { path: '/etc/passwd' }), { action: { labelKey: 'import-undo', run } });
    const card = await found('error-card');
    expect(card.getAttribute('role')).toBe('alert');
    expect(text(card)).toContain('/etc/passwd');
    expect(text(q('error-card-code', card))).toBe('workspace.path_outside');

    // Details opens a selectable section with the engine message and the detail fields.
    const message = 'engine says: outside';
    expect(text(card)).not.toContain(message);
    notify.error({ code: 'http.timeout', message, detail: { timeout_ms: '30000' } });
    const second = await waitFor(() => {
      const el = all('error-card').find((c) => text(q('error-card-code', c)) === 'http.timeout');
      if (!el) throw new Error('no http.timeout card');
      return el;
    });
    expect(text(second)).not.toContain(message);
    await fireEvent.click(q('error-card-details', second)!);
    await waitFor(() => expect(text(second)).toContain(message));
    expect(text(second)).toContain('timeout_ms');
    const holder = Array.from(second.querySelectorAll<HTMLElement>('*')).filter((el) => text(el).includes(message));
    expect(holder[holder.length - 1].closest('[data-selectable]'), 'details are selectable').not.toBeNull();

    await fireEvent.click(q('error-card-action', card)!);
    expect(run).toHaveBeenCalledTimes(1);

    await fireEvent.click(q('error-card-close', card)!);
    await waitFor(() => expect(card.isConnected).toBe(false));
    expect(all('error-card')).toHaveLength(1);
  });

  it('has no action button without an action', async () => {
    const { notify, ErrorCard } = await fresh();
    render(ErrorCard);
    notify.error(info('http.timeout'));
    const card = await found('error-card');
    expect(q('error-card-action', card)).toBeNull();
    expect(text(q('error-card-code', card))).toBe('http.timeout');
  });

  it('keeps at most three cards; a fourth pushes the oldest out', async () => {
    const { notify, ErrorCard } = await fresh();
    render(ErrorCard);
    for (const code of ['http.timeout', 'http.dns', 'http.connect', 'http.tls']) notify.error(info(code));
    await waitFor(() => expect(all('error-card')).toHaveLength(3));
    const codes = all('error-card').map((c) => text(q('error-card-code', c)));
    expect(codes.sort()).toEqual(['http.connect', 'http.dns', 'http.tls']);
  });
});
