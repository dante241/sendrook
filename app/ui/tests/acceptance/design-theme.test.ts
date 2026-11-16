// No flash on start: the hidden window is shown once, only after theme,
// platform class and accent are on the root; theme colour transitions start
// after that; later theme changes never show the window again.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import SettingsScreen from '../../src/lib/components/settings/SettingsScreen.svelte';
import { baseRules, selectors } from './design-css';
import { appInfo, boot, byTestId, callCount, errorInfo, reveal, userSettings, type Json } from './harness';

const SHOW = 'plugin:window|show';

interface Snapshot {
  theme: string | undefined;
  classes: string[];
  accent: string;
  ready: boolean;
}

function snapshot(): Snapshot {
  const html = document.documentElement;
  return {
    theme: html.dataset.theme,
    classes: [...html.classList],
    accent: html.style.getPropertyValue('--color-accent').trim(),
    ready: html.hasAttribute('data-theme-ready'),
  };
}

const mac = appInfo({
  platform: 'macos',
  appearance: { accent: { r: 255, g: 45, b: 85, a: 1 }, focus_ring: { r: 10, g: 132, b: 255, a: 1 } },
});

async function bootRecordingShow(patch: Json = {}, darkScheme = false): Promise<Snapshot[]> {
  const seen: Snapshot[] = [];
  await boot(
    {
      settings: userSettings({ theme: 'Dark' }),
      info: mac,
      ...patch,
      handlers: { [SHOW]: () => (seen.push(snapshot()), null), ...(patch.handlers ?? {}) },
    },
    { darkScheme },
  );
  await waitFor(() => expect(seen.length).toBeGreaterThan(0));
  return seen;
}

// Runs before any boot that loads settings: the settings store lives for the whole file, and a failed
// load leaves it as it was, so these cases see what a fresh start with a failed load sees.
describe('first paint without settings', () => {
  it.each([
    ['settings_get', true],
    ['settings_get', false],
    ['app_info', true],
    ['app_info', false],
  ])('when %s fails to load, the theme follows the system (dark: %s) before the window is shown', async (command, dark) => {
    const fail = () => {
      throw errorInfo('engine.internal', {}, 'broken');
    };
    const [atShow] = await bootRecordingShow({ handlers: { [command]: fail } }, dark);
    expect(atShow.theme).toBe(dark ? 'dark' : 'light');
  });
});

describe('first paint', () => {
  it('shows the window exactly once', async () => {
    const seen = await bootRecordingShow();
    await new Promise((r) => setTimeout(r, 50));
    expect(seen).toHaveLength(1);
    expect(callCount(SHOW)).toBe(1);
  });

  it('theme, platform class and accent are applied before the window is shown', async () => {
    const [atShow] = await bootRecordingShow();
    expect(atShow.theme).toBe('dark');
    expect(atShow.classes).toContain('platform-macos');
    expect(atShow.accent).toBe('rgb(255 45 85 / 1)');
  });

  it('the theme-ready marker appears only after the window is shown', async () => {
    const [atShow] = await bootRecordingShow();
    expect(atShow.ready).toBe(false);
    await waitFor(() => expect(document.documentElement.hasAttribute('data-theme-ready')).toBe(true));
  });

  it('theme colour transitions apply only once ready, at the normal duration, never on all properties', () => {
    const rules = baseRules().filter((r) => !r.at.some((a) => /prefers-reduced-motion/.test(a)));
    const transitions = rules.flatMap((r) => r.decls.filter((d) => d.prop.startsWith('transition')).map((d) => ({ r, d })));
    expect(transitions.length).toBeGreaterThan(0);
    for (const { r, d } of transitions) {
      expect(selectors(r).every((s) => s.includes('[data-theme-ready]')), r.selector).toBe(true);
      expect(d.value, `${r.selector} ${d.prop}`).not.toMatch(/(^|,|\s)all(\s|,|$)/);
    }
    expect(transitions.some(({ d }) => d.value.includes('var(--duration-normal)'))).toBe(true);
  });

  it('switching Light to Dark in Settings changes the theme without showing the window again', async () => {
    await bootRecordingShow({ settings: userSettings({ theme: 'Light' }) });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
    await reveal('settings-language', SettingsScreen);
    const select = (await reveal('settings-theme')) as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'Dark' } });
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe('dark'));
    expect(callCount(SHOW)).toBe(1);
  });

  it('a settings load failure still shows the window once and reports the error', async () => {
    const seen = await bootRecordingShow({
      handlers: {
        settings_get: () => {
          throw errorInfo('engine.settings_parse', {}, 'broken');
        },
      },
    });
    await waitFor(() => expect(byTestId('toast').length).toBeGreaterThan(0));
    expect(seen).toHaveLength(1);
  });

  it('a failing show() leaves the app running without an error toast', async () => {
    await boot({
      info: mac,
      handlers: {
        [SHOW]: () => {
          throw errorInfo('engine.internal', {}, 'no window');
        },
      },
    });
    await waitFor(() => expect(callCount(SHOW)).toBe(1));
    await waitFor(() => expect(byTestId('app-chrome').length).toBe(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(byTestId('toast')).toEqual([]);
  });
});
