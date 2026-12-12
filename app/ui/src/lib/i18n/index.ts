// Fluent runtime: the same `locales/<lang>/*.ftl` files the Rust side embeds, found by glob so a new
// language directory needs no code change.

import { FluentBundle, FluentNumber, FluentResource, type FluentVariable } from '@fluent/bundle';
import { negotiateLanguages } from '@fluent/langneg';
import { fromStore, writable } from 'svelte/store';

const sources = import.meta.glob('../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const FALLBACK = 'en';

/** Languages with a `locales/<lang>/` directory. */
export const available: string[] = [
  ...new Set(Object.keys(sources).map((path) => path.split('/').at(-2) ?? FALLBACK)),
].sort();

const bundles = new Map<string, FluentBundle>();

function bundle(language: string): FluentBundle {
  let b = bundles.get(language);
  if (!b) {
    b = new FluentBundle(language, { useIsolating: false });
    for (const [path, text] of Object.entries(sources)) {
      if (path.split('/').at(-2) === language) b.addResource(new FluentResource(text));
    }
    bundles.set(language, b);
  }
  return b;
}

const store = writable(FALLBACK);

/** The UI language. */
export const lang = { subscribe: store.subscribe };

// Reading through `fromStore` makes every `t()` in a template re-render when the language changes.
const current = fromStore(store);

/** The UI language, tracked as a reactive dependency when read from a template or effect. */
export function currentLang(): string {
  return current.current;
}

/** Re-renders the UI in `language` without reloading. */
export function setLang(language: string) {
  store.set(language);
}

/** Best available language for the OS locales (`vi-VN` → `vi`, unknown → `en`). */
export function negotiate(requested: readonly string[]): string {
  return negotiateLanguages([...requested], available, { defaultLocale: FALLBACK, strategy: 'lookup' })[0] ?? FALLBACK;
}

/**
 * Engine args are strings: a canonical integer (`"1"`, not `"01"`) goes to Fluent as a number so plural
 * selectors (`[one]`) apply, and renders as the same digits (no grouping), as the Rust side does.
 */
function fluentArgs(args: Record<string, string | number>): Record<string, FluentVariable> {
  const out: Record<string, FluentVariable> = {};
  for (const [k, v] of Object.entries(args)) {
    const n = typeof v === 'string' && /^(0|[1-9]\d{0,8})$/.test(v) ? Number(v) : null;
    out[k] = n === null ? v : new FluentNumber(n, { useGrouping: false });
  }
  return out;
}

/** Message `id` in the current language, else English, else `id` itself; never empty. */
export function t(id: string, args?: Record<string, string | number>): string {
  const vars = args && fluentArgs(args);
  for (const language of [currentLang(), FALLBACK]) {
    const b = bundle(language);
    const msg = b.getMessage(id);
    if (msg?.value) {
      const text = b.formatPattern(msg.value, vars, []);
      if (text) return text;
    }
  }
  return id;
}

/** Sentence for an engine error/warning `code` (`http.timeout` → key `http-timeout`). */
export function tCode(code: string, args?: Record<string, string | number>): string {
  const text = t(code.replaceAll('.', '-'), args);
  return text === code.replaceAll('.', '-') ? code : text;
}
