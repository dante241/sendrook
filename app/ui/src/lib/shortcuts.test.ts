import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShortcutBinding } from './bindings';
import Modal from './components/common/Modal.svelte';
import { COMMAND_IDS, defineCommands, type CommandId } from './commands';
import { t } from './i18n';
import { ariaKeyshortcuts, bindShortcuts, effectiveBindings, validateBinding } from './shortcuts';

type Overrides = Record<string, ShortcutBinding[]>;

const b = (key: string, extra: Partial<ShortcutBinding> = {}): ShortcutBinding => ({
  key,
  code: null,
  mod_key: false,
  alt: false,
  shift: false,
  ...extra,
});

const MOD_SHIFT_P = b('p', { code: 'KeyP', mod_key: true, shift: true });
const F6 = b('F6', { code: 'F6' });

function mockMac(mac: boolean) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(mac ? 'MacIntel' : 'Win32');
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(
    mac ? 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)' : 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
  );
}

/** Keydown as the browser sends it; `mod` = Ctrl off macOS (tests run as non-mac unless mocked). */
function press(target: Element | Document | Window, init: KeyboardEventInit & { mod?: boolean }) {
  const { mod, ...rest } = init;
  fireEvent.keyDown(target, { bubbles: true, cancelable: true, ...(mod ? { ctrlKey: true } : {}), ...rest });
}

const ctrlK = { key: 'k', code: 'KeyK', mod: true };
const ctrlShiftP = { key: 'P', code: 'KeyP', mod: true, shiftKey: true };

/** Command spies wired through the catalog. */
function spies(ids: CommandId[]) {
  const map = Object.fromEntries(ids.map((id) => [id, vi.fn()])) as Record<CommandId, ReturnType<typeof vi.fn>>;
  defineCommands(Object.fromEntries(ids.map((id) => [id, { run: map[id] }])));
  return map;
}

/** Lets `executeCommand` (async) reach the handler. */
const flush = () => new Promise((r) => setTimeout(r, 0));

let unbind: (() => void) | null = null;
function bind(get: () => Overrides) {
  unbind = bindShortcuts(get);
}

beforeEach(() => {
  mockMac(false);
  defineCommands({});
});

afterEach(() => {
  unbind?.();
  unbind = null;
  cleanup();
  document.body.innerHTML = '';
  vi.restoreAllMocks();
});

describe('ac03 effective bindings = defaults ∪ overrides', () => {
  it('ac01_a_palette_default_is_mod_k', () => {
    const palette = effectiveBindings({}).get('palette') ?? [];
    expect(palette.some((x) => x.key.toLowerCase() === 'k' && x.mod_key && !x.alt && !x.shift)).toBe(true);
  });

  it('ac03_b_override_replaces_default', () => {
    expect(effectiveBindings({ palette: [MOD_SHIFT_P] }).get('palette')).toEqual([MOD_SHIFT_P]);
  });

  it('ac03_c_empty_override_disables_and_absent_entry_restores', () => {
    expect(effectiveBindings({ palette: [] }).get('palette') ?? []).toEqual([]);
    expect((effectiveBindings({}).get('palette') ?? []).length).toBeGreaterThan(0);
  });

  it('ac03_unknown_override_id_never_becomes_a_command', () => {
    const map = effectiveBindings({ 'not-a-command': [F6] });
    for (const key of map.keys()) expect(COMMAND_IDS).toContain(key);
    expect(map.has('not-a-command' as CommandId)).toBe(false);
  });
});

describe('ac03_d conflict', () => {
  it('ac03_d_combo_of_other_command_is_conflict', () => {
    const save = effectiveBindings({}).get('save')![0];
    const err = validateBinding('palette', save, {});
    expect(err?.code).toBe('settings.shortcut_conflict');
    expect(Object.keys(err!.args)).toEqual(expect.arrayContaining(['command', 'other']));
    expect(['save', t('palette-cmd-save'), t('shortcuts-save')]).toContain(err!.args.other);
    expect(['palette', t('palette-cmd-palette'), t('shortcuts-palette')]).toContain(err!.args.command);
  });

  it('ac03_d_conflict_uses_effective_not_default_bindings', () => {
    const save = effectiveBindings({}).get('save')![0];
    // save is disabled → its default combo is free.
    expect(validateBinding('palette', save, { save: [] })).toBeNull();
    // An override takes a combo: it now conflicts.
    const err = validateBinding('palette', F6, { 'toggle-sidebar': [F6] });
    expect(err?.code).toBe('settings.shortcut_conflict');
  });

  it('ac03_d_free_valid_combo_is_accepted', () => {
    expect(validateBinding('palette', MOD_SHIFT_P, {})).toBeNull();
  });
});

