import { get, writable } from 'svelte/store';
import type { UserSettings_Serialize } from '../bindings';
import { negotiate, setLang } from '../i18n';
import { errorInfo, ipc } from '../ipc';
import { toasts } from './toasts';

export type UserSettings = UserSettings_Serialize;

/** User settings (`settings.json`); `null` until loaded. */
const store = writable<UserSettings | null>(null);
let systemLocale: string | null = null;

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
  /** Applies `next` at once and saves it; a failed save is reported as a toast. */
  async set(next: UserSettings): Promise<void> {
    store.set(next);
    applyLanguage(next);
    try {
      await ipc.call('settings_set', { settings: next });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  },
  /** `set` with a change of the current value; no-op before `load`. */
  async update(change: (s: UserSettings) => UserSettings): Promise<void> {
    const s = get(store);
    if (s) await settings.set(change(s));
  },
};
