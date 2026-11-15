// Keyboard shortcut registry and dispatch. `Mod` is Cmd (metaKey) on macOS and Ctrl elsewhere.

export type ShortcutId =
  | 'send'
  | 'save'
  | 'new-request'
  | 'close-tab'
  | 'focus-url'
  | 'cancel'
  | 'cheatsheet'
  | 'toggle-orientation'
  | 'toggle-sidebar'
  | `tab-${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9}`;

export interface Combo {
  /** `KeyboardEvent.code` (layout-independent), else matched through `key`. */
  code?: string;
  key: string;
  mod?: boolean;
  alt?: boolean;
  /** The key itself needs Shift on some layouts (`?`), so Shift is not checked. */
  anyShift?: boolean;
}

export interface Shortcut {
  id: ShortcutId;
  combos: Combo[];
}

const digits = [1, 2, 3, 4, 5, 6, 7, 8, 9] as const;

export const SHORTCUTS: Shortcut[] = [
  { id: 'send', combos: [{ key: 'Enter', mod: true }] },
  { id: 'save', combos: [{ code: 'KeyS', key: 's', mod: true }] },
  { id: 'new-request', combos: [{ code: 'KeyN', key: 'n', mod: true }] },
  { id: 'close-tab', combos: [{ code: 'KeyW', key: 'w', mod: true }] },
  { id: 'focus-url', combos: [{ code: 'KeyL', key: 'l', mod: true }] },
  { id: 'cancel', combos: [{ key: 'Escape' }] },
  { id: 'cheatsheet', combos: [{ key: '?', anyShift: true }, { code: 'Slash', key: '/', mod: true }] },
  { id: 'toggle-orientation', combos: [{ code: 'KeyL', key: 'l', mod: true, alt: true }] },
  { id: 'toggle-sidebar', combos: [{ code: 'KeyB', key: 'b', mod: true }] },
  ...digits.map((n) => ({ id: `tab-${n}` as ShortcutId, combos: [{ code: `Digit${n}`, key: String(n), mod: true }] })),
];

export function isMac(): boolean {
  return /Mac|iPhone|iPad/i.test(navigator.platform) || /Macintosh/i.test(navigator.userAgent);
}

function matches(e: KeyboardEvent, c: Combo, mac: boolean): boolean {
  const mod = mac ? e.metaKey : e.ctrlKey;
  const other = mac ? e.ctrlKey : e.metaKey;
  if (mod !== Boolean(c.mod) || other || e.altKey !== Boolean(c.alt)) return false;
  if (!c.anyShift && e.shiftKey) return false;
  if (c.code && e.code) return e.code === c.code;
  return e.key.toLowerCase() === c.key.toLowerCase();
}

/** The shortcut `e` triggers, if any. */
export function shortcutFor(e: KeyboardEvent): ShortcutId | null {
  const mac = isMac();
  return SHORTCUTS.find((s) => s.combos.some((c) => matches(e, c, mac)))?.id ?? null;
}

/** Human label of a combo for the current platform (`⌘↵`, `Ctrl+Enter`). */
export function comboLabel(c: Combo): string {
  const mac = isMac();
  const key = c.key === 'Enter' ? '↵' : c.key === 'Escape' ? 'Esc' : c.key.toUpperCase();
  const parts = [c.mod ? (mac ? '⌘' : 'Ctrl') : '', c.alt ? (mac ? '⌥' : 'Alt') : '', key].filter(Boolean);
  return parts.join(mac ? '' : '+');
}

function editable(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return Boolean(el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)));
}

/** A modal dialog is open: it owns the keyboard (and handles Esc itself). */
function modalOpen(): boolean {
  return document.querySelector('[aria-modal="true"], dialog[open]') !== null;
}

/**
 * Dispatches shortcuts to `handlers`; returns the unbind function. Runs in the capture phase so app
 * shortcuts win over editor keymaps; a handler returning `false` lets the key through. Keys without
 * a modifier (`?`) are left to text fields while typing; Esc always reaches its handler.
 */
export function bindShortcuts(handlers: Partial<Record<ShortcutId, () => unknown>>): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing || modalOpen()) return;
    const id = shortcutFor(e);
    if (!id) return;
    const plain = !e.metaKey && !e.ctrlKey && !e.altKey;
    if (plain && id !== 'cancel' && editable(e.target)) return;
    const handler = handlers[id];
    if (!handler || handler() === false) return;
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}
