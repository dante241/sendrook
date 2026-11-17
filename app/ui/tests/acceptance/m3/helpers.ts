// Helpers shared by the M3 (environments + variables) acceptance files: fixtures shaped like the M3
// bindings (`SentHeader` with origins, `InheritedHeader`, environments), locale key listings and DOM
// lookups for the new dialogs. Everything goes through the DOM (`data-testid`, ARIA) and the mocked
// IPC of `../harness`.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { ID, byTestId, environment, envSnapshot, localeSources, responseView, userSettings, variable, type Json } from '../harness';

export const ENV = {
  dev: '01HXACCEPTV0000000000000E1',
  prod: '01HXACCEPTV0000000000000E2',
  test: '01HXACCEPTV0000000000000E3',
  alpha: '01HXACCEPTV0000000000000E4',
} as const;

/** Dev (a prompt variable `token` + `base`), Prod, a Vietnamese-named env and Alpha; none active. */
export function envWorld(patch: Json = {}): Json {
  return envSnapshot({
    environments: [
      environment(ENV.prod, 'Prod', [variable('base', 'https://prod')]),
      environment(ENV.dev, 'dev', [variable('token', '', { prompt: true }), variable('base', 'https://dev')]),
      environment(ENV.test, 'Môi trường thử', [variable('Đăng nhập', 'xin chào')]),
      environment(ENV.alpha, 'Alpha'),
    ],
    globals: [variable('host', 'api.x')],
    active: null,
    revision: 3,
    ...patch,
  });
}

/** World patch with the UI language set to `lang`. */
export function lang(language: 'en' | 'vi', patch: Json = {}): Json {
  return { settings: userSettings({ language }), ...patch };
}

// ---------------------------------------------------------------- headers with origins

export function origin(kind: 'collection' | 'folder' | 'request' | 'auto', name: string | null = null, id: string | null = null): Json {
  return { kind, id, name };
}

export const USERS = origin('collection', 'Users', ID.users);
/** A folder whose (user-typed) name is not ASCII. */
export const AUTH = origin('folder', 'Xác thực', ID.auth);

/** M3 `SentHeader`. */
export function sentHeader(name: string, value: string, from: Json): Json {
  return { name, value, origin: from };
}

/** M3 `InheritedHeader`. */
export function inherited(name: string, value: string, from: Json, state: 'active' | 'overridden' | 'suppressed' = 'active'): Json {
  return { name, value, origin: from, state };
}

/** A `ResponseView` whose `sent.headers` are M3 `SentHeader`s. */
export function viewWithSent(headers: Json[], patch: Json = {}): Json {
  return responseView({
    sent: { method: 'GET', url: 'https://api.x/users', version: 'HTTP/1.1', headers, body_size: 0 },
    ...patch,
  });
}

/** M3 template warning (`Diagnostic`). */
export function warning(code: string, args: Record<string, string>): Json {
  return { code, args, message: `${code} message` };
}

// ---------------------------------------------------------------- locales

/** Message ids defined in `locales/<lang>/<file>`. */
export function ftlKeys(language: 'en' | 'vi', file: string): string[] {
  const entry = Object.entries(localeSources()).find(([path]) => path.endsWith(`/locales/${language}/${file}`));
  if (!entry) return [];
  return [...entry[1].matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]);
}

/** Message id in `lang` whose rendered value is exactly `text` (messages without arguments). */
export function keyOfText(language: 'en' | 'vi', text: string): string | undefined {
  for (const [path, source] of Object.entries(localeSources())) {
    if (!path.includes(`/locales/${language}/`)) continue;
    for (const m of source.matchAll(/^([A-Za-z][\w-]*)\s*=\s*(.+)$/gm)) {
      if (m[2].trim() === text) return m[1];
    }
  }
  return undefined;
}

// ---------------------------------------------------------------- DOM

/** The `[data-template-state]` spans of every `template-overlay` under `root`. */
export function templateSpans(root: ParentNode = document, state?: string): HTMLElement[] {
  return byTestId('template-overlay', root).flatMap((o) =>
    Array.from(o.querySelectorAll<HTMLElement>(state ? `[data-template-state="${state}"]` : '[data-template-state]')),
  );
}

