// The notification store and the `undo` command: one status message whose Undo runs once, a newer
// message replacing it, the 8 s auto-hide, ⌘Z running that Undo outside text fields and leaving the
// key to the field otherwise, and the old toast files gone (AC-07.a, b, f, g).

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Any = any;

// Node built-ins without Node typings in this package (see `foundation.test.ts`).
const builtin = (id: string) =>
  (globalThis as unknown as { process: { getBuiltinModule(id: string): Any } }).process.getBuiltinModule(id);
const { existsSync, readdirSync, readFileSync, statSync } = builtin('node:fs');
const { dirname, join, resolve } = builtin('node:path');
const { fileURLToPath } = builtin('node:url');

const here: string = dirname(fileURLToPath(import.meta.url));
const lib: string = resolve(here, '..');

const sources = import.meta.glob(['./notify.ts', '../commands.ts', '../shortcuts.ts']);

/** Fresh copies of the store and the command modules, sharing one store. */
async function fresh(): Promise<{ notify: Any; STATUS_MS: number; commands: Any; shortcuts: Any }> {
  vi.resetModules();
  const load = sources['./notify.ts'];
  expect(load, 'lib/stores/notify.ts').toBeDefined();
  const store = (await load()) as Any;
  const commands = (await sources['../commands.ts']()) as Any;
  const shortcuts = (await sources['../shortcuts.ts']()) as Any;
  return { notify: store.notify, STATUS_MS: store.STATUS_MS, commands, shortcuts };
}

function mockMac() {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue('MacIntel');
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)');
}

function cmdZ(target: Element): KeyboardEvent {
  const ev = new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', metaKey: true, bubbles: true, cancelable: true });
  target.dispatchEvent(ev);
  return ev;
}

const flush = () => new Promise((r) => setTimeout(r, 0));

let unbind: (() => void) | null = null;

beforeEach(() => {
  document.body.innerHTML = '';
});

