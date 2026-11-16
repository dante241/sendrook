// Keyboard shortcuts over the command catalog: default bindings, user overrides (D3), validation,
// labels and dispatch through `executeCommand`. `Mod` is Cmd (metaKey) on macOS and Ctrl elsewhere.

import type { ShortcutBinding } from './bindings';
import { availability, COMMAND_IDS, executeCommand, type CommandId } from './commands';
import { t } from './i18n';

export type Overrides = Record<string, ShortcutBinding[]>;

const bind = (key: string, code: string | null, extra: Partial<ShortcutBinding> = {}): ShortcutBinding => ({
  key,
  code,
  mod_key: false,
  alt: false,
  shift: false,
  ...extra,
});
const mod = (key: string, code: string | null, extra: Partial<ShortcutBinding> = {}) =>
  bind(key, code, { mod_key: true, ...extra });

const digits = [1, 2, 3, 4, 5, 6, 7, 8, 9] as const;

/** Bindings when the user has no override; commands not listed have no default shortcut. */
const DEFAULTS: Partial<Record<CommandId, ShortcutBinding[]>> = {
  send: [mod('Enter', null)],
  save: [mod('s', 'KeyS')],
  'new-request': [mod('n', 'KeyN')],
  'close-tab': [mod('w', 'KeyW')],
  'focus-url': [mod('l', 'KeyL')],
  cancel: [bind('Escape', null)],
  // `?` needs Shift on most layouts; `code` is left out so it matches by the character typed.
  cheatsheet: [bind('?', null, { shift: true }), mod('/', 'Slash')],
  'toggle-orientation': [mod('l', 'KeyL', { alt: true })],
  'toggle-sidebar': [mod('b', 'KeyB')],
  palette: [mod('k', 'KeyK')],
  ...Object.fromEntries(digits.map((n) => [`tab-${n}`, [mod(String(n), `Digit${n}`)]])),
};

/** Per command: the override when present (`[]` = disabled), else the default. Unknown ids are ignored. */
export function effectiveBindings(overrides: Overrides): Map<CommandId, ShortcutBinding[]> {
  return new Map(
    COMMAND_IDS.map((id) => [id, Object.hasOwn(overrides, id) ? overrides[id] : (DEFAULTS[id] ?? [])]),
  );
}

export function isMac(): boolean {
  return /Mac|iPhone|iPad/i.test(navigator.platform) || /Macintosh/i.test(navigator.userAgent);
}

const MODIFIERS = new Set(['Shift', 'Control', 'Meta', 'Alt', 'AltGraph', 'OS', 'Hyper', 'Super']);

/** Same physical key (by `code` when both have one, else by character) and same modifiers. */
function sameKey(a: ShortcutBinding, b: ShortcutBinding): boolean {
  if (a.mod_key !== b.mod_key || a.alt !== b.alt || a.shift !== b.shift) return false;
  if (a.code && b.code) return a.code === b.code;
  return a.key.toLowerCase() === b.key.toLowerCase();
}

const label = (id: CommandId) => t(`palette-cmd-${id}`);

/** Why `b` cannot be bound to `id` (null = it can); `args` are the message arguments. */
export function validateBinding(
  id: CommandId,
  b: ShortcutBinding,
  overrides: Overrides,
): { code: 'settings.shortcut_conflict' | 'settings.shortcut_invalid'; args: Record<string, string> } | null {
  const printable = [...b.key].length === 1;
  if (MODIFIERS.has(b.key) || b.key === 'Escape' || b.key === 'Tab' || (printable && !b.mod_key && !b.alt)) {
    return { code: 'settings.shortcut_invalid', args: { command: label(id) } };
  }
  for (const [other, bindings] of effectiveBindings(overrides)) {
    if (other !== id && bindings.some((x) => sameKey(x, b))) {
      return { code: 'settings.shortcut_conflict', args: { command: label(id), other: label(other) } };
    }
  }
  return null;
}

/** The key as a keyboard event of this platform reports it, in binding form. */
export function bindingFromEvent(e: KeyboardEvent): ShortcutBinding {
  const mac = isMac();
  return {
    key: [...e.key].length === 1 ? e.key.toLowerCase() : e.key,
    code: e.code || null,
    mod_key: mac ? e.metaKey : e.ctrlKey,
    alt: e.altKey,
    shift: e.shiftKey,
  };
}

