import { get, writable, type Readable } from 'svelte/store';
import type { CookieRow, CookieSnapshot, CookiesChanged } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

// The cookie jar of the open workspace (`cookie_list`). Writes are compare-and-swap: each sends the
// revision of the snapshot shown; a `cookies.stale_revision` answer shows an error card and the jar is reloaded,
// never retried over someone else's change.

/** While subscribed, follows `cookies://changed` (a send stored cookies, another window edited). */
const store = writable<CookieSnapshot | null>(null, () => {
  const unlisten = listenWindow<CookiesChanged>('cookies://changed', changed);
  return () => void unlisten.then((stop) => stop());
});

function changed(e: CookiesChanged) {
  const snap = get(store);
  if (!snap || e.revision > snap.revision) void load();
}

async function load(): Promise<void> {
  try {
    store.set(await ipc.call('cookie_list'));
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

/** Runs one command answering a snapshot; failures become an error card, a stale revision a reload too. */
async function apply(run: () => Promise<CookieSnapshot>): Promise<void> {
  try {
    store.set(await run());
  } catch (e) {
    const info = errorInfo(e);
    notify.error(info);
    if (info.code === 'cookies.stale_revision') await load();
  }
}

const revision = () => get(store)?.revision ?? 0;

/** Adds the cookies of a JSON file and reloads the jar; how many the file held, `null` after an error card. */
async function importFile(path: string): Promise<number | null> {
  try {
    const count = await ipc.call('cookies_import', { path });
    await load();
    return count;
  } catch (e) {
    notify.error(errorInfo(e));
    return null;
  }
}

/** Writes the jar to a JSON file; `false` after an error card. */
async function exportFile(path: string): Promise<boolean> {
  try {
    await ipc.call('cookies_export', { path });
    return true;
  } catch (e) {
    notify.error(errorInfo(e));
    return false;
  }
}

export const cookies: {
  snapshot: Readable<CookieSnapshot | null>;
  load(): Promise<void>;
  set(row: CookieRow): Promise<void>;
  remove(domain: string, path: string, name: string): Promise<void>;
  clear(domain: string | null): Promise<void>;
  importFile(path: string): Promise<number | null>;
  exportFile(path: string): Promise<boolean>;
} = {
  snapshot: { subscribe: store.subscribe },
  load,
  set: (row) => apply(() => ipc.call('cookie_set', { row, expectedRevision: revision() })),
  remove: (domain, path, name) =>
    apply(() => ipc.call('cookie_delete', { domain, path, name, expectedRevision: revision() })),
  clear: (domain) => apply(() => ipc.call('cookie_clear', { domain, expectedRevision: revision() })),
  importFile,
  exportFile,
};
