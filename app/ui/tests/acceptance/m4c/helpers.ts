// Helpers of the interop acceptance files: `ImportBatch` fixtures shaped like the
// generated bindings (the artboard's six-row batch), driving the Import sheet, the fake
// native drop backend (`setDropBackend` of `lib/import/drop.ts`, loaded lazily so a
// missing module fails only the test that needs it) and submenu lookups in recorded menus.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import { bootWorkspace, byTestId, envSnapshot, one, type Json, type RecordedMenu, type World } from '../harness';
import { runFromPalette } from '../m2/helpers';
import { find, load, settle, text } from '../m4r/helpers';

export { find, settle, text };

// ---------------------------------------------------------------- batch fixtures

export const BATCH_ID = '01HXACCEPTB0000000000000B1';
export const REVISION = 5;

/** The four paths the artboard's batch came from. */
export const PICKED = ['/Users/ann/Downloads/team', '/Users/ann/Downloads/auth', '/Users/ann/Downloads/swagger.json', '/Users/ann/Downloads/checkout.har'];

export function item(key: string, kind: 'collection' | 'environment' | 'globals', name: string, patch: Json = {}): Json {
  return { key, kind, name, rename: null, folders: 0, requests: 0, variables: 0, included_default: true, ...patch };
}

export function source(path: string, name: string, format: string | null, items: Json[], patch: Json = {}): Json {
  return { path, name, files: 1, format, error: null, items, examples: 0, scripts: 0, secrets: 0, warnings: [], ...patch };
}

export function batch(sources: Json[], patch: Json = {}): Json {
  return { id: BATCH_ID, inputs: 4, sources, secret_names: [], warnings: [], ...patch };
}

export function warning(code: string, args: Record<string, string>): Json {
  return { code, message: `${code} message`, args };
}

export const SCRIPT_KEPT = warning('import.script_kept', { location: 'Team API / Auth / Login' });
export const BLOCK_KEPT = warning('import.block_kept', { location: 'Users / List users', block: 'docs' });
export const ENV_RENAMED = warning('import.env_renamed', { from: 'dev', to: 'Development (2)' });
export const FILE_SKIPPED = warning('import.file_skipped', { file: 'notes.txt', reason: 'unknown_format' });

/** The artboard's batch: 4 inputs, 6 sources, 6 rows, HAR not included by default, 67 requests selected. */
export function artboardBatch(suffix = ''): Json {
  const k = (key: string) => `${key}${suffix}`;
  const dl = '/Users/ann/Downloads';
  return batch(
    [
      source(
        `${dl}/team/team.postman_collection.json`,
        'team.postman_collection.json',
        'postman_collection',
        [item(k('k-team'), 'collection', 'Team API', { folders: 3, requests: 36 })],
        {
          scripts: 10,
          examples: 6,
          secrets: 4,
          warnings: [SCRIPT_KEPT],
        },
      ),
      source(
        `${dl}/team/dev.postman_environment.json`,
        'dev.postman_environment.json',
        'postman_environment',
        [item(k('k-dev'), 'environment', 'dev', { rename: 'Development (2)', variables: 2 })],
        {
          warnings: [ENV_RENAMED],
        },
      ),
      source(`${dl}/team/globals.postman_globals.json`, 'globals.postman_globals.json', 'postman_globals', [
        item(k('k-globals'), 'globals', 'Globals', { variables: 5 }),
      ]),
      source(`${dl}/auth`, 'auth', 'bruno', [item(k('k-auth'), 'collection', 'Auth', { folders: 2, requests: 12 })], {
        files: 12,
        scripts: 4,
        warnings: [BLOCK_KEPT],
      }),
      source(`${dl}/swagger.json`, 'swagger.json', 'swagger2', [item(k('k-pet'), 'collection', 'Petstore', { requests: 19 })]),
      source(`${dl}/checkout.har`, 'checkout.har', 'har', [item(k('k-har'), 'collection', 'Browser session', { requests: 143, included_default: false })]),
    ],
    { secret_names: ['accessToken', 'clientSecret', 'apiKey', 'dbPassword'], warnings: [FILE_SKIPPED] },
  );
}

/** The selected keys of the artboard batch, in row order. */
export const DEFAULT_INCLUDE = ['k-team', 'k-dev', 'k-globals', 'k-auth', 'k-pet'];

export function importReport(): Json {
  return { created: ['01HXACCEPTC0000000000000C9'], environments: [], tree: { root: '/ws', name: 'Acceptance', read_only: false, nodes: [] }, warnings: [] };
}

