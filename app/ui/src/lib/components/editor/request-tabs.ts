// Sub-tabs of the request pane and the one each request tab was last left on, with the script block its
// Scripts tab showed. The choice lives for the session only (not saved to disk), outlives the editor
// (remounted per request tab) and is dropped when its request tab closes, so reopening the request
// starts from the default rule.

import type { Request_Serialize } from '../../bindings';
import { SvelteMap } from 'svelte/reactivity';
import { tabs } from '../../stores/tabs';

export type RequestTab = 'params' | 'auth' | 'headers' | 'body' | 'scripts' | 'settings' | 'docs' | 'examples';

export const REQUEST_TABS: readonly RequestTab[] = [
  'params',
  'auth',
  'headers',
  'body',
  'scripts',
  'settings',
  'docs',
  'examples',
];

const remembered = new Map<string, RequestTab>();
/** The script block (Pre-request / Post-response) last shown in each request's Scripts tab. */
const scriptKinds = new SvelteMap<string, ScriptKind>();

export type ScriptKind = 'pre_request' | 'post_response';

let open = new Set<string>();
tabs.subscribe(({ items }) => {
  const now = new Set(items.map((t) => t.requestId));
  for (const id of open) {
    if (now.has(id)) continue;
    remembered.delete(id);
    scriptKinds.delete(id);
  }
  open = now;
});

/** The sub-tab a request opens on when none was chosen for it: Body when it has a body. */
export function defaultTab(request: Request_Serialize): RequestTab {
  return (request.body?.type ?? 'none') !== 'none' ? 'body' : 'params';
}

export function rememberedTab(id: string): RequestTab | undefined {
  return remembered.get(id);
}

export function rememberTab(id: string, tab: RequestTab): void {
  remembered.set(id, tab);
}

export function rememberedScriptKind(id: string): ScriptKind | undefined {
  return scriptKinds.get(id);
}

export function rememberScriptKind(id: string, kind: ScriptKind): void {
  scriptKinds.set(id, kind);
}
