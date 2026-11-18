import { readable, type Readable } from 'svelte/store';
import type { VariableContext } from '../bindings';
import { ipc, listenWindow } from '../ipc';

/** Live contexts per request id: each takes an answer unless it is older than the one shown. */
const live = new Map<string, Set<(ctx: VariableContext) => void>>();

/**
 * The variable context (`vars_context`) of request `requestId`, reloaded whenever the workspace
 * changes (variables, environments, active environment). An answer older than the one shown is
 * dropped, so out-of-order replies never roll the highlight back. `null` until the first answer.
 */
function context(requestId: string): Readable<VariableContext | null> {
  return readable<VariableContext | null>(null, (set) => {
    let current = -1;
    const accept = (ctx: VariableContext) => {
      if (ctx.revision < current) return;
      current = ctx.revision;
      set(ctx);
    };
    const load = async () => {
      try {
        const ctx = await ipc.call('vars_context', { requestId });
        if (live.get(requestId)?.has(accept)) accept(ctx);
      } catch {
        // Highlighting is advisory: keep the last context; the send path reports real problems.
      }
    };
    const peers = live.get(requestId) ?? new Set();
    live.set(requestId, peers.add(accept));
    void load();
    const unlisten = listenWindow('workspace://changed', () => void load());
    return () => {
      peers.delete(accept);
      if (peers.size === 0) live.delete(requestId);
      void unlisten.then((stop) => stop());
    };
  });
}

/**
 * Asks `vars_context` of `requestId` again and shows it in every live context of that request, for
 * a change this window made that the workspace watcher may not report (e.g. a secret extracted).
 */
async function reload(requestId: string): Promise<void> {
  try {
    const ctx = await ipc.call('vars_context', { requestId });
    for (const accept of live.get(requestId) ?? []) accept(ctx);
  } catch {
    // Advisory, as above.
  }
}

export const vars: {
  context(requestId: string): Readable<VariableContext | null>;
  reload(requestId: string): Promise<void>;
} = { context, reload };
