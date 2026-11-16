import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShortcutBinding } from '../../bindings';
import { COMMAND_IDS, defineCommands, type CommandId } from '../../commands';
import { t, tCode } from '../../i18n';
import { ariaKeyshortcuts, bindShortcuts, effectiveBindings } from '../../shortcuts';
import ShortcutEditor from './ShortcutEditor.svelte';

type Overrides = Record<string, ShortcutBinding[]>;

function mockMac(mac: boolean) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(mac ? 'MacIntel' : 'Win32');
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(
    mac ? 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)' : 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
  );
}

function mount(overrides: Overrides = {}) {
  const onchange = vi.fn();
  const onclose = vi.fn();
  const view = render(ShortcutEditor, { props: { overrides, onchange, onclose } });
  return { view, onchange, onclose };
}

const editor = () => document.querySelector<HTMLElement>('[data-testid="shortcut-editor"]');
const rows = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="shortcut-row"][data-command="${id}"]`));
const row = (id: string) => rows(id)[0];
const inRow = (id: string, testid: string) => row(id).querySelector<HTMLElement>(`[data-testid="${testid}"]`)!;
const errorText = () => document.querySelector('[data-testid="shortcut-error"]')?.textContent?.trim() ?? '';

/** Starts recording on `id`'s row: focus + click, as a keyboard or pointer user would. */
async function record(id: CommandId) {
  const button = inRow(id, 'shortcut-record');
  button.focus();
  await fireEvent.click(button);
}

async function press(init: KeyboardEventInit) {
  await fireEvent.keyDown(document.activeElement ?? document.body, { bubbles: true, cancelable: true, ...init });
}

/** Display names a message may use for a command: its id or its translated label. */
const names = (id: string) => [id, t(`palette-cmd-${id}`), t(`shortcuts-${id}`)];

function expectedInvalid(id: string): string[] {
  return names(id).map((command) => tCode('settings.shortcut_invalid', { command }));
}

function expectedConflict(id: string, other: string): string[] {
  return names(id).flatMap((command) => names(other).map((o) => tCode('settings.shortcut_conflict', { command, other: o })));
}

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  mockMac(false);
  defineCommands({});
});

afterEach(() => {
  cleanup();
  document.body.innerHTML = '';
  vi.restoreAllMocks();
});

describe('ac03_a editor rows', () => {
  it('ac03_a_one_row_per_command_with_a_shortcut_showing_current_combo', async () => {
    mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    const effective = effectiveBindings({});
    const bound = COMMAND_IDS.filter((id) => (effective.get(id) ?? []).length > 0);
    expect(bound).toContain('palette');
    for (const id of bound) {
      expect(rows(id), id).toHaveLength(1);
      const shown = Array.from(row(id).querySelectorAll('[aria-keyshortcuts]')).map((el) => el.getAttribute('aria-keyshortcuts'));
      for (const binding of effective.get(id)!) expect(shown, id).toContain(ariaKeyshortcuts(binding));
    }
  });

  it('ac03_a_row_shows_override_not_default', async () => {
    mount({ palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }] });
    await waitFor(() => expect(editor()).not.toBeNull());
    const shown = Array.from(row('palette').querySelectorAll('[aria-keyshortcuts]')).map((el) => el.getAttribute('aria-keyshortcuts'));
    expect(shown).toEqual(['Control+Shift+P']);
  });
});

describe('ac03_b record', () => {
  it('ac03_b_mod_shift_p_saved_for_palette_then_dispatch_uses_it', async () => {
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    const next = onchange.mock.calls[0][0] as Overrides;
    expect(next).toEqual({ palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }] });
    expect(errorText()).toBe('');

    // Saved overrides drive dispatch: Mod+Shift+P opens the palette, Mod+K no longer does.
    cleanup();
    const run = vi.fn();
    defineCommands({ palette: { run } });
    const unbind = bindShortcuts(() => next);
    try {
      await fireEvent.keyDown(document.body, { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true });
      await flush();
      expect(run).not.toHaveBeenCalled();
      await fireEvent.keyDown(document.body, { key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true, bubbles: true });
      await flush();
      expect(run).toHaveBeenCalledTimes(1);
    } finally {
      unbind();
    }
  });

  it('ac03_b_record_keeps_other_overrides', async () => {
    const F6: ShortcutBinding = { key: 'F6', code: 'F6', mod_key: false, alt: false, shift: false };
    const { onchange } = mount({ 'toggle-sidebar': [F6] });
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    expect(onchange.mock.calls[0][0]).toEqual({
      'toggle-sidebar': [F6],
      palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }],
    });
  });
});

describe('ac03_c disable and reset', () => {
  it('ac03_c_disable_saves_empty_list', async () => {
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await fireEvent.click(inRow('palette', 'shortcut-disable'));
    expect(onchange).toHaveBeenCalledWith({ palette: [] });
  });

  it('ac03_c_reset_removes_the_entry', async () => {
    const F6: ShortcutBinding = { key: 'F6', code: 'F6', mod_key: false, alt: false, shift: false };
    const { onchange } = mount({ palette: [], 'toggle-sidebar': [F6] });
    await waitFor(() => expect(editor()).not.toBeNull());
    await fireEvent.click(inRow('palette', 'shortcut-reset'));
    expect(onchange).toHaveBeenCalledTimes(1);
    const next = onchange.mock.calls[0][0] as Overrides;
    expect('palette' in next).toBe(false);
    expect(next).toEqual({ 'toggle-sidebar': [F6] });
  });
});

describe('ac03_d conflict', () => {
  it('ac03_d_effective_combo_of_other_command_shows_conflict_and_does_not_save', async () => {
    const save = effectiveBindings({}).get('save')![0];
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({
      key: save.key,
      code: save.code ?? undefined,
      ctrlKey: save.mod_key,
      altKey: save.alt,
      shiftKey: save.shift,
    });
    await waitFor(() => expect(errorText()).not.toBe(''));
    expect(expectedConflict('palette', 'save')).toContain(errorText());
    expect(onchange).not.toHaveBeenCalled();
  });
});

describe('ac03_e invalid', () => {
  it('ac03_e_modifier_only_is_invalid', async () => {
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({ key: 'Shift', code: 'ShiftLeft', shiftKey: true });
    await fireEvent.keyUp(document.activeElement ?? document.body, { key: 'Shift', code: 'ShiftLeft', bubbles: true });
    await waitFor(() => expect(errorText()).not.toBe(''));
    expect(expectedInvalid('palette')).toContain(errorText());
    expect(onchange).not.toHaveBeenCalled();
  });

  it('ac03_e_releasing_a_lone_modifier_ends_recording_with_the_invalid_error', async () => {
    // The keyup path is what refuses a modifier-only combo: recording stops, nothing is saved.
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    expect(inRow('palette', 'shortcut-record').getAttribute('aria-pressed')).toBe('true');
    await press({ key: 'Control', code: 'ControlLeft', ctrlKey: true });
    await fireEvent.keyUp(document.activeElement ?? document.body, { key: 'Control', code: 'ControlLeft', bubbles: true });
    await waitFor(() => expect(inRow('palette', 'shortcut-record').getAttribute('aria-pressed')).toBe('false'));
    expect(expectedInvalid('palette')).toContain(errorText());
    expect(onchange).not.toHaveBeenCalled();
  });

  it('ac03_b_a_real_key_sequence_mod_then_shift_then_p_saves_and_ends_without_error', async () => {
    // Real keyboards send the modifiers' own keydowns first; the combo must still land and leave no error.
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({ key: 'Control', code: 'ControlLeft', ctrlKey: true });
    await press({ key: 'Shift', code: 'ShiftLeft', ctrlKey: true, shiftKey: true });
    expect(onchange).not.toHaveBeenCalled();
    await press({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    expect(onchange.mock.calls[0][0]).toEqual({ palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }] });
    expect(errorText()).toBe('');
  });

  it('ac03_e_a_modifier_keydown_mid_combo_shows_no_error_and_clears_an_old_one', async () => {
    const { onchange } = mount();
    await waitFor(() => expect(editor()).not.toBeNull());
    await record('palette');
    await press({ key: 'a', code: 'KeyA' });
    await waitFor(() => expect(expectedInvalid('palette')).toContain(errorText()));

    await record('palette');
    await press({ key: 'Control', code: 'ControlLeft', ctrlKey: true });
    await flush();
    expect(errorText()).toBe('');
    await press({ key: 'Shift', code: 'ShiftLeft', ctrlKey: true, shiftKey: true });
    await flush();
    expect(errorText()).toBe('');
    expect(inRow('palette', 'shortcut-record').getAttribute('aria-pressed')).toBe('true');
    expect(onchange).not.toHaveBeenCalled();
  });

  const cases: [string, KeyboardEventInit][] = [
    ['printable_without_mod', { key: 'a', code: 'KeyA' }],
    ['escape', { key: 'Escape', code: 'Escape' }],
    ['tab', { key: 'Tab', code: 'Tab' }],
  ];
  for (const [name, init] of cases) {
    it(`ac03_e_${name}_is_invalid_and_not_saved`, async () => {
      const { onchange } = mount();
      await waitFor(() => expect(editor()).not.toBeNull());
      await record('palette');
      await press(init);
      await waitFor(() => expect(errorText()).not.toBe(''));
      expect(expectedInvalid('palette')).toContain(errorText());
      expect(onchange).not.toHaveBeenCalled();
    });
  }
});

describe('ac03_f aria-keyshortcuts in the editor', () => {
  it('ac03_f_control_elsewhere', async () => {
    mount({ palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }] });
    await waitFor(() => expect(editor()).not.toBeNull());
    expect(row('palette').querySelector('[aria-keyshortcuts="Control+Shift+P"]')).not.toBeNull();
  });

  it('ac03_f_meta_on_macos', async () => {
    mockMac(true);
    mount({ palette: [{ key: 'p', code: 'KeyP', mod_key: true, alt: false, shift: true }] });
    await waitFor(() => expect(editor()).not.toBeNull());
    expect(row('palette').querySelector('[aria-keyshortcuts="Meta+Shift+P"]')).not.toBeNull();
  });
});
