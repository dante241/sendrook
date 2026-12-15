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

/** Command ids listed by the open cheat sheet (a shared row stands for each of its commands). */
function listed(): string[] {
  return Array.from(cheatsheet()?.querySelectorAll<HTMLElement>('[data-shortcut-id]') ?? []).flatMap((el) =>
    (el.dataset.shortcutId ?? '').split(' '),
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

  it('is a modal dialog with the filter focused, grouped under Requests, Editing, Navigation and View', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(document.activeElement).toBe(filterInput()));
    expect(cheatsheet()!.getAttribute('role')).toBe('dialog');
    expect(cheatsheet()!.getAttribute('aria-modal')).toBe('true');
    expect(headings()).toEqual([
      t('shortcuts-group-requests'),
      t('shortcuts-group-editing'),
      t('shortcuts-group-navigation'),
      t('shortcuts-group-view'),
    ]);
    const group = (id: string) => cheatsheet()!.querySelector(`[data-shortcut-id="${id}"]`)!.closest('section')!.querySelector('h3')!.textContent;
    expect(group('send')).toBe(t('shortcuts-group-requests'));
    expect(group('focus-url')).toBe(t('shortcuts-group-editing'));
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

  it('tabs 1 to 9 on their default keys share one row; one changed tab splits them back', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    const tabs = Array.from(document.querySelectorAll<HTMLElement>('[data-shortcut-id^="tab-"]'));
    expect(tabs.map((el) => el.dataset.shortcutId)).toEqual(['tab-1 tab-2 tab-3 tab-4 tab-5 tab-6 tab-7 tab-8 tab-9']);
    expect(tabs[0].textContent).toContain(t('shortcuts-cmd-tabs'));
    expect(tabs[0].querySelector('[aria-keyshortcuts]')!.getAttribute('aria-keyshortcuts')!.split(' ')).toHaveLength(9);
    cleanup();

    render(CheatSheet, { props: { overrides: { 'tab-3': [MOD_SHIFT_P] }, onclose: () => {} } });
    await waitFor(() => expect(cheatsheet()).not.toBeNull());
    const split = Array.from(document.querySelectorAll<HTMLElement>('[data-shortcut-id^="tab-"]')).map((el) => el.dataset.shortcutId);
    expect(split).toEqual(['tab-1', 'tab-2', 'tab-3', 'tab-4', 'tab-5', 'tab-6', 'tab-7', 'tab-8', 'tab-9']);
  });

  it('ac23_f the groups sit in two columns, and "env" leaves only Switch Environment on Mod+E', async () => {
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(filterInput()).not.toBeNull());
    const cols = Array.from(cheatsheet()!.querySelectorAll('.cols > .col'));
    expect(cols).toHaveLength(2);
    const colHeadings = cols.map((c) => Array.from(c.querySelectorAll('h3')).map((h) => h.textContent));
    expect(colHeadings).toEqual([
      [t('shortcuts-group-requests'), t('shortcuts-group-editing')],
      [t('shortcuts-group-navigation'), t('shortcuts-group-view')],
    ]);
    await fireEvent.input(filterInput(), { target: { value: 'env' } });
    await waitFor(() => expect(listed()).toEqual(['env-switch']));
    const row = cheatsheet()!.querySelector('[data-shortcut-id="env-switch"]')!;
    expect(row.querySelector('dd')!.textContent).toBe(bindingLabel(effectiveBindings({}).get('env-switch')![0]));
  });

  it('ac23_f the filter ignores Vietnamese accents', async () => {
    setLang('vi');
    render(CheatSheet, { props: { onclose: () => {} } });
    await waitFor(() => expect(filterInput()).not.toBeNull());
    await fireEvent.input(filterInput(), { target: { value: 'GUI' } });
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
