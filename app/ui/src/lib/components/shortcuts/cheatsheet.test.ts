import { cleanup, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ShortcutBinding } from '../../bindings';
import { COMMAND_IDS } from '../../commands';
import { effectiveBindings } from '../../shortcuts';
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

afterEach(() => cleanup());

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
  });
});
