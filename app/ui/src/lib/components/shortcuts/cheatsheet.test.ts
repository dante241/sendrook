import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ShortcutBinding } from '../../bindings';
import { COMMAND_IDS } from '../../commands';
import { setLang, t } from '../../i18n';
import { bindingLabel, effectiveBindings } from '../../shortcuts';
import CheatSheet from './CheatSheet.svelte';

const MOD_SHIFT_P: ShortcutBinding = { key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true };

function cheatsheet(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-testid="cheatsheet"]');
}

/** Command ids listed by the open cheat sheet. */
function listed(): string[] {
  return Array.from(cheatsheet()?.querySelectorAll<HTMLElement>('[data-shortcut-id]') ?? []).map(
    (el) => el.dataset.shortcutId ?? '',
  );
}

function bound(overrides: Record<string, ShortcutBinding[]>): string[] {
  const effective = effectiveBindings(overrides);
  return COMMAND_IDS.filter((id) => (effective.get(id) ?? []).length > 0);
}

const filterInput = () => document.querySelector<HTMLInputElement>('[data-testid="cheatsheet-filter"]')!;

/** Group headings shown, in order. */
const headings = () => Array.from(cheatsheet()?.querySelectorAll('h3') ?? []).map((h) => h.textContent);

afterEach(() => {
  cleanup();
  clearMocks();
  setLang('en');
});

describe('cheat sheet', () => {
  it('lists every command with a default shortcut', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    expect([...listed()].sort()).toEqual(bound({}).sort());
    expect(listed()).toContain('palette');
  });

  it('reads the effective bindings: overridden keys shown, disabled commands left out', async () => {
    const overrides = { palette: [MOD_SHIFT_P], save: [] };
    render(CheatSheet, { props: { overrides, onclose: () => {} } });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    expect([...listed()].sort()).toEqual(bound(overrides).sort());
    expect(listed()).not.toContain('save');
    const palette = cheatsheet()!.querySelector('[data-shortcut-id="palette"]')!;
    expect(Array.from(palette.querySelectorAll('[aria-keyshortcuts]')).map((k) => k.getAttribute('aria-keyshortcuts'))).toEqual([
      'Control+Shift+P',
    ]);
    expect(palette.querySelector('.kbd')?.textContent).toBe(bindingLabel(MOD_SHIFT_P));
  });

  it('is a modal dialog with the filter focused, grouped under Requests, Navigation and View', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(document.activeElement).toBe(filterInput()));
    expect(cheatsheet()!.getAttribute('role')).toBe('dialog');
    expect(cheatsheet()!.getAttribute('aria-modal')).toBe('true');
    expect(headings()).toEqual([t('shortcuts-group-requests'), t('shortcuts-group-navigation'), t('shortcuts-group-view')]);
    const group = (id: string) => cheatsheet()!.querySelector(`[data-shortcut-id="${id}"]`)!.closest('section')!.querySelector('h3')!.textContent;
    expect(group('send')).toBe(t('shortcuts-group-requests'));
    expect(group('env-switch')).toBe(t('shortcuts-group-navigation'));
    expect(group('toggle-sidebar')).toBe(t('shortcuts-group-view'));
  });

  it('ac23_f the filter narrows the rows by name, accents and case aside, and drops empty groups', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(filterInput()).not.toBeNull());
    await fireEvent.input(filterInput(), { target: { value: 'ENV' } });
    await waitFor(() => expect(listed()).toEqual(bound({}).filter((id) => t(`palette-cmd-${id}`).toLowerCase().includes('env'))));
    expect(listed()).toContain('env-switch');
    expect(listed()).not.toContain('send');
    expect(headings()).not.toContain(t('shortcuts-group-requests'));

    await fireEvent.input(filterInput(), { target: { value: 'zzzz' } });
    await waitFor(() => expect(listed()).toEqual([]));
    expect(cheatsheet()!.querySelector('.empty')?.textContent).toContain(t('shortcuts-no-match'));
  });

  it('ac23_f the filter ignores Vietnamese accents', async () => {
    setLang('vi');
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(filterInput()).not.toBeNull());
    await fireEvent.input(filterInput(), { target: { value: 'gui request' } });
    await waitFor(() => expect(listed()).toEqual(['send']));
  });

  it('ac23_f customize opens the Settings window on its Shortcuts section once and closes the sheet', async () => {
    const calls: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const onclose = vi.fn();
    render(CheatSheet, { props: { onclose } });
    const link = await waitFor(() => document.querySelector<HTMLButtonElement>('[data-testid="cheatsheet-customize"]')!);
    expect(link.textContent).toBe(t('shortcuts-customize'));
    await fireEvent.click(link);
    await waitFor(() => expect(calls).toEqual([['window_open_settings', { section: 'shortcuts' }]]));
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('Escape closes it', async () => {
    const onclose = vi.fn();
    render(CheatSheet, { props: { onclose } });
    await waitFor(() => expect(document.activeElement).toBe(filterInput()));
    await fireEvent.keyDown(filterInput(), { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
  });
});
