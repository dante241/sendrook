// Writes one variable into the active environment or Globals, as the variable card does when the
// user adds an undefined `{{name}}`, edits a value or turns selected text into a variable. Secret
// rows are never written here (their value lives in the secret store). Callers then reload the
// request's variable context (`vars.reload(requestId)`).

import { get } from 'svelte/store';
import type { VarLayer, Variable } from './bindings';
import { env } from './stores/env';

/** Where a new variable goes: the active environment or Globals. */
export type VarScope = 'environment' | 'globals';

/** The scope a variable of `layer` is written to; `null` for layers the card only shows. */
export function scopeOfLayer(layer: VarLayer): VarScope | null {
  if (layer === 'environment') return 'environment';
  if (layer === 'global') return 'globals';
  return null;
}

/** `rows` with `key` set to `value` (appended when missing); `null` when `key` is a secret row. */
function upsert(rows: Variable[], key: string, value: string): Variable[] | null {
  const at = rows.findIndex((r) => r.key === key);
  if (at < 0) return [...rows, { key, value }];
  if (rows[at].secret) return null;
  return rows.map((r, i) => (i === at ? { ...r, value, ...(r.enabled === false ? { enabled: true } : {}) } : r));
}

/** The rows of `scope` in the current snapshot; `null` without a snapshot or active environment. */
export function scopeRows(scope: VarScope): Variable[] | null {
  const snap = get(env.snapshot);
  if (!snap) return null;
  if (scope === 'globals') return snap.globals;
  const active = snap.environments.find((e) => e.id === snap.active);
  return active ? (active.variables ?? []) : null;
}

/**
 * Sets variable `name` to `value` in `scope`: appended as `{ key, value }`, or the value of the row
 * already there replaced. Returns false (nothing written) without that scope or for a secret row.
 */
export async function addVariable(name: string, value: string, scope: VarScope): Promise<boolean> {
  if (!get(env.snapshot)) await env.load();
  const snap = get(env.snapshot);
  if (!snap) return false;
  if (scope === 'globals') {
    const rows = upsert(snap.globals, name, value);
    if (!rows) return false;
    await env.setGlobals(rows);
    return true;
  }
  const active = snap.environments.find((e) => e.id === snap.active);
  if (!active) return false;
  const rows = upsert(active.variables ?? [], name, value);
  if (!rows) return false;
  await env.save({ ...active, variables: rows });
  return true;
}

/** Edits the value of variable `key` shown from `layer` (environment or global only). */
export function setVariableValue(layer: VarLayer, key: string, value: string): Promise<boolean> {
  const scope = scopeOfLayer(layer);
  return scope ? addVariable(key, value, scope) : Promise.resolve(false);
}

/** A variable name for selected text: `base_url` for a URL, else its words in snake case (empty when none fit). */
export function suggestVariableName(text: string): string {
  const s = text.trim();
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) return 'base_url';
  const words = s
    .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
  // A token, id or number (one long word, or digits only) has no sensible name.
  if (words.length === 0 || (words.length === 1 && words[0].length > 24) || /^[0-9_]+$/.test(words.join('_'))) return '';
  return words.slice(0, 4).join('_').replace(/^[0-9_]+/, '').slice(0, 32);
}