// ---------------------------------------------------------------- the Import sheet

/** Boots the default workspace with the batch commands mocked (`import_preview_paths` → `paths`). */
export async function bootImport(handlers: Record<string, (a: Json) => unknown> = {}, patch: Partial<World> = {}) {
  return bootWorkspace({
    envSnapshot: envSnapshot({ revision: REVISION }),
    ...patch,
    handlers: {
      import_preview_paths: () => artboardBatch(),
      import_preview_text: () =>
        batch([source('', 'Pasted text', 'curl', [item('k-text', 'collection', 'cURL', { requests: 1 })], { files: 0 })], { inputs: 1 }),
      import_commit: () => importReport(),
      ...handlers,
    },
  });
}

/** Opens the Import sheet from the palette at its Source step. */
export async function openImport(): Promise<HTMLElement> {
  await runFromPalette('import-open');
  return find('import-dialog');
}

export function importRows(): HTMLElement[] {
  return byTestId('import-row');
}

export function rowKeys(): string[] {
  return importRows().map((r) => r.dataset.key ?? '');
}

export function rowByKey(key: string): HTMLElement {
  const row = importRows().find((r) => r.dataset.key === key);
  if (!row) throw new Error(`no import-row ${key} (have ${rowKeys().join(', ')})`);
  return row;
}

/** The include checkbox of `row` (the input itself when the testid wraps one). */
export function checkOf(row: HTMLElement): HTMLElement {
  const el = one('import-row-check', row);
  if (!el) throw new Error(`row ${row.dataset.key} has no import-row-check`);
  return el.querySelector<HTMLInputElement>('input') ?? el;
}

export function isChecked(el: HTMLElement): boolean {
  return el instanceof HTMLInputElement ? el.checked : el.getAttribute('aria-checked') === 'true';
}

export async function toggle(key: string): Promise<void> {
  await fireEvent.click(checkOf(rowByKey(key)));
  await settle();
}

export function commitButton(): HTMLButtonElement {
  const b = one('import-commit');
  if (!b) throw new Error('no import-commit');
  return b as HTMLButtonElement;
}

/** The sheet title text: the first heading-like element of the dialog. */
export function titleOf(dialog: HTMLElement): string {
  const labelled = dialog.getAttribute('aria-labelledby');
  const el = (labelled && document.getElementById(labelled)) || dialog.querySelector('h1, h2, h3, [role="heading"], b');
  return text(el);
}

// ---------------------------------------------------------------- native drop (fake backend)

export type DropEvent = { type: 'enter'; paths: string[] } | { type: 'over' } | { type: 'leave' } | { type: 'drop'; paths: string[] };

/** Routes native drag-and-drop to a fake: `emit` delivers events to whatever the app listens with. */
export class FakeDrop {
  handlers: ((e: DropEvent) => void)[] = [];

  async install(): Promise<void> {
    const mod = await load<{ setDropBackend: (b: ((h: (e: DropEvent) => void) => Promise<() => void>) | null) => void }>('lib/import/drop.ts');
    mod.setDropBackend(async (handler) => {
      this.handlers.push(handler);
      return () => {
        this.handlers = this.handlers.filter((h) => h !== handler);
      };
    });
  }

  async uninstall(): Promise<void> {
    const mod = await load<{ setDropBackend: (b: null) => void }>('lib/import/drop.ts');
    mod.setDropBackend(null);
    this.handlers = [];
  }

  /** Waits for the app to listen. */
  async listening(): Promise<void> {
    await waitFor(() => expect(this.handlers.length).toBeGreaterThan(0));
  }

  async emit(e: DropEvent): Promise<void> {
    for (const h of [...this.handlers]) h(e);
    await settle(30);
  }
}

// ---------------------------------------------------------------- menus

/** Entry `id` anywhere in `entries` (submenus searched depth first). */
export function findEntry(entries: Json[], id: string): Json | undefined {
  for (const e of entries) {
    if (e?.id === id) return e;
    if (Array.isArray(e?.items)) {
      const inner = findEntry(e.items, id);
      if (inner) return inner;
    }
  }
  return undefined;
}

export function entry(menu: RecordedMenu, id: string): Json {
  const found = findEntry(menu.items as Json[], id);
  if (!found) throw new Error(`menu has no entry ${id}`);
  return found;
}

/** Runs the action of entry `id` (searching submenus). */
export async function runEntry(menu: RecordedMenu, id: string): Promise<void> {
  const e = entry(menu, id);
  if (e.enabled === false) throw new Error(`menu entry ${id} is disabled`);
  await e.action();
  await settle();
}
