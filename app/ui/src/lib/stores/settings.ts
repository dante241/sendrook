import { get, writable } from 'svelte/store';
import type { UserSettings_Serialize } from '../bindings';
import { negotiate, setLang } from '../i18n';
import { errorInfo, ipc } from '../ipc';
import { toasts } from './toasts';

export type UserSettings = UserSettings_Serialize;

/** User settings (`settings.json`); `null` until loaded. */
const store = writable<UserSettings | null>(null);
let systemLocale: string | null = null;
/** Saves in flight, chained so each one reads the settings the previous one wrote. */
let saving: Promise<void> = Promise.resolve();
let queued = 0;

function applyLanguage(s: UserSettings) {
  setLang(negotiate([s.language ?? systemLocale ?? 'en']));
}

export const settings = {
  subscribe: store.subscribe,
  /** Reads the settings and applies the language (`None` = the OS locale). */
  async load(osLocale: string | null): Promise<UserSettings> {
    systemLocale = osLocale;
    const s = await ipc.call('settings_get');
    store.set(s);
    applyLanguage(s);
    return s;
  },
  /**
   * Applies `change` to the shown settings at once, then saves it applied to the engine's latest copy,
   * so fields the engine changed meanwhile (`recent_workspaces`) are kept. Saves run one at a time;
   * a failed save is reported as a toast. No-op before `load`.
   */
  update(change: (s: UserSettings) => UserSettings): Promise<void> {
    const shown = get(store);
    if (!shown) return Promise.resolve();
    const next = change(shown);
    store.set(next);
    applyLanguage(next);
    const mine = ++queued;
    saving = saving.then(async () => {
      try {
        const saved = change(await ipc.call('settings_get'));
        await ipc.call('settings_set', { settings: saved });
        // A later change already updated the shown copy and refreshes it after its own save.
        if (mine === queued) store.set(saved);
      } catch (e) {
        toasts.error(errorInfo(e));
      }
    });
    return saving;
  },
  /** Replaces every field but `recent_workspaces`, which the engine keeps; prefer `update`. */
  set(next: UserSettings): Promise<void> {
    return settings.update(() => next);
  },
  /** Back to not loaded (what a fresh page load sees), so tests can boot without a previous boot's settings. */
  reset() {
    store.set(null);
  },
};
