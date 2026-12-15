import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppInfo_Serialize, UserSettings_Serialize } from '../../bindings';
import { lang } from '../../i18n';
import { settings } from '../../stores/settings';
import { calls, mockCommands } from '../../../test/ipc-mock';
import SettingsScreen from './SettingsScreen.svelte';

const CA_PATH = '/certs/test-ca.pem';
const DATA_DIR = '/Users/me/Library/Application Support/sendrook';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: dialog.open }));

const TESTIDS = [
  'settings-proxy',
  'settings-timeout',
  'settings-ca',
  'settings-client-cert',
  'settings-display-limit',
  'settings-theme',
  'settings-color-theme',
  'settings-color-theme-manage',
  'settings-font',
  'settings-font-size',
  'settings-zoom',
  'settings-language',
  'settings-allow-outside',
  'settings-data-dir',
  'settings-data-dir-reveal',
];

function initial(language: string | null): UserSettings_Serialize {
  return {
    language,
    theme: 'Light',
    editor_font: null,
    editor_font_size: 12,
    ui_zoom_pct: 100,
    layout: { orientation: 'Horizontal', sidebar_visible: true, sidebar_px: 260, split_ratio: null },
    defaults: { timeout_ms: 30000 },
    ca_cert_path: null,
    display_limit_bytes: 2 * 1024 * 1024,
    allow_outside_workspace: false,
    recent_workspaces: ['/ws/one'],
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  } as UserSettings_Serialize;
}

const info: AppInfo_Serialize = {
  version: '0.1.0',
  system_locale: null,
  settings_path: `${DATA_DIR}/settings.json`,
  data_dir: DATA_DIR,
  startup_ms: 400,
  settings_error: null,
  data_dir_warnings: [],
  history_error: null,
  platform: 'macos',
  appearance: null,
  color_theme: {
    info: { id: 'builtin:sendrook-default', name: 'Sendrook Default', author: null, source: { type: 'builtin' }, light: true, dark: true, swatch: { side: '#e6e6ea', main: '#ffffff' } },
    def: { schema: 'sendrook.theme/1', name: 'Sendrook Default', light: { colors: {} }, dark: { colors: {} } },
    forced: null,
  },
};

async function open(language: string | null) {
  let current = initial(language);
  let revision = 0;
  mockCommands({
    settings_get: () => ({ settings: current, revision }),
    settings_set: (a) => {
      current = a.settings;
      revision += 1;
      return { settings: current, revision };
    },
    app_info: () => info,
    app_reveal_data_dir: () => null,
    window_has_main: () => true,
    theme_list: () => ({ themes: [info.color_theme.info], active: info.color_theme, warnings: [] }),
  });
  await settings.load(null);
  return render(SettingsScreen, {});
}

/**
 * Finds `[data-testid=id]`; when the screen groups its sections behind tabs or disclosures, clicks each
 * `[role=tab]` / `[aria-controls]` / `[aria-expanded=false]` in turn until it appears.
 */
async function reveal(id: string): Promise<HTMLElement> {
  const selector = `[data-testid="${id}"]`;
  const find = () => document.querySelector<HTMLElement>(selector);
  try {
    return await waitFor(() => find() ?? Promise.reject(new Error(`no ${id}`)), { timeout: 1000 });
  } catch {
    const toggles = [...document.querySelectorAll<HTMLElement>('[role="tab"], [aria-controls], [aria-expanded="false"]')].filter(
      (el) => !el.hasAttribute('data-testid'),
    );
    for (const toggle of toggles) {
      if (!toggle.isConnected) continue;
      await fireEvent.click(toggle);
      try {
        return await waitFor(() => find() ?? Promise.reject(new Error(`no ${id}`)), { timeout: 300 });
      } catch {
        // not behind this one
      }
    }
    throw new Error(`${id} is not shown by the settings screen`);
  }
}

type Control = HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;

/** The form control carrying the testid, or the first one inside it. */
function control(el: HTMLElement): Control | null {
  if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement) return el;
  return el.querySelector<Control>('input:not([type="radio"]), select, textarea');
}

async function setValue(el: HTMLElement, value: string) {
  const radio = el.querySelector<HTMLInputElement>(`input[type="radio"][value="${value}"]`);
  if (radio) {
    await fireEvent.click(radio);
    return;
  }
  const c = control(el);
  expect(c).not.toBeNull();
  await fireEvent.input(c!, { target: { value } });
  await fireEvent.change(c!, { target: { value } });
  await fireEvent.blur(c!);
}

/** Choices a select or radio group offers. */
function choices(el: HTMLElement): string[] {
  const c = control(el);
  if (c instanceof HTMLSelectElement) return [...c.options].map((o) => o.value);
  return [...el.querySelectorAll<HTMLInputElement>('input[type="radio"]')].map((r) => r.value);
}

/** Settings sent by the latest `settings_set`. */
function lastSaved(): UserSettings_Serialize {
  const all = calls('settings_set') as { settings: UserSettings_Serialize }[];
  expect(all.length).toBeGreaterThan(0);
  return all.at(-1)!.settings;
}

