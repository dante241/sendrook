// What changed between two versions of a request, by the names its file uses: a setting by its key
// (without the `_ms` unit), any other part by its key, then each header by its own name. Used to tell what
// the disk and the tab each changed in a conflict, and which parts to show side by side.
import type { KeyValue_Serialize, Request_Serialize } from '../../bindings';

/** Every comparable part of `r` in file order: its own parts, then its headers; the id never differs. */
function parts(r: Request_Serialize | null | undefined): [own: Map<string, unknown>, headers: Map<string, unknown>] {
  const own = new Map<string, unknown>();
  const headers = new Map<string, unknown>();
  if (!r) return [own, headers];
  for (const [key, value] of Object.entries(r)) {
    if (key === 'id' || key === 'headers' || value === undefined) continue;
    if (key === 'settings') {
      for (const [k, v] of Object.entries((value as Record<string, unknown>) ?? {})) {
        if (v !== null && v !== undefined) own.set(k.replace(/_ms$/, ''), v);
      }
    } else {
      own.set(key, value);
    }
  }
  for (const h of r.headers ?? []) headers.set(h.key, h);
  return [own, headers];
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** Names of the parts that differ between `from` and `to`: own parts, then headers, each in file order. */
export function changedFields(from: Request_Serialize | null | undefined, to: Request_Serialize | null | undefined): string[] {
  const a = parts(from);
  const b = parts(to);
  return [0, 1].flatMap((i) => [...new Set([...b[i].keys(), ...a[i].keys()])].filter((name) => !same(a[i].get(name), b[i].get(name))));
}

/** The value of part `field` in `r` as shown when comparing (text as is, anything else as JSON); null when absent. */
export function fieldText(r: Request_Serialize | null | undefined, field: string): string | null {
  const [own, headers] = parts(r);
  const value = headers.get(field) ?? own.get(field);
  if (value === undefined) return null;
  if (typeof value === 'string') return value;
  // A header shows its value; whether it is switched off shows as JSON like any other part.
  const header = value as Partial<KeyValue_Serialize>;
  if (header && typeof header === 'object' && 'key' in header && header.enabled !== false) return String(header.value);
  return JSON.stringify(value, null, 2);
}
