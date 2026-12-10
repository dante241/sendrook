import { get, writable } from 'svelte/store';
import type { SettingsSnapshot_Serialize, UserSettings_Serialize } from '../bindings';
import { negotiate, setLang } from '../i18n';
import { errorInfo, IpcError, ipc, type Unlisten } from '../ipc';
import { notify } from './notify';

export type UserSettings = UserSettings_Serialize;
export type SettingsSnapshot = SettingsSnapshot_Serialize;

/** Times a save rejected as `settings.stale_revision` is rebased onto the latest snapshot and sent again. */
const REBASES = 3;

/** User settings as shown (`settings.json`, plus a change being saved); `null` until loaded. */
const store = writable<UserSettings | null>(null);
/** The engine's latest snapshot this window knows of. */
let current: SettingsSnapshot | null = null;
let systemLocale: string | null = null;
let unlisten: Unlisten | null = null;
/** Saves in flight, chained so each one rebases onto the snapshot the previous one produced. */
let saving: Promise<void> = Promise.resolve();
let queued = 0;

function applyLanguage(s: UserSettings) {
  setLang(negotiate([s.language ?? systemLocale ?? 'en']));
}

function show(s: UserSettings) {
  store.set(s);
  applyLanguage(s);
}

/** Takes `next` unless it is older than the snapshot already known. */
function adopt(next: SettingsSnapshot, shown = true) {
  if (current && next.revision < current.revision) return;
  current = next;
  if (shown) show(next.settings);
}

const isStale = (e: unknown) => e instanceof IpcError && e.code === 'settings.stale_revision';

/** Saves `change` applied to the latest snapshot; a stale revision is rebased and retried up to `REBASES` times. */
async function save(change: (s: UserSettings) => UserSettings): Promise<SettingsSnapshot> {
  let base = current ?? (await ipc.call('settings_get'));
  for (let attempt = 0; ; attempt++) {
    try {
      return await ipc.call('settings_set', { settings: change(base.settings), expectedRevision: base.revision });
    } catch (e) {
      if (!isStale(e) || attempt >= REBASES) throw e;
      base = await ipc.call('settings_get');
      adopt(base, false);
    }
  }
}

export const settings = {
  subscribe: store.subscribe,
  /** Reads the settings, applies the language (`None` = the OS locale) and follows `settings://changed`. */
  async load(osLocale: string | null): Promise<UserSettings> {
    systemLocale = osLocale;
    current = null;
    const snapshot = await ipc.call('settings_get');
    adopt(snapshot);
    unlisten?.();
    unlisten = await ipc.listen<SettingsSnapshot>('settings://changed', (next) => adopt(next));
    return snapshot.settings;
  },
  /** The latest settings snapshot (settings + revision) this window knows of; `null` before `load`. */
  snapshot(): SettingsSnapshot | null {
    return current;
  },
  /**
   * Applies `change` to the shown settings at once, then saves it applied to the engine's latest snapshot
   * (compare-and-set on its revision), so changes other windows made meanwhile are kept. Saves run one at
   * a time; a failed save is reported as an error card and the shown settings go back to the saved ones.
   * No-op before `load`.
   */
  update(change: (s: UserSettings) => UserSettings): Promise<void> {
    const shown = get(store);
    if (!shown) return Promise.resolve();
    show(change(shown));
    const mine = ++queued;
    saving = saving.then(async () => {
      try {
        const saved = await save(change);
        adopt(saved, false);
      } catch (e) {
        notify.error(errorInfo(e));
      }
      // A later change already updated the shown copy and refreshes it after its own save.
      if (mine === queued && current) show(current.settings);
    });
    return saving;
  },
  /** Back to not loaded (what a fresh page load sees), so tests can boot without a previous boot's settings. */
  reset() {
    unlisten?.();
    unlisten = null;
    current = null;
    store.set(null);
  },
};