function matches(e: KeyboardEvent, b: ShortcutBinding, mac: boolean): boolean {
  const modDown = mac ? e.metaKey : e.ctrlKey;
  const other = mac ? e.ctrlKey : e.metaKey;
  if (other || modDown !== b.mod_key || e.altKey !== b.alt || e.shiftKey !== b.shift) return false;
  if (b.code && e.code) return e.code === b.code;
  return e.key.toLowerCase() === b.key.toLowerCase();
}

/** The command `e` triggers under `overrides`, if any. */
export function commandFor(e: KeyboardEvent, overrides: Overrides = {}): CommandId | null {
  const mac = isMac();
  for (const [id, bindings] of effectiveBindings(overrides)) {
    if (bindings.some((b) => matches(e, b, mac))) return id;
  }
  return null;
}

/** The command of `e` under the default bindings. */
export const shortcutFor = (e: KeyboardEvent) => commandFor(e);

const KEY_NAMES: Record<string, string> = { ' ': 'Space' };

/** `aria-keyshortcuts` form (`Meta+Shift+P` on macOS, `Control+Shift+P` elsewhere). */
export function ariaKeyshortcuts(b: ShortcutBinding): string {
  const key = KEY_NAMES[b.key] ?? ([...b.key].length === 1 ? b.key.toUpperCase() : b.key);
  return [b.mod_key ? (isMac() ? 'Meta' : 'Control') : '', b.alt ? 'Alt' : '', b.shift ? 'Shift' : '', key]
    .filter(Boolean)
    .join('+');
}

/** Human label of a binding for the current platform (`⌘⇧P`, `Ctrl+Shift+P`). */
export function bindingLabel(b: ShortcutBinding): string {
  const mac = isMac();
  const key =
    b.key === 'Enter' ? '↵' : b.key === 'Escape' ? 'Esc' : b.key === ' ' ? 'Space' : b.key.length === 1 ? b.key.toUpperCase() : b.key;
  // Shift is part of a symbol like `?`: only spelled out for letters and named keys.
  const showShift = b.shift && /^[\p{L}\p{N}]$|^.{2,}$/u.test(b.key);
  const parts = [
    b.mod_key ? (mac ? '⌘' : 'Ctrl') : '',
    b.alt ? (mac ? '⌥' : 'Alt') : '',
    showShift ? (mac ? '⇧' : 'Shift') : '',
    key,
  ].filter(Boolean);
  return parts.join(mac ? '' : '+');
}

/** Legacy combo shape used by labels outside the catalog (viewer search). */
export interface Combo {
  code?: string;
  key: string;
  mod?: boolean;
  alt?: boolean;
}

export function comboLabel(c: Combo): string {
  return bindingLabel(bind(c.key, c.code ?? null, { mod_key: Boolean(c.mod), alt: Boolean(c.alt) }));
}

/** Default shortcuts by command, as combos (app-shell labels); DEFAULTS is in catalog order. Built from
 * DEFAULTS alone: `commands` re-exports this module, so `COMMAND_IDS` is not initialised yet here. */
export type ShortcutId = CommandId;
export const SHORTCUTS: { id: CommandId; combos: Combo[] }[] = Object.entries(DEFAULTS).map(([id, bindings]) => ({
  id: id as CommandId,
  combos: bindings!.map((b) => ({ key: b.key, code: b.code ?? undefined, mod: b.mod_key, alt: b.alt })),
}));

function editable(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return Boolean(el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)));
}

/** A modal dialog is open: it owns the keyboard (the palette answers Mod+K itself). */
function modalOpen(): boolean {
  return document.querySelector('[aria-modal="true"], dialog[open]') !== null;
}

/**
 * Dispatches the effective bindings (`getOverrides()` read on every key) to `executeCommand`; returns
 * the unbind function. Capture phase, so app shortcuts win over editor keymaps. Ignored while an IME
 * is composing or a modal is open; in a text field (input, CodeMirror) only Mod combos fire. A key
 * whose command is unavailable passes through untouched.
 */
export function bindShortcuts(getOverrides: () => Overrides): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing || modalOpen()) return;
    const id = commandFor(e, getOverrides());
    if (!id) return;
    if (editable(e.target) && !(isMac() ? e.metaKey : e.ctrlKey)) return;
    if (!availability(id).enabled) return;
    e.preventDefault();
    e.stopPropagation();
    void executeCommand(id);
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}
