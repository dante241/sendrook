// Keyboard shortcuts over the command catalog: default bindings, user overrides, validation,
// labels and dispatch through `executeCommand`. `Mod` is Cmd (metaKey) on macOS and Ctrl elsewhere; `ctrl`
// is the Control key itself, the same key as `Mod` off macOS.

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
  cancel: [bind('Escape', null), mod('.', 'Period')],
  // `?` needs Shift on most layouts; `code` is left out so it matches by the character typed.
  cheatsheet: [bind('?', null, { shift: true }), mod('/', 'Slash')],
  'toggle-orientation': [mod('l', 'KeyL', { alt: true })],
  'toggle-sidebar': [mod('b', 'KeyB')],
  // The inspector on the other side: the sidebar's shortcut with Option.
  'toggle-inspector': [mod('b', 'KeyB', { alt: true })],
  palette: [mod('k', 'KeyK')],
  undo: [mod('z', 'KeyZ')],
  'env-switch': [mod('e', 'KeyE')],
  duplicate: [mod('d', 'KeyD')],
  'copy-curl': [mod('c', 'KeyC', { shift: true })],
  'request-code': [mod('c', 'KeyC', { alt: true })],
  'open-settings': [mod(',', 'Comma')],
  'run-collection': [mod('r', 'KeyR', { shift: true })],
  // The Control key itself on every platform (⌃⇧G on macOS, Ctrl+Shift+G elsewhere).
  'git-open': [bind('g', 'KeyG', { ctrl: true, shift: true })],
  // ⌘Y as in Safari; off macOS Ctrl+Y is Redo, so Ctrl+H.
  'toggle-history': isMac() ? [mod('y', 'KeyY')] : [mod('h', 'KeyH')],
  'toggle-assistant': [mod('a', 'KeyA', { shift: true })],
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

/** The Control and Cmd keys `b` holds on this platform; off macOS `ctrl` and `mod_key` are both Control. */
function keysHeld(b: ShortcutBinding, mac: boolean): { control: boolean; meta: boolean } {
  return mac ? { control: Boolean(b.ctrl), meta: b.mod_key } : { control: b.mod_key || Boolean(b.ctrl), meta: false };
}

/** Same physical key (by `code` when both have one, else by character) and same modifiers. */
function sameKey(a: ShortcutBinding, b: ShortcutBinding, mac: boolean): boolean {
  const [ka, kb] = [keysHeld(a, mac), keysHeld(b, mac)];
  if (ka.control !== kb.control || ka.meta !== kb.meta || a.alt !== b.alt || a.shift !== b.shift) return false;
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
  if (MODIFIERS.has(b.key) || b.key === 'Escape' || b.key === 'Tab' || (printable && !b.mod_key && !b.ctrl && !b.alt)) {
    return { code: 'settings.shortcut_invalid', args: { command: label(id) } };
  }
  const mac = isMac();
  for (const [other, bindings] of effectiveBindings(overrides)) {
    if (other !== id && bindings.some((x) => sameKey(x, b, mac))) {
      return { code: 'settings.shortcut_conflict', args: { command: label(id), other: label(other) } };
    }
  }
  return null;
}

/** The key as a keyboard event of this platform reports it, in binding form (Control is `Mod` off macOS). */
export function bindingFromEvent(e: KeyboardEvent): ShortcutBinding {
  const mac = isMac();
  const b: ShortcutBinding = {
    key: [...e.key].length === 1 ? e.key.toLowerCase() : e.key,
    code: e.code || null,
    mod_key: mac ? e.metaKey : e.ctrlKey,
    alt: e.altKey,
    shift: e.shiftKey,
  };
  if (mac && e.ctrlKey) b.ctrl = true;
  return b;
}

function matches(e: KeyboardEvent, b: ShortcutBinding, mac: boolean): boolean {
  const held = keysHeld(b, mac);
  if (e.ctrlKey !== held.control || e.metaKey !== held.meta || e.altKey !== b.alt || e.shiftKey !== b.shift) return false;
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

const KEY_NAMES: Record<string, string> = { ' ': 'Space' };

/** `aria-keyshortcuts` form (`Meta+Shift+P` on macOS, `Control+Shift+P` elsewhere). */
export function ariaKeyshortcuts(b: ShortcutBinding): string {
  const key = KEY_NAMES[b.key] ?? ([...b.key].length === 1 ? b.key.toUpperCase() : b.key);
  const held = keysHeld(b, isMac());
  return [held.control ? 'Control' : '', held.meta ? 'Meta' : '', b.alt ? 'Alt' : '', b.shift ? 'Shift' : '', key]
    .filter(Boolean)
    .join('+');
}

/** Keys of a binding for the current platform, modifiers first (`⌘`, `↵`; `Ctrl`, `Shift`, `P`). */
export function bindingParts(b: ShortcutBinding): string[] {
  const mac = isMac();
  const held = keysHeld(b, mac);
  const key =
    b.key === 'Enter' ? '↵' : b.key === 'Escape' ? 'Esc' : b.key === ' ' ? 'Space' : b.key.length === 1 ? b.key.toUpperCase() : b.key;
  // Shift is part of a symbol like `?`: only spelled out for letters and named keys.
  const showShift = b.shift && /^[\p{L}\p{N}]$|^.{2,}$/u.test(b.key);
  // macOS orders the modifiers Control, Option, Shift, Command; elsewhere Ctrl, Win, Alt, Shift.
  const control = held.control ? (mac ? '⌃' : 'Ctrl') : '';
  const meta = held.meta ? '⌘' : '';
  const alt = b.alt ? (mac ? '⌥' : 'Alt') : '';
  const shift = showShift ? (mac ? '⇧' : 'Shift') : '';
  return (mac ? [control, alt, shift, meta, key] : [control, meta, alt, shift, key]).filter(Boolean);
}

/** What goes between a binding's keys on the current platform. */
export function bindingJoiner(): string {
  return isMac() ? '' : '+';
}

/** Human label of a binding for the current platform (`⇧⌘P`, `⌃E`, `Ctrl+Shift+P`). */
export function bindingLabel(b: ShortcutBinding): string {
  return bindingParts(b).join(bindingJoiner());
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
 * is composing or a modal is open; in a text field (input, CodeMirror) only Mod or Control combos fire. A key
 * whose command is unavailable passes through untouched.
 */
export function bindShortcuts(getOverrides: () => Overrides): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing || modalOpen()) return;
    const id = commandFor(e, getOverrides());
    if (!id) return;
    if (editable(e.target) && !e.ctrlKey && !e.metaKey) return;
    if (!availability(id).enabled) return;
    e.preventDefault();
    e.stopPropagation();
    void executeCommand(id);
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}