/** Picks the choice of a select/radio group that saves a settings value satisfying `ok`. */
async function choose(el: HTMLElement, ok: (s: UserSettings_Serialize) => boolean) {
  for (const value of choices(el)) {
    await setValue(el, value);
    try {
      await waitFor(
        () => {
          const all = calls('settings_set') as { settings: UserSettings_Serialize }[];
          expect(all.length > 0 && ok(all.at(-1)!.settings)).toBe(true);
        },
        { timeout: 300 },
      );
      return;
    } catch {
      // another choice
    }
  }
  throw new Error('no choice saves the expected setting');
}

/**
 * Enters `counts[k]` into a numeric field that shows its stored value in units of `base^k` (k and base
 * detected from the loaded value `stored`) and returns the stored values that entry may mean.
 */
async function enterScaled(el: HTMLElement, stored: number, counts: number[], bases: number[]): Promise<number[]> {
  const c = control(el);
  expect(c).not.toBeNull();
  const shown = parseFloat(c!.value);
  expect(shown).toBeGreaterThan(0);
  for (const [k, count] of counts.entries()) {
    if (bases.some((base) => Math.abs(stored / base ** k - shown) <= shown * 0.05)) {
      await setValue(el, String(count));
      return [...new Set(bases.map((base) => count * base ** k))];
    }
  }
  throw new Error(`${stored} shown as ${shown} in no known unit`);
}

/** What an element shows: its text or, for a form control, its value. */
function shownText(el: HTMLElement): string {
  const c = control(el);
  return `${el.textContent ?? ''} ${c?.value ?? ''}`;
}

beforeEach(() => {
  dialog.open.mockReset();
  dialog.open.mockResolvedValue(CA_PATH);
});

afterEach(() => cleanup());

describe('settings screen', () => {
  it('shows every setting the screen offers', async () => {
    await open('en');
    for (const id of TESTIDS) expect(await reveal(id)).toBeTruthy();
  });

  it('saves each changed setting through settings_set', async () => {
    await open('vi');

    await setValue(await reveal('settings-proxy'), 'http://127.0.0.1:18080');
    const timeouts = await enterScaled(await reveal('settings-timeout'), 30000, [45000, 45], [1000]);

    const ca = await reveal('settings-ca');
    const caInput = control(ca);
    if (caInput instanceof HTMLInputElement && caInput.type !== 'file' && !caInput.readOnly && !caInput.disabled) {
      await setValue(ca, CA_PATH);
    } else {
      await fireEvent.click(ca instanceof HTMLButtonElement ? ca : (ca.querySelector('button') ?? ca));
    }

    const limits = await enterScaled(
      await reveal('settings-display-limit'),
      2 * 1024 * 1024,
      [4 * 1024 * 1024, 4 * 1024, 4],
      [1000, 1024],
    );
    await choose(await reveal('settings-theme'), (s) => s.theme === 'Dark');
    const font = await reveal('settings-font');
    const fontControl = control(font);
    const fontChoices = choices(font).filter((v) => v !== '' && v !== fontControl?.value);
    const chosenFont = fontChoices[0] ?? 'JetBrains Mono';
    await setValue(font, chosenFont);
    await setValue(await reveal('settings-font-size'), '14');
    await setValue(await reveal('settings-language'), 'en');

    await waitFor(() => {
      const saved = lastSaved();
      expect(saved).toMatchObject({
        defaults: { proxy: 'http://127.0.0.1:18080' },
        ca_cert_path: CA_PATH,
        theme: 'Dark',
        editor_font: chosenFont,
        editor_font_size: 14,
        language: 'en',
        recent_workspaces: ['/ws/one'],
      });
      expect(timeouts).toContain(saved.defaults.timeout_ms);
      expect(limits).toContain(saved.display_limit_bytes);
    });
  });

  it('switching the language to English re-renders the screen in place', async () => {
    const { container } = await open('vi');
    const language = await reveal('settings-language');
    await waitFor(() => expect(container.textContent?.trim()).toBeTruthy());
    const before = container.textContent;

    await setValue(language, 'en');

    await waitFor(() => expect(get(lang)).toBe('en'));
    await waitFor(() => expect(container.textContent).not.toBe(before));
    expect(language.isConnected).toBe(true);
    expect(calls('settings_set')).toContainEqual(expect.objectContaining({ settings: expect.objectContaining({ language: 'en' }) }));
  });

  it('shows the data directory read-only and opens it on request', async () => {
    await open('en');
    const dir = await reveal('settings-data-dir');
    await waitFor(() => expect(shownText(dir)).toContain(DATA_DIR));
    const c = control(dir);
    if (c) expect(('readOnly' in c && c.readOnly) || c.disabled).toBe(true);
    else expect(dir.closest('[contenteditable="true"]')).toBeNull();

    expect(calls('app_reveal_data_dir')).toEqual([]);
    await fireEvent.click(await reveal('settings-data-dir-reveal'));
    await waitFor(() => expect(calls('app_reveal_data_dir').length).toBeGreaterThan(0));
  });
});
