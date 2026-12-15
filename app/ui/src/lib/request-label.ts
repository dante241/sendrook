// What a request is called in the sidebar and on its tab. A request still named like a new one (in any
// UI language: the workspace may have been edited in another) shows its URL path instead, so many
// "New request" rows can be told apart. The real name stays the request's name: tooltips, rename, search.

import type { TreeNode_Serialize } from './bindings';

const sources = import.meta.glob('../../../../locales/*/sidebar.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Every name a new request of any kind starts with, in every language. */
const DEFAULT_NAMES = new Set(
  Object.values(sources).flatMap((text) =>
    [...text.matchAll(/^sidebar-request-new-name(?:-[a-z]+)? = (.+)$/gm)].map((m) => m[1].trim()),
  ),
);

/** Whether `name` is the one a new request gets. */
export function isDefaultName(name: string): boolean {
  return DEFAULT_NAMES.has(name.trim());
}

/**
 * Path and query of `url`: scheme and host dropped, a leading `{{var}}` base too (`{{URI}}/verifyOTP` →
 * `/verifyOTP`), the fragment dropped. Empty for no path (`https://x.io`, `https://x.io/`, `{{base}}`).
 */
export function urlPath(url: string): string {
  let rest = url.trim().replace(/#.*$/, '');
  if (!rest.startsWith('/')) {
    rest = rest.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '');
    const at = rest.search(/[/?]/);
    rest = at < 0 ? '' : rest.slice(at);
  }
  return rest === '/' ? '' : rest;
}

/** What a tree node is called on screen: a default-named request's URL path, else its name. */
export function requestLabel(node: Pick<TreeNode_Serialize, 'kind' | 'name' | 'url'>): string {
  if (node.kind !== 'Request' || !node.url || !isDefaultName(node.name)) return node.name;
  return urlPath(node.url) || node.name;
}