/** The span of token `text` (e.g. `{{nope}}`) in the overlays under `root`. */
export async function templateSpan(text: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(
    () => {
      const el = templateSpans(root).find((s) => (s.textContent ?? '').includes(text));
      if (!el) throw new Error(`no template span for ${text}`);
      return el;
    },
    { timeout: 3000 },
  );
}

/** Text a span offers besides its colour: its `title` plus every `aria-describedby` target. */
export function describedText(el: HTMLElement): string {
  const ids = (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean);
  const described = ids.map((id) => document.getElementById(id)?.textContent ?? '');
  return [el.getAttribute('title') ?? '', ...described].join(' ');
}

/** The open dialog (Modal) with testid `testid`. */
export async function dialog(testid: string): Promise<HTMLElement> {
  return waitFor(
    () => {
      const el = byTestId(testid)[0];
      if (!el) throw new Error(`${testid} not open`);
      return el;
    },
    { timeout: 3000 },
  );
}

function isCancel(b: HTMLButtonElement): boolean {
  const words = `${b.textContent ?? ''} ${b.getAttribute('aria-label') ?? ''}`;
  return /cancel|close/i.test(b.dataset.testid ?? '') || /cancel|close|huỷ|hủy|đóng/i.test(words);
}

/** The confirming (primary, non-cancel) button of `root`: explicit `primary`/submit first, else the last one. */
export function primaryButton(root: HTMLElement): HTMLButtonElement {
  const buttons = Array.from(root.querySelectorAll<HTMLButtonElement>('button')).filter((b) => !b.disabled && !isCancel(b));
  const primary = buttons.filter((b) => b.classList.contains('primary') || b.type === 'submit');
  const pick = primary.at(-1) ?? buttons.at(-1);
  if (!pick) throw new Error('no confirming button');
  return pick;
}

/** Clicks the confirming button of the topmost confirmation dialog opened after `before` dialogs. */
export async function confirmTopDialog(before: number): Promise<void> {
  const top = await waitFor(() => {
    const all = Array.from(document.querySelectorAll<HTMLElement>('[role="dialog"], [role="alertdialog"], dialog[open]'));
    if (all.length <= before) throw new Error('no confirmation dialog');
    return all[all.length - 1];
  });
  await fireEvent.click(primaryButton(top));
}

export function openDialogCount(): number {
  return document.querySelectorAll('[role="dialog"], [role="alertdialog"], dialog[open]').length;
}

/** Value input of KvTable row `key` under `root`. */
export function kvValue(root: ParentNode, key: string): HTMLInputElement {
  const row = byTestId('kv-row', root).find((r) => r.dataset.key === key);
  const input = row?.querySelector<HTMLInputElement>('input[data-field="value"]');
  if (!input) throw new Error(`no kv row ${key}`);
  return input;
}

/** Commits a new value to an `<input>` the way KvTable listens for it (input + change). */
export async function setValue(el: HTMLInputElement, value: string): Promise<void> {
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

/**
 * Starts a name edit with `button` (add/rename) and commits `name`: a name field that appears (focused
 * or inside `scope`) gets it followed by Enter; if the click already issued `cmd`, nothing is typed.
 */
export async function nameEdit(button: HTMLElement, scope: HTMLElement, name: string, issued: () => boolean): Promise<void> {
  await fireEvent.click(button);
  await new Promise((r) => setTimeout(r, 20));
  if (issued()) return;
  const input = await waitFor(() => {
    const active = document.activeElement;
    if (active instanceof HTMLInputElement && active.type !== 'checkbox') return active;
    const inScope = Array.from(scope.querySelectorAll<HTMLInputElement>('input:not([type="checkbox"])')).find(
      (i) => i.dataset.field === undefined,
    );
    if (!inScope) throw new Error('no name field');
    return inScope;
  });
  await setValue(input, name);
  await fireEvent.keyDown(input, { key: 'Enter' });
  await fireEvent.blur(input);
}