describe('ac03_e invalid combos', () => {
  const cases: [string, ShortcutBinding][] = [
    ['modifier only (Shift)', b('Shift', { code: 'ShiftLeft', shift: true })],
    ['modifier only (Control)', b('Control', { code: 'ControlLeft', mod_key: true })],
    ['modifier only (Meta)', b('Meta', { code: 'MetaLeft', mod_key: true })],
    ['modifier only (Alt)', b('Alt', { code: 'AltLeft', alt: true })],
    ['printable without Mod/Alt', b('a', { code: 'KeyA' })],
    ['printable with only Shift', b('A', { code: 'KeyA', shift: true })],
    ['Escape', b('Escape', { code: 'Escape' })],
    ['Tab', b('Tab', { code: 'Tab' })],
  ];
  for (const [name, binding] of cases) {
    it(`ac03_e_${name.replace(/\W+/g, '_')}_is_invalid`, () => {
      const err = validateBinding('palette', binding, {});
      expect(err?.code).toBe('settings.shortcut_invalid');
      expect(['palette', t('palette-cmd-palette'), t('shortcuts-palette')]).toContain(err!.args.command);
    });
  }

  it('ac03_e_printable_with_alt_or_non_printable_plain_is_valid', () => {
    expect(validateBinding('palette', b('p', { code: 'KeyP', alt: true }), {})).toBeNull();
    expect(validateBinding('palette', F6, {})).toBeNull();
  });
});

describe('ac03_f aria-keyshortcuts', () => {
  it('ac03_f_mac_uses_meta', () => {
    mockMac(true);
    expect(ariaKeyshortcuts(MOD_SHIFT_P)).toBe('Meta+Shift+P');
  });

  it('ac03_f_elsewhere_uses_control', () => {
    mockMac(false);
    expect(ariaKeyshortcuts(MOD_SHIFT_P)).toBe('Control+Shift+P');
  });
});

describe('ac01_a / ac03_b dispatch through executeCommand', () => {
  it('ac01_a_mod_k_runs_palette_without_modal', async () => {
    const run = spies(['palette']);
    bind(() => ({}));
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).toHaveBeenCalledTimes(1);
  });

  it('ac01_a_mod_is_cmd_on_macos', async () => {
    mockMac(true);
    const run = spies(['palette']);
    bind(() => ({}));
    press(document.body, { key: 'k', code: 'KeyK', ctrlKey: true });
    await flush();
    expect(run.palette).not.toHaveBeenCalled();
    press(document.body, { key: 'k', code: 'KeyK', metaKey: true });
    await flush();
    expect(run.palette).toHaveBeenCalledTimes(1);
  });

  it('ac01_a_open_modal_owns_the_keyboard', async () => {
    const run = spies(['palette']);
    bind(() => ({}));
    // The modal every dialog uses.
    render(Modal, {
      props: { title: 'Dialog', onclose: () => {}, children: createRawSnippet(() => ({ render: () => '<p></p>' })) },
    });
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).not.toHaveBeenCalled();
  });

  it('ac03_b_override_takes_effect_immediately', async () => {
    const run = spies(['palette']);
    let overrides: Overrides = {};
    bind(() => overrides);
    overrides = { palette: [MOD_SHIFT_P] };
    press(document.body, ctrlShiftP);
    await flush();
    expect(run.palette).toHaveBeenCalledTimes(1);
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).toHaveBeenCalledTimes(1);
  });

  it('ac03_c_disabled_default_does_not_fire_and_reset_restores', async () => {
    const run = spies(['palette']);
    let overrides: Overrides = { palette: [] };
    bind(() => overrides);
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).not.toHaveBeenCalled();
    overrides = {};
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).toHaveBeenCalledTimes(1);
  });

  it('ac03_dispatch_skips_disabled_commands', async () => {
    const run = vi.fn();
    defineCommands({ palette: { run, available: () => ({ enabled: false }) } });
    bind(() => ({}));
    press(document.body, ctrlK);
    await flush();
    expect(run).not.toHaveBeenCalled();
  });

  it('ac03_unbind_stops_dispatch', async () => {
    const run = spies(['palette']);
    bind(() => ({}));
    unbind!();
    unbind = null;
    press(document.body, ctrlK);
    await flush();
    expect(run.palette).not.toHaveBeenCalled();
  });
});

describe('ac03_h IME and text fields', () => {
  it('ac03_h_composing_runs_nothing', async () => {
    const run = spies(['palette', 'toggle-sidebar']);
    bind(() => ({ 'toggle-sidebar': [F6] }));
    press(document.body, { ...ctrlK, isComposing: true });
    press(document.body, { key: 'F6', code: 'F6', isComposing: true });
    await flush();
    expect(run.palette).not.toHaveBeenCalled();
    expect(run['toggle-sidebar']).not.toHaveBeenCalled();
  });

  for (const kind of ['input', 'contenteditable'] as const) {
    it(`ac03_h_in_${kind}_only_mod_combos_fire`, async () => {
      const run = spies(['palette', 'toggle-sidebar']);
      bind(() => ({ 'toggle-sidebar': [F6] }));
      const field = document.createElement(kind === 'input' ? 'input' : 'div');
      if (kind === 'contenteditable') {
        field.setAttribute('contenteditable', 'true');
        // jsdom does not derive isContentEditable from the attribute.
        Object.defineProperty(field, 'isContentEditable', { value: true });
      }
      document.body.append(field);
      field.focus();
      press(field, { key: 'F6', code: 'F6' });
      await flush();
      expect(run['toggle-sidebar']).not.toHaveBeenCalled();
      press(field, ctrlK);
      await flush();
      expect(run.palette).toHaveBeenCalledTimes(1);
      // Outside the field the plain combo works.
      press(document.body, { key: 'F6', code: 'F6' });
      await flush();
      expect(run['toggle-sidebar']).toHaveBeenCalledTimes(1);
    });
  }
});