afterEach(() => {
  unbind?.();
  unbind = null;
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

// `import-done` is a message key already in `locales/en`.
const KEY = 'import-done';

describe('status message', () => {
  it('auto-hides after 8000 ms', async () => {
    const { STATUS_MS } = await fresh();
    expect(STATUS_MS).toBe(8000);
  });

  it("undoLatest runs the message's Undo once; a second call has nothing left to run", async () => {
    const { notify } = await fresh();
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    notify.undoLatest();
    await flush();
    expect(undo).toHaveBeenCalledTimes(1);
    notify.undoLatest();
    await flush();
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it('a new status message replaces the old one and its Undo', async () => {
    const { notify } = await fresh();
    const first = vi.fn(async () => undefined);
    const second = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo: first });
    notify.status(KEY, { count: 2 }, { undo: second });
    notify.undoLatest();
    await flush();
    expect(second).toHaveBeenCalledTimes(1);
    expect(first).not.toHaveBeenCalled();

    const third = vi.fn(async () => undefined);
    notify.status(KEY, { count: 3 }, { undo: third });
    notify.status(KEY, { count: 4 });
    notify.undoLatest();
    await flush();
    expect(third).not.toHaveBeenCalled();
  });

  it('is gone after STATUS_MS, but stays while it lists warnings', async () => {
    const { notify, STATUS_MS } = await fresh();
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const undo = vi.fn(async () => undefined);

    notify.status(KEY, { count: 1 }, { undo });
    vi.advanceTimersByTime(STATUS_MS - 100);
    notify.status(KEY, { count: 2 }, { undo });
    vi.advanceTimersByTime(STATUS_MS - 100);
    notify.undoLatest();
    await Promise.resolve();
    expect(undo, 'the replacing message has its own 8 s').toHaveBeenCalledTimes(1);

    notify.status(KEY, { count: 1 }, { undo });
    vi.advanceTimersByTime(STATUS_MS + 100);
    notify.undoLatest();
    await Promise.resolve();
    expect(undo, 'hidden after 8 s').toHaveBeenCalledTimes(1);

    const warnings = [{ code: 'import.script_kept', args: { location: 'L' }, message: 'm' }];
    notify.status(KEY, { count: 3 }, { undo, warnings });
    vi.advanceTimersByTime(STATUS_MS * 3);
    notify.undoLatest();
    await Promise.resolve();
    expect(undo, 'kept with warnings').toHaveBeenCalledTimes(2);
  });
});

describe('undo command', () => {
  it('is unavailable with notify-undo-none when no status message has an Undo', async () => {
    const { notify, commands } = await fresh();
    expect(commands.availability('undo')).toEqual({ enabled: false, reasonKey: 'notify-undo-none' });
    notify.status(KEY, { count: 1 });
    expect(commands.availability('undo')).toEqual({ enabled: false, reasonKey: 'notify-undo-none' });
  });

  it('is available with an Undo while focus is outside text fields; executeCommand runs it', async () => {
    const { notify, commands } = await fresh();
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    expect(commands.availability('undo').enabled).toBe(true);
    await commands.executeCommand('undo');
    await flush();
    expect(undo).toHaveBeenCalledTimes(1);
    expect(commands.availability('undo').enabled).toBe(false);
  });

  it.for([
    ['input', '<input data-testid="url-input" />'],
    ['textarea', '<textarea></textarea>'],
    ['contenteditable', '<div contenteditable="true" tabindex="0"></div>'],
    ['CodeMirror', '<div class="cm-editor"><div class="cm-content" contenteditable="true" tabindex="0"></div></div>'],
  ])('is unavailable with notify-undo-none while focus is in a %s', async ([, markup]) => {
    const { notify, commands } = await fresh();
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    document.body.innerHTML = markup;
    const field = document.body.querySelector<HTMLElement>('input, textarea, [contenteditable]')!;
    field.focus();
    expect(document.activeElement).toBe(field);
    expect(commands.availability('undo')).toEqual({ enabled: false, reasonKey: 'notify-undo-none' });
  });
});

describe('⌘Z through bindShortcuts', () => {
  it('runs the Undo when focus is not in a text field, consuming the key', async () => {
    mockMac();
    const { notify, shortcuts } = await fresh();
    unbind = shortcuts.bindShortcuts(() => ({}));
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    const ev = cmdZ(document.body);
    await flush();
    expect(undo).toHaveBeenCalledTimes(1);
    expect(ev.defaultPrevented).toBe(true);
  });

  it('focus in url-input: the Undo does not run and the key is left to the field', async () => {
    mockMac();
    const { notify, shortcuts } = await fresh();
    unbind = shortcuts.bindShortcuts(() => ({}));
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    document.body.innerHTML = '<input data-testid="url-input" />';
    const url = document.body.querySelector('input')!;
    url.focus();
    const ev = cmdZ(url);
    await flush();
    expect(undo).not.toHaveBeenCalled();
    expect(ev.defaultPrevented).toBe(false);
  });

  it('focus in CodeMirror: the Undo does not run and the key is left to the editor', async () => {
    mockMac();
    const { notify, shortcuts } = await fresh();
    unbind = shortcuts.bindShortcuts(() => ({}));
    const undo = vi.fn(async () => undefined);
    notify.status(KEY, { count: 1 }, { undo });
    document.body.innerHTML = '<div class="cm-editor"><div class="cm-content" contenteditable="true" tabindex="0"></div></div>';
    const content = document.body.querySelector<HTMLElement>('.cm-content')!;
    content.focus();
    const ev = cmdZ(content);
    await flush();
    expect(undo).not.toHaveBeenCalled();
    expect(ev.defaultPrevented).toBe(false);
  });

  it('with nothing to undo the key is not consumed', async () => {
    mockMac();
    const { shortcuts } = await fresh();
    unbind = shortcuts.bindShortcuts(() => ({}));
    const ev = cmdZ(document.body);
    await flush();
    expect(ev.defaultPrevented).toBe(false);
  });
});

describe('old toasts', () => {
  function files(dir: string): string[] {
    return (readdirSync(dir) as string[]).flatMap((name) => {
      const path: string = join(dir, name);
      return statSync(path).isDirectory() ? files(path) : [path];
    });
  }

  it('stores/toasts.ts and common/Toasts.svelte are deleted', () => {
    expect(existsSync(join(lib, 'stores/toasts.ts'))).toBe(false);
    expect(existsSync(join(lib, 'components/common/Toasts.svelte'))).toBe(false);
  });

  it('no source renders toast-stack', () => {
    const src = resolve(lib, '..');
    const hits = files(src)
      .filter((f) => /\.(svelte|ts)$/.test(f) && !f.endsWith('.test.ts'))
      .filter((f) => (readFileSync(f, 'utf8') as string).includes('toast-stack'));
    expect(hits).toEqual([]);
  });
});
