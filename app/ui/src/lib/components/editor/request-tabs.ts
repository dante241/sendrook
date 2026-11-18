// Sub-tabs of the request pane and the one each request tab was last left on. The choice lives for
// the session only (not saved to disk), outlives the editor (remounted per request tab) and is
// dropped when its request tab closes, so reopening the request starts from the default rule.

import type { Request_Serialize } from '../../bindings';
import { tabs } from '../../stores/tabs';

export type RequestTab = 'params' | 'auth' | 'headers' | 'body' | 'settings' | 'docs' | 'examples';

export const REQUEST_TABS: readonly RequestTab[] = ['params', 'auth', 'headers', 'body', 'settings', 'docs', 'examples'];

const remembered = new Map<string, RequestTab>();

let open = new Set<string>();
tabs.subscribe(({ items }) => {
  const now = new Set(items.map((t) => t.requestId));
  for (const id of open) if (!now.has(id)) remembered.delete(id);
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

/**
 * Turns a vertical wheel over the sub-tab strip into sideways scrolling, as Postman does. The event
 * is consumed only when the strip can move that way; sideways wheels (trackpads) stay native.
 */
export function wheelScroll(strip: HTMLElement, e: WheelEvent): void {
  if (e.deltaX !== 0 || e.deltaY === 0) return;
  const max = strip.scrollWidth - strip.clientWidth;
  if (e.deltaY < 0 ? strip.scrollLeft <= 0 : strip.scrollLeft >= max) return;
  e.preventDefault();
  strip.scrollLeft += e.deltaY;
}
